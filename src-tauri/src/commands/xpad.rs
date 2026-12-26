//! Commands: PC games with the phone as an Xbox controller.
//! The event `xpad://changed` (no payload) means: ask `xpad_status` again.

use crate::settings::SettingsStore;
use crate::xpad::{self, XpadStatus};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager};

/// Saves it and tells every window, as `settings_set` does.
fn save(app: &AppHandle, key: &str, value: Value) -> Result<(), String> {
    app.state::<SettingsStore>().set(key, value.clone())?;
    let _ = app.emit("settings://changed", json!({ "key": key, "value": value, "from": "" }));
    Ok(())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn xpad_status() -> Result<XpadStatus, String> {
    blocking(|| Ok(xpad::status())).await
}

#[tauri::command]
pub async fn xpad_set_enabled(app: AppHandle, enabled: bool) -> Result<XpadStatus, String> {
    blocking(move || {
        save(&app, xpad::ENABLED, json!(enabled))?;
        xpad::enabled_changed();
        Ok(xpad::status())
    })
    .await
}

/// `path`: full path of the game's .exe file.
#[tauri::command]
pub async fn xpad_games_add(app: AppHandle, path: String) -> Result<XpadStatus, String> {
    blocking(move || {
        let games = xpad::with_game(&app.state::<SettingsStore>().get(xpad::GAMES), &path)?;
        save(&app, xpad::GAMES, games)?;
        xpad::games_changed(None);
        Ok(xpad::status())
    })
    .await
}

#[tauri::command]
pub async fn xpad_games_remove(app: AppHandle, path: String) -> Result<XpadStatus, String> {
    blocking(move || {
        let games = xpad::without_game(&app.state::<SettingsStore>().get(xpad::GAMES), &path);
        save(&app, xpad::GAMES, games)?;
        xpad::games_changed(Some(&path));
        Ok(xpad::status())
    })
    .await
}

/// Opens the driver's official page in the browser. MiroGlide never downloads or installs it.
#[tauri::command]
pub async fn xpad_open_download_page() -> Result<(), String> {
    blocking(xpad::open_download_page).await
}
