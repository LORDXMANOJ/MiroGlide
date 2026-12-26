//! Live logcat stream. One stream at a time; lines are sent to the window in small batches
//! on the `tools://logcat` event. `tools://logcat-ended` fires when the stream stops.

use serde::Serialize;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const EVENT: &str = "tools://logcat";
pub const ENDED_EVENT: &str = "tools://logcat-ended";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub id: u64,
    /// "MM-DD HH:MM:SS.mmm", empty for header lines.
    pub time: String,
    /// One of V D I W E F (S for section headers like "beginning of main").
    pub level: String,
    pub tag: String,
    pub pid: u32,
    pub message: String,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

/// Payload of the `tools://logcat` event.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogBatch {
    pub session: u64,
    pub lines: Vec<LogLine>,
}
static SESSION: Mutex<Option<(u64, Child)>> = Mutex::new(None);

/// Parses the `threadtime` format: `11-19 22:45:12.345  1234  5678 I Tag   : message`.
pub fn parse_line(line: &str) -> Option<LogLine> {
    let t = line.trim_end();
    if t.trim().is_empty() {
        return None;
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    if t.starts_with("---------") {
        return Some(LogLine {
            id,
            time: String::new(),
            level: "S".into(),
            tag: String::new(),
            pid: 0,
            message: t.trim_start_matches('-').trim().to_string(),
        });
    }
    let mut rest = t.trim_start();
    let mut fields: Vec<&str> = Vec::with_capacity(5);
    for _ in 0..5 {
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        if end == 0 {
            break;
        }
        fields.push(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    let looks_valid = fields.len() == 5
        && fields[0].len() == 5
        && fields[2].parse::<u32>().is_ok()
        && fields[4].len() == 1;
    if !looks_valid {
        return Some(LogLine {
            id,
            time: String::new(),
            level: "I".into(),
            tag: String::new(),
            pid: 0,
            message: t.trim().to_string(),
        });
    }
    let split = rest.find(": ").or_else(|| rest.strip_suffix(':').map(|s| s.len()));
    let (tag, message) = match split {
        Some(i) => (rest[..i].trim(), rest.get(i + 1..).unwrap_or("").trim()),
        None => ("", rest.trim()),
    };
    Some(LogLine {
        id,
        time: format!("{} {}", fields[0], fields[1]),
        level: fields[4].to_ascii_uppercase(),
        tag: tag.to_string(),
        pid: fields[2].parse().unwrap_or(0),
        message: message.to_string(),
    })
}

/// Stops the running stream. With `only`, stops it only when it is that session (so a
/// late "stop" from a closed view never ends a newer stream).
pub fn stop(only: Option<u64>) {
    if let Ok(mut s) = SESSION.lock() {
        if only.is_some() && s.as_ref().map(|(id, _)| *id) != only {
            return;
        }
        if let Some((_, mut child)) = s.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Starts streaming (stopping any earlier stream). Begins with the last `backlog` lines.
/// A reader thread parses lines; a sender thread emits them in batches every ~120 ms.
pub fn start(app: AppHandle, serial: String, backlog: u32) -> Result<u64, String> {
    super::check_serial(&serial)?;
    stop(None);
    let path = crate::adb::adb_path()
        .ok_or_else(|| crate::adb::discovery::MISSING_MESSAGE.to_string())?;
    let backlog = backlog.clamp(1, 5000).to_string();
    let mut cmd = Command::new(path);
    cmd.args(["-s", &serial, "logcat", "-v", "threadtime", "-T", &backlog])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(super::CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Could not start the log reader: {e}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or("Could not read the phone's logs.")?;
    let session = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
    *SESSION.lock().map_err(|_| "Logs are busy")? = Some((session, child));

    let (tx, rx) = mpsc::channel::<LogLine>();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if let Some(l) = parse_line(&line) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        }
    });
    std::thread::spawn(move || {
        let mut batch: Vec<LogLine> = Vec::with_capacity(128);
        let mut last = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(120)) {
                Ok(l) => batch.push(l),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if !batch.is_empty() && (batch.len() >= 400 || last.elapsed() >= Duration::from_millis(120)) {
                let _ = app.emit(EVENT, LogBatch { session, lines: std::mem::take(&mut batch) });
                last = Instant::now();
            }
        }
        if !batch.is_empty() {
            let _ = app.emit(EVENT, LogBatch { session, lines: batch });
        }
        let _ = app.emit(ENDED_EVENT, session);
    });
    let _ = serial;
    Ok(session)
}

/// Clears the phone's log buffer (`logcat -c`).
pub async fn clear(serial: &str) -> Result<(), String> {
    super::check_serial(serial)?;
    crate::adb::adb(&["-s", serial, "logcat", "-c"])
        .await
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_threadtime() {
        let l = parse_line(
            "11-19 22:45:12.345  1234  5678 I ActivityManager: Displayed com.app/.Main: +450ms",
        )
        .unwrap();
        assert_eq!(l.level, "I");
        assert_eq!(l.pid, 1234);
        assert_eq!(l.tag, "ActivityManager");
        assert_eq!(l.message, "Displayed com.app/.Main: +450ms");
        assert_eq!(l.time, "11-19 22:45:12.345");
    }

    #[test]
    fn parses_padded_tag_and_header() {
        let l = parse_line("11-19 22:45:12.345  1000  1000 W Tag with space  : hi").unwrap();
        assert_eq!(l.tag, "Tag with space");
        assert_eq!(l.message, "hi");
        assert_eq!(parse_line("--------- beginning of main").unwrap().level, "S");
        assert!(parse_line("   ").is_none());
    }
}
