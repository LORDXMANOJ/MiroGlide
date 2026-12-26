//! Tools section backend: logs (logcat), one-shot shell commands, inspector (processes and
//! package details), automation steps and phone controls. Ported from the old app's
//! `devtools/` and `device_control/` folders.

pub mod automation;
pub mod control;
pub mod inspector;
pub mod logcat;

use serde::Serialize;
use std::time::{Duration, Instant};
use tokio::process::Command;

#[cfg(windows)]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Longest time a one-shot shell command may run.
pub const SHELL_TIMEOUT: Duration = Duration::from_secs(20);

pub fn valid_serial(serial: &str) -> bool {
    !serial.is_empty()
        && serial.len() <= 128
        && serial
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_'))
}

pub fn check_serial(serial: &str) -> Result<(), String> {
    if valid_serial(serial) {
        Ok(())
    } else {
        Err("Unknown phone".into())
    }
}

/// adb command with the console window hidden.
pub(crate) fn adb_command() -> Result<Command, String> {
    let path = crate::adb::adb_path()
        .ok_or_else(|| crate::adb::discovery::MISSING_MESSAGE.to_string())?;
    let mut cmd = Command::new(path);
    cmd.kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    Ok(cmd)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellResult {
    pub command: String,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
}

const MAX_OUTPUT: usize = 512 * 1024;

fn clip(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_OUTPUT)])
        .trim_end()
        .to_string();
    if bytes.len() > MAX_OUTPUT {
        format!("{s}\n... (output cut at 512 KB)")
    } else {
        s
    }
}

/// Runs `adb -s <serial> shell <command>` and returns everything, even on a non-zero exit.
pub async fn run_shell(serial: &str, command: &str) -> Result<ShellResult, String> {
    check_serial(serial)?;
    let command = command.trim();
    if command.is_empty() {
        return Err("Type a command first.".into());
    }
    if command.len() > 4000 {
        return Err("That command is too long.".into());
    }
    let mut cmd = adb_command()?;
    cmd.args(["-s", serial, "shell", command]);
    let start = Instant::now();
    let output = tokio::time::timeout(SHELL_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "The command took longer than 20 seconds and was stopped.".to_string())?
        .map_err(|e| format!("Could not start adb: {e}"))?;
    Ok(ShellResult {
        command: command.to_string(),
        stdout: clip(&output.stdout),
        stderr: clip(&output.stderr),
        exit_code: output.status.code(),
        duration_ms: start.elapsed().as_millis() as u64,
    })
}

/// Saves text (for example exported logs) into the user's Downloads folder; returns the path.
pub fn save_to_downloads(file_stem: &str, text: &str) -> Result<String, String> {
    let stem: String = file_stem
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(64)
        .collect();
    let stem = if stem.is_empty() {
        "miroglide".to_string()
    } else {
        stem
    };
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .ok_or("Could not find your Downloads folder.")?;
    let dir = std::path::PathBuf::from(home).join("Downloads");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not open Downloads: {e}"))?;
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = dir.join(format!("{stem}-{secs}.txt"));
    std::fs::write(&path, text).map_err(|e| format!("Could not save the file: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serials() {
        assert!(valid_serial("0A1B2C3D4E5F6789"));
        assert!(valid_serial("10.0.0.2:5555"));
        assert!(!valid_serial("a b"));
        assert!(!valid_serial("x;rm"));
        assert!(!valid_serial(""));
    }
}
