//! Commands: music on the phone and its volumes.

use crate::settings::SettingsStore;
use crate::sound::{self, app_volumes, SoundState};
use tauri::State;

#[tauri::command]
pub fn sound_state() -> SoundState {
    sound::state()
}

/// `action`: play, pause, next, previous or seek (then `position` in ms).
#[tauri::command]
pub async fn sound_media(id: i64, action: String, position: Option<i64>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || sound::media(id, &action, position.unwrap_or_default()))
        .await
        .map_err(|e| e.to_string())?
}

/// `stream`: media, ring, notification, alarm or call.
#[tauri::command]
pub async fn sound_set_volume(stream: String, level: u32) -> Result<(), String> {
    sound::set_volume(&stream, level).await
}

/// Own volume of one app, in percent of the phone's music volume. Remembered.
#[tauri::command]
pub fn sound_set_app_volume(settings: State<'_, SettingsStore>, package_name: String, percent: u32) -> Result<(), String> {
    settings.set(app_volumes::SETTING, app_volumes::set(&package_name, percent)?)?;
    sound::changed();
    Ok(())
}
