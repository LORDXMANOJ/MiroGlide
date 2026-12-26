//! Commands: browse the phone's storage, copy files both ways, the photo library.

use crate::files::{self, photos, transfers, FolderSize, RemoteEntry};
use tauri::ipc::Response;
use tauri::{AppHandle, Manager};

fn downloads_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path()
        .download_dir()
        .map_err(|_| "Couldn't find your Downloads folder".to_string())
}

#[tauri::command]
pub async fn files_list(serial: String, path: String) -> Result<Vec<RemoteEntry>, String> {
    files::check_serial(&serial)?;
    files::list(&serial, &path).await
}

#[tauri::command]
pub async fn files_make_folder(serial: String, parent: String, name: String) -> Result<String, String> {
    files::check_serial(&serial)?;
    files::make_folder(&serial, &parent, &name).await
}

#[tauri::command]
pub async fn files_rename(serial: String, path: String, new_name: String) -> Result<String, String> {
    files::check_serial(&serial)?;
    files::rename(&serial, &path, &new_name).await
}

#[tauri::command]
pub async fn files_delete(serial: String, path: String) -> Result<(), String> {
    files::check_serial(&serial)?;
    files::delete(&serial, &path).await
}

#[tauri::command]
pub async fn files_folder_sizes(serial: String, path: String) -> Result<Vec<FolderSize>, String> {
    files::check_serial(&serial)?;
    files::folder_sizes(&serial, &path).await
}

/// Copies a phone file or folder into the PC's Downloads folder.
#[tauri::command]
pub async fn files_download(
    app: AppHandle,
    serial: String,
    path: String,
    is_dir: bool,
    size: u64,
) -> Result<transfers::Transfer, String> {
    files::check_serial(&serial)?;
    let dest = downloads_dir(&app)?;
    transfers::start_download(&serial, &path, is_dir, size, &dest).await
}

/// Copies PC files or folders (e.g. dropped onto the window) into a phone folder.
#[tauri::command]
pub async fn files_upload(
    serial: String,
    local_paths: Vec<String>,
    remote_dir: String,
) -> Result<Vec<transfers::Transfer>, String> {
    files::check_serial(&serial)?;
    if local_paths.is_empty() || local_paths.len() > 200 {
        return Err("Drop up to 200 items at a time".into());
    }
    let mut started = Vec::new();
    let mut last_err = None;
    for p in &local_paths {
        match transfers::start_upload(&serial, p, &remote_dir).await {
            Ok(t) => started.push(t),
            Err(e) => last_err = Some(e),
        }
    }
    match (started.is_empty(), last_err) {
        (true, Some(e)) => Err(e),
        _ => Ok(started),
    }
}

#[tauri::command]
pub fn files_transfers() -> Vec<transfers::Transfer> {
    transfers::list()
}

#[tauri::command]
pub fn files_cancel_transfer(id: u64) {
    transfers::cancel(id);
}

#[tauri::command]
pub fn files_clear_transfers() {
    transfers::clear_finished();
}

/// Opens File Explorer at a finished download.
#[tauri::command]
pub fn files_reveal_download(id: u64) -> Result<(), String> {
    let path = transfers::downloaded_path(id).ok_or_else(|| "That copy isn't finished".to_string())?;
    if !path.exists() {
        return Err("The copied file isn't there any more".into());
    }
    files::reveal_on_pc(&path)
}

#[tauri::command]
pub fn files_open_downloads(app: AppHandle) -> Result<(), String> {
    files::open_on_pc(&downloads_dir(&app)?)
}

/// The phone's photos and videos (camera, screenshots, pictures), newest first.
#[tauri::command]
pub async fn photos_list(serial: String) -> Result<Vec<photos::PhoneMedia>, String> {
    files::check_serial(&serial)?;
    photos::list(&serial).await
}

/// A small preview picture as raw JPEG bytes (arrives as an ArrayBuffer).
#[tauri::command]
pub async fn photos_thumbnail(
    app: AppHandle,
    serial: String,
    id: u64,
    modified: i64,
    video: bool,
) -> Result<Response, String> {
    files::check_serial(&serial)?;
    let cache = app
        .path()
        .app_cache_dir()
        .map_err(|_| "No cache folder".to_string())?
        .join("thumbnails");
    photos::thumbnail(&serial, id, modified, video, &cache)
        .await
        .map(Response::new)
}

/// The full-size photo as raw bytes.
#[tauri::command]
pub async fn photos_full(serial: String, id: u64) -> Result<Response, String> {
    files::check_serial(&serial)?;
    photos::full_image(&serial, id).await.map(Response::new)
}
