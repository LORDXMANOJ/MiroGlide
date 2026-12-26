//! Screenshots and screen recordings of the phone, saved on the PC.
//!
//! Screenshots: `adb exec-out screencap -p` -> Pictures\MiroGlide\Screenshots.
//! Recordings: scrcpy 4.1 `--record` with no window -> Videos\MiroGlide\Recordings.
//! Recordings are MKV so a recording that is stopped (or a cable that is pulled) still
//! leaves a playable file.

use crate::adb::adb_path;
use crate::files::{exec_out, unique_local};
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureItem {
    pub name: String,
    pub path: String,
    pub size: u64,
    /// Unix milliseconds.
    pub modified_ms: u64,
    /// "screenshot" or "recording".
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStatus {
    pub recording: bool,
    pub started_ms: Option<u64>,
    pub path: Option<String>,
    /// Set when a recording stopped by itself (e.g. the phone was unplugged).
    pub stopped_reason: Option<String>,
}

pub struct Dirs {
    pub screenshots: PathBuf,
    pub recordings: PathBuf,
}

/// File-name stamp from the UI's local clock, e.g. "2026-11-20 14-03-22".
pub fn valid_stamp(stamp: &str) -> bool {
    !stamp.is_empty()
        && stamp.len() <= 32
        && stamp.chars().all(|c| c.is_ascii_digit() || c == '-' || c == ' ')
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn item(path: &Path, kind: &str) -> Option<CaptureItem> {
    let meta = std::fs::metadata(path).ok()?;
    Some(CaptureItem {
        name: path.file_name()?.to_string_lossy().to_string(),
        path: path.to_string_lossy().to_string(),
        size: meta.len(),
        modified_ms: meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
        kind: kind.into(),
    })
}

// ---------- screenshots ----------

pub async fn screenshot(serial: &str, dirs: &Dirs, stamp: &str) -> Result<CaptureItem, String> {
    let bytes = exec_out(serial, "screencap -p", Duration::from_secs(15)).await?;
    if !bytes.starts_with(b"\x89PNG") {
        return Err("The phone didn't send a picture. Unlock it and try again.".into());
    }
    std::fs::create_dir_all(&dirs.screenshots)
        .map_err(|e| format!("Couldn't make the Screenshots folder: {e}"))?;
    let path = unique_local(&dirs.screenshots, &format!("Screenshot {stamp}.png"));
    std::fs::write(&path, &bytes).map_err(|e| format!("Couldn't save the screenshot: {e}"))?;
    item(&path, "screenshot").ok_or_else(|| "Couldn't save the screenshot".into())
}

/// Screenshots and recordings, newest first.
pub fn list(dirs: &Dirs) -> Vec<CaptureItem> {
    let mut out = Vec::new();
    for (dir, kind, exts) in [
        (&dirs.screenshots, "screenshot", &["png", "jpg", "jpeg"][..]),
        (&dirs.recordings, "recording", &["mkv", "mp4"][..]),
    ] {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let ext = p
                .extension()
                .map(|x| x.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if p.is_file() && exts.contains(&ext.as_str()) {
                if let Some(it) = item(&p, kind) {
                    out.push(it);
                }
            }
        }
    }
    out.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms));
    out
}

/// Accepts only files inside the two capture folders.
pub fn inside_captures(dirs: &Dirs, path: &str) -> Result<PathBuf, String> {
    let p = std::fs::canonicalize(path).map_err(|_| "That file isn't there any more".to_string())?;
    let ok = [&dirs.screenshots, &dirs.recordings]
        .iter()
        .filter_map(|d| std::fs::canonicalize(d).ok())
        .any(|d| p.starts_with(&d));
    if ok && p.is_file() {
        Ok(p)
    } else {
        Err("That file isn't one of your captures".into())
    }
}

// ---------- recording ----------

struct Recording {
    child: Child,
    path: PathBuf,
    started_ms: u64,
    stderr: Arc<Mutex<String>>,
}

static RECORDING: Mutex<Option<Recording>> = Mutex::new(None);
static LAST_STOP: Mutex<Option<String>> = Mutex::new(None);

fn scrcpy_path() -> Option<PathBuf> {
    let file = if cfg!(windows) { "scrcpy.exe" } else { "scrcpy" };
    let p = adb_path()?.parent()?.join(file);
    p.is_file().then_some(p)
}

fn spawn_scrcpy(scrcpy: &Path, serial: &str, out: &Path, audio: bool) -> Result<(Child, Arc<Mutex<String>>), String> {
    let mut args: Vec<String> = vec![
        "-s".into(),
        serial.into(),
        format!("--record={}", out.display()),
        "--record-format=mkv".into(),
        "--no-window".into(),
        "--no-control".into(),
        "--max-size=1920".into(),
        "--video-bit-rate=8M".into(),
        "--max-fps=60".into(),
    ];
    if audio {
        // Records what the phone plays and keeps the sound on the phone too (Android 13+).
        args.push("--audio-source=playback".into());
        args.push("--audio-dup".into());
    } else {
        args.push("--no-audio".into());
    }
    let mut cmd = Command::new(scrcpy);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    if let Some(dir) = scrcpy.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(crate::files::CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| format!("Couldn't start recording: {e}"))?;
    let buf = Arc::new(Mutex::new(String::new()));
    if let Some(mut err) = child.stderr.take() {
        let b = buf.clone();
        std::thread::spawn(move || {
            let mut chunk = [0u8; 1024];
            while let Ok(n) = err.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                if let Ok(mut s) = b.lock() {
                    s.push_str(&String::from_utf8_lossy(&chunk[..n]));
                    if s.len() > 16_000 {
                        let cut = s.len() - 8_000;
                        let cut = (cut..s.len()).find(|i| s.is_char_boundary(*i)).unwrap_or(0);
                        s.drain(..cut);
                    }
                }
            }
        });
    }
    Ok((child, buf))
}

fn last_error_line(buf: &Arc<Mutex<String>>) -> String {
    buf.lock()
        .ok()
        .and_then(|s| {
            s.lines()
                .rev()
                .find(|l| l.contains("ERROR"))
                .or_else(|| s.lines().rev().find(|l| !l.trim().is_empty()))
                .map(|l| l.trim().trim_start_matches("ERROR: ").to_string())
        })
        .unwrap_or_default()
}

/// A recording is running. Unlike [`status`], this doesn't use up the "stopped" message.
pub fn is_recording() -> bool {
    RECORDING
        .lock()
        .is_ok_and(|mut g| g.as_mut().is_some_and(|r| matches!(r.child.try_wait(), Ok(None))))
}

pub fn status() -> RecordingStatus {
    let mut guard = match RECORDING.lock() {
        Ok(g) => g,
        Err(_) => {
            return RecordingStatus { recording: false, started_ms: None, path: None, stopped_reason: None }
        }
    };
    if let Some(rec) = guard.as_mut() {
        if let Ok(Some(_)) = rec.child.try_wait() {
            // Ended on its own: usually the phone was unplugged or locked the screen away.
            let reason = format!(
                "Recording stopped by itself. {}",
                last_error_line(&rec.stderr)
            );
            *guard = None;
            if let Ok(mut l) = LAST_STOP.lock() {
                *l = Some(reason.trim().to_string());
            }
        }
    }
    let stopped_reason = LAST_STOP.lock().ok().and_then(|mut l| l.take());
    match guard.as_ref() {
        Some(r) => RecordingStatus {
            recording: true,
            started_ms: Some(r.started_ms),
            path: Some(r.path.to_string_lossy().to_string()),
            stopped_reason,
        },
        None => RecordingStatus { recording: false, started_ms: None, path: None, stopped_reason },
    }
}

pub async fn start_recording(serial: &str, dirs: &Dirs, stamp: &str) -> Result<RecordingStatus, String> {
    if status().recording {
        return Err("Already recording".into());
    }
    let scrcpy = scrcpy_path()
        .ok_or_else(|| "The screen tools (scrcpy) are missing from the app's bin folder.".to_string())?;
    std::fs::create_dir_all(&dirs.recordings)
        .map_err(|e| format!("Couldn't make the Recordings folder: {e}"))?;
    let out = unique_local(&dirs.recordings, &format!("Screen recording {stamp}.mkv"));

    let mut last_err = String::new();
    for audio in [true, false] {
        let turn = crate::scrcpy_gate::turn().await;
        let (mut child, buf) = spawn_scrcpy(&scrcpy, serial, &out, audio)?;
        // Give scrcpy a moment: if sound can't be recorded on this phone it exits quickly,
        // and we try again without sound.
        tokio::time::sleep(Duration::from_millis(2500)).await;
        match child.try_wait() {
            Ok(None) => {
                turn.started();
                let rec = Recording { child, path: out.clone(), started_ms: now_ms(), stderr: buf };
                let started = rec.started_ms;
                if let Ok(mut g) = RECORDING.lock() {
                    *g = Some(rec);
                }
                return Ok(RecordingStatus {
                    recording: true,
                    started_ms: Some(started),
                    path: Some(out.to_string_lossy().to_string()),
                    stopped_reason: None,
                });
            }
            _ => {
                last_err = last_error_line(&buf);
                let _ = std::fs::remove_file(&out);
            }
        }
    }
    Err(if last_err.is_empty() {
        "Recording didn't start. Unlock your phone and try again.".into()
    } else {
        format!("Recording didn't start: {last_err}")
    })
}

pub fn stop_recording() -> Result<Option<CaptureItem>, String> {
    let rec = RECORDING.lock().ok().and_then(|mut g| g.take());
    let Some(mut rec) = rec else {
        return Ok(None);
    };
    let _ = rec.child.kill();
    let _ = rec.child.wait();
    // Let the file system settle before reading its size.
    std::thread::sleep(Duration::from_millis(200));
    match item(&rec.path, "recording") {
        Some(it) if it.size > 0 => Ok(Some(it)),
        _ => {
            let _ = std::fs::remove_file(&rec.path);
            Err("The recording was empty. Try recording for a little longer.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps() {
        assert!(valid_stamp("2026-11-20 14-03-22"));
        assert!(!valid_stamp("../x"));
        assert!(!valid_stamp(""));
    }
}
