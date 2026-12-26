use crate::glide::{self, setup, GlideStartRequest, GlideStatus};
use tauri::Manager;

/// Phone serials come from `adb devices`: letters, digits and `.:-_` only.
pub(crate) fn check_serial(serial: &str) -> Result<(), String> {
    let ok = !serial.is_empty()
        && serial.len() <= 128
        && serial.chars().all(|c| c.is_ascii_alphanumeric() || ".:-_".contains(c));
    if ok {
        Ok(())
    } else {
        Err("That phone isn't connected.".into())
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("Glide stopped unexpectedly ({e})."))
}

#[tauri::command]
pub async fn glide_start(request: GlideStartRequest) -> Result<GlideStatus, String> {
    check_serial(&request.serial)?;
    blocking(move || glide::start(request)).await??;
    Ok(blocking(glide::status).await?)
}

#[tauri::command]
pub async fn glide_stop() -> Result<(), String> {
    blocking(glide::stop).await
}

#[tauri::command]
pub async fn glide_release() -> Result<bool, String> {
    blocking(glide::release).await
}

#[tauri::command]
pub async fn glide_status() -> Result<GlideStatus, String> {
    blocking(glide::status).await
}

#[tauri::command]
pub async fn glide_setup_status(serial: String) -> Result<setup::GlideSetupStatus, String> {
    check_serial(&serial)?;
    blocking(move || setup::status(&serial)).await?
}

#[tauri::command]
pub async fn glide_setup_phone(app: tauri::AppHandle, serial: String) -> Result<setup::GlideSetupResult, String> {
    check_serial(&serial)?;
    let resources = app.path().resource_dir().ok();
    blocking(move || setup::setup_phone(&serial, resources.as_deref())).await?
}
