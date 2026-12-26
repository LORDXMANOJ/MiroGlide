//! "Start MiroGlide when Windows starts": a value under the current user's Run key
//! (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`), written with `reg.exe`.
//! No extra crate needed; only touches the current user's registry.

use std::path::PathBuf;
use std::time::Duration;
use tauri::Manager;

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "MiroGlide";

fn reg_exe() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    PathBuf::from(root).join("System32").join("reg.exe")
}

fn exe_command() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| format!("Could not find MiroGlide: {e}"))?;
    Ok(format!("\"{}\"", exe.display()))
}

/// What Windows runs at sign-in: straight to the tray, without a window.
fn run_command(exe: &str) -> String {
    format!("{exe} {}", crate::tray::HIDDEN_FLAG)
}

/// Rewrites an entry made by an older version, which opened the window at sign-in.
pub async fn refresh() {
    if is_enabled().await == Ok(true) {
        let _ = set_enabled(true).await;
    }
}

/// The first time the window is closed, say where MiroGlide went.
pub fn explain_tray_once(app: &tauri::AppHandle) {
    const KEY: &str = "firstRun.trayExplained";
    let settings = app.state::<crate::settings::SettingsStore>();
    if settings.all().contains_key(KEY) {
        return;
    }
    let _ = settings.set(KEY, true.into());
    crate::notifications::toast::message(
        "MiroGlide is still running",
        "Phone notifications keep coming. To stop it, right-click the MiroGlide icon next to the clock and choose Quit.",
    );
}

/// True when the Run entry exists and points at this copy of MiroGlide.
pub async fn is_enabled() -> Result<bool, String> {
    if !cfg!(windows) {
        return Ok(false);
    }
    let out = crate::system::run(
        &reg_exe(),
        &["query", RUN_KEY, "/v", VALUE_NAME],
        Duration::from_secs(5),
    )
    .await;
    match out {
        Ok(text) => {
            let exe = exe_command()?;
            Ok(text.to_lowercase().contains(&exe.to_lowercase()))
        }
        // reg.exe exits with an error when the value does not exist.
        Err(_) => Ok(false),
    }
}

pub async fn set_enabled(enabled: bool) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("Starting with the computer is only available on Windows.".into());
    }
    let reg = reg_exe();
    if enabled {
        let command = run_command(&exe_command()?);
        crate::system::run(
            &reg,
            &["add", RUN_KEY, "/v", VALUE_NAME, "/t", "REG_SZ", "/d", &command, "/f"],
            Duration::from_secs(5),
        )
        .await
        .map(|_| ())
        .map_err(|_| "Could not turn on starting with Windows.".to_string())
    } else {
        if !is_enabled_any().await {
            return Ok(());
        }
        crate::system::run(
            &reg,
            &["delete", RUN_KEY, "/v", VALUE_NAME, "/f"],
            Duration::from_secs(5),
        )
        .await
        .map(|_| ())
        .map_err(|_| "Could not turn off starting with Windows.".to_string())
    }
}

/// True when any MiroGlide Run entry exists (even one pointing at another copy).
async fn is_enabled_any() -> bool {
    crate::system::run(
        &reg_exe(),
        &["query", RUN_KEY, "/v", VALUE_NAME],
        Duration::from_secs(5),
    )
    .await
    .is_ok()
}
