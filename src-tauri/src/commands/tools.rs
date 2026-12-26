//! Commands for the Tools section: logs, terminal, inspector, automation, phone controls.

use crate::tools::{
    self,
    automation::{self, AutomationStep},
    control::{self, ControlState, PhoneAction},
    inspector::{self, PackageDetails, ProcessInfo},
    logcat, ShellResult,
};

/// Starts the live log stream and returns its session id. Lines arrive on the
/// `tools://logcat` event; `tools://logcat-ended` carries the session id when it stops.
#[tauri::command]
pub async fn tools_logcat_start(app: tauri::AppHandle, serial: String) -> Result<u64, String> {
    logcat::start(app, serial, 500)
}

#[tauri::command]
pub async fn tools_logcat_stop(session: Option<u64>) -> Result<(), String> {
    logcat::stop(session);
    Ok(())
}

#[tauri::command]
pub async fn tools_logcat_clear(serial: String) -> Result<(), String> {
    logcat::clear(&serial).await
}

/// Saves text to the Downloads folder and returns the file path.
#[tauri::command]
pub async fn tools_save_text(name: String, text: String) -> Result<String, String> {
    if text.len() > 64 * 1024 * 1024 {
        return Err("That is too much text to save.".into());
    }
    tauri::async_runtime::spawn_blocking(move || tools::save_to_downloads(&name, &text))
        .await
        .map_err(|_| "Could not save the file.".to_string())?
}

/// One-shot `adb shell <command>`.
#[tauri::command]
pub async fn tools_shell(serial: String, command: String) -> Result<ShellResult, String> {
    tools::run_shell(&serial, &command).await
}

#[tauri::command]
pub async fn tools_processes(serial: String) -> Result<Vec<ProcessInfo>, String> {
    inspector::processes(&serial).await
}

#[tauri::command]
pub async fn tools_packages(serial: String, include_system: bool) -> Result<Vec<String>, String> {
    inspector::packages(&serial, include_system).await
}

#[tauri::command]
pub async fn tools_package_details(serial: String, package: String) -> Result<PackageDetails, String> {
    inspector::package_details(&serial, &package).await
}

/// Runs one automation step (waits are timed by the window).
#[tauri::command]
pub async fn tools_run_step(serial: String, step: AutomationStep) -> Result<String, String> {
    automation::run_step(&serial, &step).await
}

#[tauri::command]
pub async fn tools_phone_action(serial: String, action: PhoneAction) -> Result<(), String> {
    control::run_action(&serial, action).await
}

#[tauri::command]
pub async fn tools_control_state(serial: String) -> Result<ControlState, String> {
    control::get_state(&serial).await
}

#[tauri::command]
pub async fn tools_set_toggle(serial: String, id: String, on: bool) -> Result<(), String> {
    control::set_toggle(&serial, &id, on).await
}
