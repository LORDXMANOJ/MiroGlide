//! A control-only scrcpy-server session: push + launch the server, connect, and send HID.

use crate::hid::{self, KeyboardState};
use crate::protocol;
use crate::GlideError;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// What the reader thread has received from the device, for callers waiting on it.
#[derive(Default)]
struct InboxState {
    /// Latest CLIPBOARD text, and how many CLIPBOARD messages have arrived so far.
    clipboard: Option<String>,
    clipboard_gen: u64,
    /// Highest ACK_CLIPBOARD sequence seen.
    acked: u64,
    /// Set when the device stream could not be parsed; no more messages will arrive.
    error: Option<String>,
    /// The socket ended.
    closed: bool,
}

#[derive(Default)]
struct Inbox {
    state: Mutex<InboxState>,
    cond: Condvar,
}

/// Ticket for a pending `request_clipboard`: replies counted after it belong to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipboardTicket(u64);

const SERVER_VERSION: &str = "4.1";
const DEVICE_JAR: &str = "/data/local/tmp/mirrorforge-glide-server.jar";

fn adb_cmd(adb: &Path, serial: &str) -> Command {
    let mut c = Command::new(adb);
    c.args(["-s", serial]);
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(crate::CREATE_NO_WINDOW);
    }
    c
}

fn run_ok(mut c: Command, what: &str) -> Result<String, GlideError> {
    let out = c
        .output()
        .map_err(|e| GlideError::ProcessFailed(format!("{what}: {e}")))?;
    if !out.status.success() {
        return Err(GlideError::ProcessFailed(format!(
            "{what}: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub struct GlideSession {
    serial: String,
    adb: PathBuf,
    port: u16,
    server: Child,
    writer: Mutex<TcpStream>,
    alive: Arc<AtomicBool>,
    keyboard: Mutex<KeyboardState>,
    mouse_buttons: Mutex<u8>,
    inbox: Arc<Inbox>,
    next_clip_seq: AtomicU64,
}

impl GlideSession {
    /// Launch the server on the phone and connect. Blocks up to ~10 s.
    pub fn start(adb: &Path, serial: &str, server_jar: &Path) -> Result<Self, GlideError> {
        if !adb.exists() {
            return Err(GlideError::AdbNotFound);
        }
        let adb = adb.to_path_buf();
        if !server_jar.exists() {
            return Err(GlideError::BinaryNotFound(server_jar.display().to_string()));
        }

        let mut push = adb_cmd(&adb, serial);
        push.arg("push").arg(server_jar).arg(DEVICE_JAR);
        run_ok(push, "adb push scrcpy-server")?;

        // Free local port.
        let port = TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map_err(|e| GlideError::Io(e.to_string()))?
            .port();
        let scid: u32 = rand_scid();
        let scid_hex = format!("{scid:08x}");

        let mut fwd = adb_cmd(&adb, serial);
        fwd.args([
            "forward",
            &format!("tcp:{port}"),
            &format!("localabstract:scrcpy_{scid_hex}"),
        ]);
        run_ok(fwd, "adb forward")?;

        let mut srv = adb_cmd(&adb, serial);
        srv.args([
            "shell",
            &format!("CLASSPATH={DEVICE_JAR}"),
            "app_process",
            "/",
            "com.genymobile.scrcpy.Server",
            SERVER_VERSION,
            &format!("scid={scid_hex}"),
            "log_level=info",
            "video=false",
            "audio=false",
            "control=true",
            "tunnel_forward=true",
            "cleanup=false",
            "send_device_meta=false",
            // With autosync on (scrcpy's default) the server pushes every phone clipboard change
            // and ignores GET_CLIPBOARD with copy_key 0 (Controller.getClipboard at v4.1). Off,
            // it answers GET_CLIPBOARD instead, so the phone clipboard is read only on request.
            "clipboard_autosync=false",
        ]);
        srv.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut server = srv
            .spawn()
            .map_err(|e| GlideError::ProcessFailed(format!("spawn server: {e}")))?;

        let stream = match connect_with_retry(port, &mut server) {
            Ok(s) => s,
            Err(e) => {
                let _ = server.kill();
                remove_forward(&adb, serial, port);
                return Err(e);
            }
        };
        stream.set_nodelay(true).ok();
        stream.set_read_timeout(None).ok();

        let alive = Arc::new(AtomicBool::new(true));
        let inbox = Arc::new(Inbox::default());
        // Read device->client messages (always draining, so the server never blocks); death =
        // socket EOF.
        let mut reader = stream
            .try_clone()
            .map_err(|e| GlideError::Io(e.to_string()))?;
        let (alive_r, inbox_r) = (alive.clone(), inbox.clone());
        std::thread::spawn(move || {
            let mut parser = protocol::DeviceMessageParser::new();
            let mut buf = vec![0u8; 16 * 1024];
            loop {
                let n = match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                let had_error = parser.error().is_some();
                let msgs = parser.push(&buf[..n]);
                let new_error = if had_error { None } else { parser.error().map(str::to_string) };
                if msgs.is_empty() && new_error.is_none() {
                    continue;
                }
                let mut st = inbox_r.state.lock().unwrap();
                for m in msgs {
                    match m {
                        protocol::DeviceMessage::Clipboard(t) => {
                            st.clipboard = Some(t);
                            st.clipboard_gen += 1;
                        }
                        protocol::DeviceMessage::AckClipboard(seq) => st.acked = st.acked.max(seq),
                        protocol::DeviceMessage::UhidOutput { .. } => {}
                    }
                }
                if let Some(e) = new_error {
                    eprintln!("glide: device messages no longer parsed: {e}");
                    st.error = Some(e);
                }
                drop(st);
                inbox_r.cond.notify_all();
            }
            alive_r.store(false, Ordering::SeqCst);
            inbox_r.state.lock().unwrap().closed = true;
            inbox_r.cond.notify_all();
        });

        let s = GlideSession {
            serial: serial.to_string(),
            adb,
            port,
            server,
            writer: Mutex::new(stream),
            alive,
            keyboard: Mutex::new(KeyboardState::new()),
            mouse_buttons: Mutex::new(0),
            inbox,
            next_clip_seq: AtomicU64::new(1),
        };
        s.send(&protocol::uhid_create(
            hid::HID_ID_MOUSE,
            0,
            0,
            "MirrorForge Mouse",
            hid::MOUSE_DESC,
        ))?;
        s.send(&protocol::uhid_create(
            hid::HID_ID_KEYBOARD,
            0,
            0,
            "MirrorForge Keyboard",
            hid::KEYBOARD_DESC,
        ))?;
        Ok(s)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn serial(&self) -> &str {
        &self.serial
    }

    /// Send a prebuilt control message (e.g. `protocol::inject_touch`).
    pub fn send_msg(&self, msg: &[u8]) -> Result<(), GlideError> {
        self.send(msg)
    }

    fn send(&self, msg: &[u8]) -> Result<(), GlideError> {
        let mut w = self.writer.lock().map_err(|_| GlideError::Io("poisoned".into()))?;
        w.write_all(msg).map_err(|e| {
            self.alive.store(false, Ordering::SeqCst);
            GlideError::Io(e.to_string())
        })
    }

    /// Relative pointer move; large deltas are split across reports.
    pub fn mouse_move(&self, dx: i32, dy: i32) -> Result<(), GlideError> {
        let buttons = *self.mouse_buttons.lock().unwrap();
        for (sx, sy) in hid::split_delta(dx, dy) {
            let r = hid::mouse_report(buttons, sx, sy, 0, 0);
            self.send(&protocol::uhid_input(hid::HID_ID_MOUSE, &r))?;
        }
        Ok(())
    }

    /// Pointer move in steps of <=2 counts (linear, no acceleration). Use for anything positional.
    pub fn mouse_move_fine(&self, dx: i32, dy: i32) -> Result<(), GlideError> {
        let buttons = *self.mouse_buttons.lock().unwrap();
        for (sx, sy) in hid::split_delta_max(dx, dy, 2) {
            let r = hid::mouse_report(buttons, sx, sy, 0, 0);
            self.send(&protocol::uhid_input(hid::HID_ID_MOUSE, &r))?;
        }
        Ok(())
    }

    /// Like `mouse_move_fine` but paces reports so Android doesn't merge them (merging brings
    /// pointer acceleration back). Used for the entry offset, where position accuracy matters.
    pub fn mouse_move_paced(&self, dx: i32, dy: i32) -> Result<(), GlideError> {
        let buttons = *self.mouse_buttons.lock().unwrap();
        for (sx, sy) in hid::split_delta_max(dx, dy, 2) {
            let r = hid::mouse_report(buttons, sx, sy, 0, 0);
            self.send(&protocol::uhid_input(hid::HID_ID_MOUSE, &r))?;
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        Ok(())
    }

    pub fn mouse_button(&self, button: u8, down: bool) -> Result<(), GlideError> {
        let mut b = self.mouse_buttons.lock().unwrap();
        if down {
            *b |= button;
        } else {
            *b &= !button;
        }
        let r = hid::mouse_report(*b, 0, 0, 0, 0);
        drop(b);
        self.send(&protocol::uhid_input(hid::HID_ID_MOUSE, &r))
    }

    pub fn mouse_wheel(&self, wheel: i8, hpan: i8) -> Result<(), GlideError> {
        let b = *self.mouse_buttons.lock().unwrap();
        let r = hid::mouse_report(b, 0, 0, wheel, hpan);
        self.send(&protocol::uhid_input(hid::HID_ID_MOUSE, &r))
    }

    /// Returns false if the VK has no HID mapping (nothing sent).
    pub fn key(&self, vk: u32, down: bool) -> Result<bool, GlideError> {
        let report = {
            let mut k = self.keyboard.lock().unwrap();
            if !k.apply(vk, down) {
                return Ok(false);
            }
            k.report()
        };
        self.send(&protocol::uhid_input(hid::HID_ID_KEYBOARD, &report))?;
        Ok(true)
    }

    /// Release every held key and button so nothing stays stuck on the phone.
    pub fn release_all(&self) {
        self.keyboard.lock().unwrap().release_all();
        *self.mouse_buttons.lock().unwrap() = 0;
        let _ = self.send(&protocol::uhid_input(hid::HID_ID_KEYBOARD, &[0u8; 8]));
        let _ = self.send(&protocol::uhid_input(hid::HID_ID_MOUSE, &[0u8; 5]));
    }

    /// Set the phone clipboard (SET_CLIPBOARD). Returns the sequence number the phone will
    /// acknowledge (see `wait_clipboard_ack`). Text over scrcpy's limit is refused.
    pub fn set_clipboard(&self, text: &str, paste: bool) -> Result<u64, GlideError> {
        if text.len() > protocol::CLIPBOARD_TEXT_MAX_LENGTH {
            return Err(GlideError::Io(format!(
                "clipboard text is {} bytes; scrcpy accepts at most {}",
                text.len(),
                protocol::CLIPBOARD_TEXT_MAX_LENGTH
            )));
        }
        let seq = self.next_clip_seq.fetch_add(1, Ordering::SeqCst);
        self.send(&protocol::set_clipboard(seq, paste, text))?;
        Ok(seq)
    }

    /// Wait until the phone acknowledged SET_CLIPBOARD `seq`. False on timeout / dead session.
    pub fn wait_clipboard_ack(&self, seq: u64, timeout: Duration) -> bool {
        let st = self.inbox.state.lock().unwrap();
        let (st, _) = self
            .inbox
            .cond
            .wait_timeout_while(st, timeout, |s| s.acked < seq && !s.closed && s.error.is_none())
            .unwrap();
        st.acked >= seq
    }

    /// Ask the phone for its clipboard text (GET_CLIPBOARD, no key press). The phone answers
    /// only if its clipboard holds text; collect the answer with `clipboard_reply`.
    pub fn request_clipboard(&self) -> Result<ClipboardTicket, GlideError> {
        let gen = {
            let st = self.inbox.state.lock().unwrap();
            if let Some(e) = &st.error {
                return Err(GlideError::Io(format!("device messages unreadable: {e}")));
            }
            if st.closed || !self.is_alive() {
                return Err(GlideError::Io("session closed".into()));
            }
            st.clipboard_gen
        };
        self.send(&protocol::get_clipboard(0))?;
        Ok(ClipboardTicket(gen))
    }

    /// The phone's clipboard text sent after `ticket` was taken, waiting up to `timeout`
    /// (`Duration::ZERO` = just check). None = no answer (yet).
    pub fn clipboard_reply(&self, ticket: ClipboardTicket, timeout: Duration) -> Option<String> {
        let st = self.inbox.state.lock().unwrap();
        let (st, _) = self
            .inbox
            .cond
            .wait_timeout_while(st, timeout, |s| {
                s.clipboard_gen <= ticket.0 && !s.closed && s.error.is_none()
            })
            .unwrap();
        if st.clipboard_gen > ticket.0 {
            st.clipboard.clone()
        } else {
            None
        }
    }

    /// Request + wait: the phone clipboard text, or `Ok(None)` if no answer came within
    /// `timeout` (the phone clipboard is empty or holds no text).
    pub fn get_clipboard(&self, timeout: Duration) -> Result<Option<String>, GlideError> {
        let t = self.request_clipboard()?;
        Ok(self.clipboard_reply(t, timeout))
    }

    /// Why device->client messages stopped being parsed, if they did.
    pub fn device_stream_error(&self) -> Option<String> {
        self.inbox.state.lock().unwrap().error.clone()
    }

    pub fn stop(&mut self) {
        self.release_all();
        let _ = self.send(&protocol::uhid_destroy(hid::HID_ID_MOUSE));
        let _ = self.send(&protocol::uhid_destroy(hid::HID_ID_KEYBOARD));
        if let Ok(w) = self.writer.lock() {
            let _ = w.shutdown(std::net::Shutdown::Both);
        }
        let _ = self.server.kill();
        let _ = self.server.wait();
        remove_forward(&self.adb, &self.serial, self.port);
        self.alive.store(false, Ordering::SeqCst);
    }
}

impl Drop for GlideSession {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Its own file: pushing it again must never touch the one a running Glide session was started from.
const TOUCH_JAR: &str = "/data/local/tmp/miroglide-touch-server.jar";

fn touch_server_args(scid_hex: &str, display_id: i32) -> Vec<String> {
    [
        "shell",
        &format!("CLASSPATH={TOUCH_JAR}"),
        "app_process",
        "/",
        "com.genymobile.scrcpy.Server",
        SERVER_VERSION,
        &format!("scid={scid_hex}"),
        "log_level=warn",
        "video=false",
        "audio=false",
        "control=true",
        "tunnel_forward=true",
        "cleanup=false",
        "send_device_meta=false",
        "clipboard_autosync=false",
        // Without video the server puts touches at the raw coordinates of this display.
        &format!("display_id={display_id}"),
    ]
    .map(str::to_string)
    .to_vec()
}

/// A control-only session that only touches, on one display (e.g. the virtual display of an app
/// window). Unlike [`GlideSession`] it adds no mouse or keyboard to the phone.
pub struct TouchSession {
    serial: String,
    adb: PathBuf,
    port: u16,
    server: Child,
    writer: Mutex<TcpStream>,
    alive: Arc<AtomicBool>,
}

impl TouchSession {
    /// Launch the server on the phone and connect. Blocks up to ~10 s.
    pub fn start(adb: &Path, serial: &str, server_jar: &Path, display_id: i32) -> Result<Self, GlideError> {
        if !adb.exists() {
            return Err(GlideError::AdbNotFound);
        }
        if !server_jar.exists() {
            return Err(GlideError::BinaryNotFound(server_jar.display().to_string()));
        }
        let mut push = adb_cmd(adb, serial);
        push.arg("push").arg(server_jar).arg(TOUCH_JAR);
        run_ok(push, "adb push scrcpy-server")?;

        let scid_hex = format!("{:08x}", rand_scid());
        let mut fwd = adb_cmd(adb, serial);
        fwd.args(["forward", "tcp:0", &format!("localabstract:scrcpy_{scid_hex}")]);
        let port = run_ok(fwd, "adb forward")?;
        let port: u16 = port.parse().map_err(|_| GlideError::ProcessFailed(format!("adb forward: {port}")))?;

        let mut srv = adb_cmd(adb, serial);
        srv.args(touch_server_args(&scid_hex, display_id));
        srv.stdout(Stdio::piped()).stderr(Stdio::null());
        let mut server = match srv.spawn() {
            Ok(c) => c,
            Err(e) => {
                remove_forward(adb, serial, port);
                return Err(GlideError::ProcessFailed(format!("spawn server: {e}")));
            }
        };
        let connected = connect_with_retry(port, &mut server).and_then(|s| {
            s.set_nodelay(true).ok();
            s.set_read_timeout(None).ok();
            // A connection that hangs must not hold up the caller; see `send`.
            s.set_write_timeout(Some(Duration::from_secs(2))).ok();
            s.try_clone().map(|r| (s, r)).map_err(|e| GlideError::Io(e.to_string()))
        });
        let (stream, mut reader) = match connected {
            Ok(both) => both,
            Err(e) => {
                let _ = server.kill();
                let _ = server.wait();
                remove_forward(adb, serial, port);
                return Err(e);
            }
        };
        // Both are read to the end, so that the server never waits for us.
        if let Some(mut out) = server.stdout.take() {
            std::thread::spawn(move || std::io::copy(&mut out, &mut std::io::sink()));
        }
        let alive = Arc::new(AtomicBool::new(true));
        let alive_r = alive.clone();
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut reader, &mut std::io::sink());
            alive_r.store(false, Ordering::SeqCst);
        });
        Ok(TouchSession {
            serial: serial.to_string(),
            adb: adb.to_path_buf(),
            port,
            server,
            writer: Mutex::new(stream),
            alive,
        })
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Sends prebuilt messages (`protocol::inject_finger`), one or more in a row. After an error
    /// the session is dead: part of a message may have been sent.
    pub fn send(&self, messages: &[u8]) -> Result<(), GlideError> {
        if !self.is_alive() {
            return Err(GlideError::Io("session closed".into()));
        }
        let mut w = self.writer.lock().map_err(|_| GlideError::Io("poisoned".into()))?;
        w.write_all(messages).map_err(|e| {
            self.alive.store(false, Ordering::SeqCst);
            GlideError::Io(e.to_string())
        })
    }
}

impl Drop for TouchSession {
    fn drop(&mut self) {
        if let Ok(w) = self.writer.lock() {
            let _ = w.shutdown(std::net::Shutdown::Both);
        }
        let _ = self.server.kill();
        let _ = self.server.wait();
        remove_forward(&self.adb, &self.serial, self.port);
    }
}

fn remove_forward(adb: &Path, serial: &str, port: u16) {
    let mut c = adb_cmd(adb, serial);
    c.args(["forward", "--remove", &format!("tcp:{port}")]);
    let _ = c.output();
}

/// With `tunnel_forward`, the server writes one dummy byte once it accepts us; a connect that
/// succeeds before the server listens is closed by adb, which shows up as EOF here.
fn connect_with_retry(port: u16, server: &mut Child) -> Result<TcpStream, GlideError> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut last = String::from("timed out");
    while Instant::now() < deadline {
        if let Ok(Some(status)) = server.try_wait() {
            let mut err = String::new();
            if let Some(mut o) = server.stdout.take() {
                let _ = o.read_to_string(&mut err);
            }
            return Err(GlideError::ProcessFailed(format!(
                "scrcpy-server exited early ({status}): {}",
                err.trim()
            )));
        }
        match TcpStream::connect_timeout(
            &format!("127.0.0.1:{port}").parse().unwrap(),
            Duration::from_millis(500),
        ) {
            Ok(mut s) => {
                s.set_read_timeout(Some(Duration::from_millis(800))).ok();
                let mut b = [0u8; 1];
                match s.read(&mut b) {
                    Ok(1) => return Ok(s),
                    Ok(_) => last = "server closed connection (not ready)".into(),
                    Err(e) => last = format!("no dummy byte: {e}"),
                }
            }
            Err(e) => last = e.to_string(),
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(GlideError::ProcessFailed(format!("could not connect to scrcpy-server: {last}")))
}

fn rand_scid() -> u32 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() ^ (d.as_secs() as u32).rotate_left(13))
        .unwrap_or(0x1234_5678);
    n & 0x7FFF_FFFF
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_touch_session_names_its_display_and_has_its_own_server_file() {
        let args = touch_server_args("0000abcd", 24);
        assert!(args.contains(&"display_id=24".to_string()));
        assert!(args.contains(&"video=false".to_string()));
        assert!(args.contains(&"scid=0000abcd".to_string()));
        assert_ne!(TOUCH_JAR, DEVICE_JAR);
    }
}
