//! Commands: Desktop mode (phone apps as their own PC windows).

use crate::desktop::{self, sizes::Shape, DesktopWindow};
use tauri::{AppHandle, Manager};

fn config_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path().app_config_dir().map_err(|e| e.to_string())
}

/// Opens the app in its own window (or brings its open window forward).
#[tauri::command]
pub async fn desktop_open(app: AppHandle, serial: String, package_name: String, label: String) -> Result<DesktopWindow, String> {
    desktop::open(config_dir(&app)?, serial, package_name, label).await
}

#[tauri::command]
pub fn desktop_list() -> Vec<DesktopWindow> {
    desktop::list()
}

#[tauri::command]
pub fn desktop_close(id: String) -> Result<(), String> {
    desktop::close(&id)
}

#[tauri::command]
pub fn desktop_close_all() {
    desktop::close_all()
}

#[tauri::command]
pub fn desktop_minimize(id: String) -> Result<(), String> {
    desktop::minimize(&id)
}

/// `to`: "left", "right" or "big".
#[tauri::command]
pub fn desktop_snap(id: String, to: String) -> Result<(), String> {
    desktop::snap(&id, &to)
}

#[tauri::command]
pub fn desktop_focus(id: String) -> Result<(), String> {
    desktop::focus(&id)
}

/// Returns how many windows were arranged.
#[tauri::command]
pub fn desktop_tile() -> usize {
    desktop::tile()
}

#[tauri::command]
pub fn desktop_cascade() -> usize {
    desktop::cascade()
}

/// Forgets every remembered window size.
#[tauri::command]
pub fn desktop_forget_sizes(app: AppHandle) -> Result<(), String> {
    desktop::sizes::forget_all(&config_dir(&app)?);
    Ok(())
}

/// True when a physical keyboard (Glide's) types on the phone's own screen right now.
#[tauri::command]
pub async fn desktop_keyboard_on_main(serial: String) -> Result<bool, String> {
    desktop::keyboard_on_main_screen(&serial).await
}

/// Remembers whether this app opens wide (landscape) or tall (portrait).
#[tauri::command]
pub fn desktop_set_landscape(app: AppHandle, package_name: String, landscape: bool) -> Result<(), String> {
    desktop::set_landscape(&config_dir(&app)?, &package_name, landscape);
    Ok(())
}

/// Packages the user set to open wide.
#[tauri::command]
pub fn desktop_landscape_apps(app: AppHandle) -> Result<Vec<String>, String> {
    Ok(desktop::landscape_packages(&config_dir(&app)?))
}

/// The window shape this app opens with: the user's choice, or what suits it best.
#[tauri::command]
pub fn desktop_shape(app: AppHandle, package_name: String) -> Result<Shape, String> {
    Ok(desktop::shape_of(&config_dir(&app)?, &package_name))
}

#[tauri::command]
pub fn desktop_set_shape(app: AppHandle, package_name: String, shape: Shape) -> Result<(), String> {
    desktop::sizes::set_shape(&config_dir(&app)?, &package_name, shape)
}
