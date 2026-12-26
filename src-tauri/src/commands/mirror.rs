use crate::commands::glide::check_serial;
use crate::mirror::{self, MirrorOptions, MirrorStatus};

#[tauri::command]
pub async fn mirror_start(serial: String, options: Option<MirrorOptions>, title: Option<String>) -> Result<MirrorStatus, String> {
    check_serial(&serial)?;
    let title: String = title
        .unwrap_or_else(|| "Your phone".into())
        .chars()
        .filter(|c| !c.is_control())
        .take(80)
        .collect();
    mirror::start(&serial, options.unwrap_or_default(), &title).await?;
    Ok(mirror::status().await)
}

#[tauri::command]
pub async fn mirror_stop() -> Result<(), String> {
    mirror::stop().await;
    Ok(())
}

#[tauri::command]
pub async fn mirror_status() -> Result<MirrorStatus, String> {
    Ok(mirror::status().await)
}
