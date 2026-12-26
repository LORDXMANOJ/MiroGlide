//! Commands: start MiroGlide when Windows starts.

use crate::startup;

#[tauri::command]
pub async fn startup_get() -> Result<bool, String> {
    startup::is_enabled().await
}

#[tauri::command]
pub async fn startup_set(enabled: bool) -> Result<(), String> {
    startup::set_enabled(enabled).await
}
