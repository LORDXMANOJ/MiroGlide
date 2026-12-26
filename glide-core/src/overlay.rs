//! Client for the companion app's Glide cursor overlay (`GlideCursorService`).
//!
//! The PC decides exactly where the cursor is; the phone only draws it. Combined with
//! exact-position mouse injection (`protocol::inject_touch`), this removes Android pointer
//! acceleration, calibration and rotation guesswork: the phone reports its live screen size.

use crate::GlideError;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const COMPANION_PACKAGE: &str = "com.mirrorforge.companion";
const SERVICE: &str = "com.mirrorforge.companion/.glide.GlideCursorService";
const SOCKET: &str = "mirrorforge_glide";

/// Live screen of the phone, as the phone itself reports it (rotation-aware).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    /// 0..3 = 0/90/180/270 degrees.
    pub rotation: u8,
    pub dpi: u32,
}

#[derive(Default)]
struct Shared {
    screen: Option<Screen>,
    overlay_allowed: Option<bool>,
}

pub struct OverlayClient {
    adb: PathBuf,
    serial: String,
    port: u16,
    writer: Mutex<TcpStream>,
    shared: Arc<Mutex<Shared>>,
    alive: Arc<AtomicBool>,
}

fn adb_cmd(adb: &Path, serial: &str, args: &[&str]) -> Result<String, GlideError> {
    let mut c = Command::new(adb);
    c.args(["-s", serial]).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(crate::CREATE_NO_WINDOW);
    }
    let out = c.output().map_err(|e| GlideError::ProcessFailed(e.to_string()))?;
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    if !out.status.success() {
        return Err(GlideError::ProcessFailed(text.trim().to_string()));
    }
    Ok(text)
}

/// Parse one line from the phone into the shared state.
fn apply_line(line: &str, shared: &Mutex<Shared>) {
    let mut it = line.split_whitespace();
    match it.next() {
        Some("SCREEN") => {
            let n: Vec<u32> = it.filter_map(|v| v.parse().ok()).collect();
            if n.len() >= 4 {
                shared.lock().unwrap().screen = Some(Screen {
                    width: n[0],
                    height: n[1],
                    rotation: n[2] as u8,
                    dpi: n[3],
                });
            }
        }
        Some("OVERLAY") => {
            shared.lock().unwrap().overlay_allowed = it.next().map(|v| v == "1");
        }
        _ => {}
    }
}

impl OverlayClient {
    /// True if the companion app (with the Glide cursor) is installed on the phone.
    pub fn is_installed(adb: &Path, serial: &str) -> bool {
        adb_cmd(adb, serial, &["shell", "pm", "path", COMPANION_PACKAGE])
            .map(|s| s.contains("package:"))
            .unwrap_or(false)
    }

    /// Start the cursor service on the phone and connect. Waits up to ~6 s for the first
    /// SCREEN report (the app process may need to start).
    pub fn start(adb: &Path, serial: &str) -> Result<Self, GlideError> {
        adb_cmd(adb, serial, &["shell", "am", "start-foreground-service", "-n", SERVICE])?;
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map_err(|e| GlideError::Io(e.to_string()))?
            .port();
        adb_cmd(adb, serial, &["forward", &format!("tcp:{port}"), &format!("localabstract:{SOCKET}")])?;

        let shared = Arc::new(Mutex::new(Shared::default()));
        let deadline = Instant::now() + Duration::from_secs(6);
        let mut last = String::from("timed out");
        let (stream, reader) = loop {
            if Instant::now() > deadline {
                let _ = adb_cmd(adb, serial, &["forward", "--remove", &format!("tcp:{port}")]);
                return Err(GlideError::ProcessFailed(format!("cursor service not reachable: {last}")));
            }
            match TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(500)) {
                Ok(s) => {
                    // adb accepts the TCP connection even if nobody listens on the phone yet;
                    // only a SCREEN line proves the service is really there.
                    s.set_read_timeout(Some(Duration::from_millis(800))).ok();
                    let mut line = String::new();
                    let mut r = BufReader::new(s.try_clone().map_err(|e| GlideError::Io(e.to_string()))?);
                    match r.read_line(&mut line) {
                        Ok(n) if n > 0 && line.starts_with("SCREEN") => {
                            apply_line(&line, &shared);
                            // The phone sends OVERLAY right after SCREEN; read it now so callers
                            // see the permission state as soon as start() returns.
                            let mut next = String::new();
                            if r.read_line(&mut next).is_ok() {
                                apply_line(&next, &shared);
                            }
                            // Keep this reader: it may already hold further buffered lines.
                            break (s, r);
                        }
                        Ok(_) => last = "service not listening yet".into(),
                        Err(e) => last = e.to_string(),
                    }
                }
                Err(e) => last = e.to_string(),
            }
            std::thread::sleep(Duration::from_millis(250));
        };
        // The handshake used a short read timeout; clear it on BOTH handles (on Windows a cloned
        // socket handle keeps its own timeout), otherwise the listener quits when the phone is quiet.
        stream.set_read_timeout(None).ok();
        reader.get_ref().set_read_timeout(None).ok();
        stream.set_nodelay(true).ok();

        let alive = Arc::new(AtomicBool::new(true));
        let (sh, al) = (shared.clone(), alive.clone());
        std::thread::spawn(move || {
            let mut reader = reader;
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line) {
                    Ok(0) => break, // phone closed the connection
                    Ok(_) => apply_line(&line, &sh),
                    Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => continue,
                    Err(_) => break,
                }
            }
            al.store(false, Ordering::SeqCst);
        });

        Ok(Self {
            adb: adb.to_path_buf(),
            serial: serial.to_string(),
            port,
            writer: Mutex::new(stream),
            shared,
            alive,
        })
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn screen(&self) -> Option<Screen> {
        self.shared.lock().unwrap().screen
    }

    /// `Some(false)` if the phone says the "display over other apps" permission is missing.
    pub fn overlay_allowed(&self) -> Option<bool> {
        self.shared.lock().unwrap().overlay_allowed
    }

    fn send(&self, line: &str) -> Result<(), GlideError> {
        let mut w = self.writer.lock().map_err(|_| GlideError::Io("poisoned".into()))?;
        w.write_all(line.as_bytes()).map_err(|e| {
            self.alive.store(false, Ordering::SeqCst);
            GlideError::Io(e.to_string())
        })
    }

    pub fn move_to(&self, x: i32, y: i32) -> Result<(), GlideError> {
        self.send(&format!("M {x} {y}\n"))
    }

    pub fn show(&self) -> Result<(), GlideError> {
        self.send("S\n")
    }

    pub fn hide(&self) -> Result<(), GlideError> {
        self.send("H\n")
    }

    /// Cursor size in dp and fill colour as 0xAARRGGBB.
    pub fn style(&self, size_dp: u32, argb: u32) -> Result<(), GlideError> {
        self.send(&format!("C {size_dp} {argb:08x}\n"))
    }
}

impl Drop for OverlayClient {
    fn drop(&mut self) {
        let _ = self.send("H\nQ\n"); // hide, then stop the service (removes its notification)
        if let Ok(w) = self.writer.lock() {
            let _ = w.shutdown(std::net::Shutdown::Both);
        }
        let _ = adb_cmd(&self.adb, &self.serial, &["forward", "--remove", &format!("tcp:{}", self.port)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_screen_and_overlay_lines() {
        let s = Mutex::new(Shared::default());
        apply_line("SCREEN 2800 1272 1 476", &s);
        apply_line("OVERLAY 0", &s);
        let g = s.lock().unwrap();
        assert_eq!(g.screen, Some(Screen { width: 2800, height: 1272, rotation: 1, dpi: 476 }));
        assert_eq!(g.overlay_allowed, Some(false));
    }

    #[test]
    fn ignores_garbage() {
        let s = Mutex::new(Shared::default());
        apply_line("SCREEN 12", &s);
        apply_line("HELLO", &s);
        assert!(s.lock().unwrap().screen.is_none());
    }
}
