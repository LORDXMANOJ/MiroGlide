//! Mirror screen: shows the phone's screen in a scrcpy 4.1 window (one at a time).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
const SCRCPY_FILE: &str = "scrcpy.exe";
#[cfg(not(windows))]
const SCRCPY_FILE: &str = "scrcpy";

/// Mirror options. Defaults: H.264, 8 Mbps, 60 fps, stay awake, sound on.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MirrorOptions {
    /// "h264", "h265" or "av1".
    pub codec: String,
    pub bit_rate_mbps: u32,
    pub max_fps: u32,
    /// Longest side in pixels; 0 = phone's full resolution.
    pub max_size: u32,
    pub audio: bool,
    pub stay_awake: bool,
    pub turn_screen_off: bool,
}

impl Default for MirrorOptions {
    fn default() -> Self {
        Self {
            codec: "h264".into(),
            bit_rate_mbps: 8,
            max_fps: 60,
            max_size: 0,
            audio: true,
            stay_awake: true,
            turn_screen_off: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MirrorStatus {
    pub running: bool,
    pub serial: Option<String>,
    /// Why the last mirror window closed, when it was an error.
    pub error: Option<String>,
}

struct Session {
    child: Option<Child>,
    serial: Option<String>,
    last_error: Option<String>,
    /// Last error line scrcpy printed (read in the background).
    stderr: Option<Arc<StdMutex<Option<String>>>>,
}

static SESSION: Mutex<Session> = Mutex::const_new(Session {
    child: None,
    serial: None,
    last_error: None,
    stderr: None,
});

/// `bin/scrcpy.exe` next to adb.
fn scrcpy_path() -> Option<PathBuf> {
    let adb = crate::adb::adb_path()?;
    let p = adb.parent()?.join(SCRCPY_FILE);
    p.is_file().then_some(p)
}

pub fn build_args(serial: &str, o: &MirrorOptions, title: &str) -> Vec<String> {
    let codec = match o.codec.as_str() {
        "h265" | "av1" => o.codec.as_str(),
        _ => "h264",
    };
    let mut a = vec![
        format!("--serial={serial}"),
        format!("--video-codec={codec}"),
        format!("--video-bit-rate={}M", o.bit_rate_mbps.clamp(1, 64)),
        format!("--max-fps={}", o.max_fps.clamp(15, 120)),
        format!("--window-title={title}"),
    ];
    if o.max_size > 0 {
        a.push(format!("--max-size={}", o.max_size.clamp(480, 4096)));
    }
    if !o.audio {
        a.push("--no-audio".into());
    }
    if o.stay_awake {
        a.push("--stay-awake".into());
    }
    if o.turn_screen_off {
        a.push("--turn-screen-off".into());
    }
    a
}

/// Opens the mirror window. Errors when one is already open.
pub async fn start(serial: &str, options: MirrorOptions, title: &str) -> Result<(), String> {
    let mut s = SESSION.lock().await;
    if let Some(child) = s.child.as_mut() {
        if matches!(child.try_wait(), Ok(None)) {
            return Err("Your phone's screen is already showing.".into());
        }
        s.child = None;
    }
    let exe = scrcpy_path().ok_or("The screen mirroring tool (scrcpy) is missing from the app's bin folder.")?;
    let mut cmd = Command::new(&exe);
    cmd.args(build_args(serial, &options, title))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    if let Some(dir) = exe.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let turn = crate::scrcpy_gate::turn().await;
    let mut child = cmd.spawn().map_err(|e| format!("Couldn't open the mirror window: {e}"))?;
    turn.started_in(Duration::from_secs(2));

    let sink = Arc::new(StdMutex::new(None));
    if let Some(err) = child.stderr.take() {
        let sink = sink.clone();
        tauri::async_runtime::spawn(async move {
            let mut lines = BufReader::new(err).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if line.contains("ERROR") {
                    if let Ok(mut s) = sink.lock() {
                        *s = Some(line.trim().trim_start_matches("ERROR:").trim().to_string());
                    }
                }
            }
        });
    }
    s.child = Some(child);
    s.serial = Some(serial.to_string());
    s.last_error = None;
    s.stderr = Some(sink);
    Ok(())
}

pub async fn stop() {
    let mut s = SESSION.lock().await;
    if let Some(mut child) = s.child.take() {
        let _ = child.kill().await;
    }
    s.serial = None;
    s.last_error = None;
}

pub async fn status() -> MirrorStatus {
    let mut s = SESSION.lock().await;
    if let Some(child) = s.child.as_mut() {
        match child.try_wait() {
            Ok(None) => {
                return MirrorStatus { running: true, serial: s.serial.clone(), error: None };
            }
            Ok(Some(code)) => {
                let printed = s.stderr.as_ref().and_then(|m| m.lock().ok().and_then(|g| g.clone()));
                s.last_error = (!code.success()).then(|| {
                    printed.unwrap_or_else(|| "The mirror window closed unexpectedly.".into())
                });
            }
            Err(e) => s.last_error = Some(e.to_string()),
        }
        s.child = None;
        s.serial = None;
    }
    MirrorStatus { running: false, serial: None, error: s.last_error.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_args() {
        let a = build_args("ABC", &MirrorOptions::default(), "Phone");
        assert!(a.contains(&"--video-codec=h264".to_string()));
        assert!(a.contains(&"--video-bit-rate=8M".to_string()));
        assert!(a.contains(&"--max-fps=60".to_string()));
        assert!(a.contains(&"--stay-awake".to_string()));
        assert!(!a.contains(&"--no-audio".to_string()));
        assert!(!a.iter().any(|x| x.starts_with("--max-size")));
    }

    #[test]
    fn bad_codec_falls_back() {
        let o = MirrorOptions { codec: "evil --foo".into(), ..Default::default() };
        assert!(build_args("A", &o, "t").contains(&"--video-codec=h264".to_string()));
    }
}
