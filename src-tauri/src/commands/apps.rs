//! Commands: the phone's apps (list, uninstall, force stop, app info, export, install).

use crate::apps::{self, InstallResult, LauncherApp};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// Every app with an icon on the phone, sorted by name.
#[tauri::command]
pub async fn apps_list(serial: String) -> Result<Vec<LauncherApp>, String> {
    let list = apps::list_apps(&serial).await;
    // Something may have been installed or updated since the phone connected.
    apps::icons::request();
    list
}

/// Package name -> icon as a data URL. New ones arrive as `app-icon` events.
#[tauri::command]
pub async fn apps_icons() -> std::collections::HashMap<String, String> {
    tauri::async_runtime::spawn_blocking(apps::icons::all).await.unwrap_or_default()
}

#[tauri::command]
pub async fn apps_uninstall(serial: String, package_name: String) -> Result<(), String> {
    apps::uninstall(&serial, &package_name).await
}

#[tauri::command]
pub async fn apps_force_stop(serial: String, package_name: String) -> Result<(), String> {
    apps::force_stop(&serial, &package_name).await
}

/// Opens the app's "App info" page on the phone's own screen.
#[tauri::command]
pub async fn apps_open_info(serial: String, package_name: String) -> Result<(), String> {
    apps::open_app_info(&serial, &package_name).await
}

/// Saves the app's APK (or an .apks bundle for split apps) to Downloads; returns the path.
#[tauri::command]
pub async fn apps_export_apk(serial: String, package_name: String, label: String) -> Result<String, String> {
    apps::export_apk(&serial, &package_name, &label).await
}

#[tauri::command]
pub fn apps_show_in_folder(path: String) -> Result<(), String> {
    apps::show_in_folder(&path)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallStage {
    id: String,
    stage: String,
}

/// Installs a dropped .apk/.apks/.xapk. Emits `apps://install-stage` {id, stage} as it goes.
#[tauri::command]
pub async fn apps_install(app: AppHandle, serial: String, path: String, id: String) -> InstallResult {
    apps::install_file(&serial, &path, |stage| {
        let _ = app.emit("apps://install-stage", InstallStage { id: id.clone(), stage: stage.to_string() });
    })
    .await
}
