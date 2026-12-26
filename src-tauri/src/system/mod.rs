//! Shared helpers for running external tools (adb, scrcpy) without a console window.

use std::path::Path;
use std::time::Duration;
use tokio::process::Command;

/// Windows `CREATE_NO_WINDOW`: stops a console flashing up for every adb call.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Default time limit for a single adb call. A phone that stops answering must never
/// freeze the UI.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(6);

/// Runs `program args…` and returns trimmed stdout, or a short plain-language error.
pub async fn run(program: &Path, args: &[&str], timeout: Duration) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| format!("{} took too long to answer", display_name(program)))?
        .map_err(|e| format!("Could not start {}: {e}", display_name(program)))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!(
                "{} failed ({:?})",
                display_name(program),
                output.status.code()
            )
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn display_name(program: &Path) -> String {
    program
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "tool".into())
}
