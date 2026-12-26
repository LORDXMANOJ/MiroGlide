//! Commands: the small app settings store. Every window hears of a change (`settings://changed`).

use crate::settings::SettingsStore;
use serde_json::{Map, Value};
use tauri::{Emitter, State, WebviewWindow};

/// Every saved setting as one JSON object.
#[tauri::command]
pub fn settings_get_all(store: State<'_, SettingsStore>) -> Map<String, Value> {
    store.all()
}

/// Saves one setting. Passing `null` removes it.
#[tauri::command]
pub fn settings_set(
    window: WebviewWindow,
    store: State<'_, SettingsStore>,
    key: String,
    value: Value,
) -> Result<(), String> {
    store.set(&key, value.clone())?;
    let _ = window.emit("settings://changed", serde_json::json!({ "key": key, "value": value, "from": window.label() }));
    Ok(())
}
