//! Commands: phone screenshots and screen recordings saved on the PC.

use crate::captures::{self, CaptureItem, Dirs, RecordingStatus};
use crate::files;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager};

fn dirs(app: &AppHandle) -> Result<Dirs, String> {
    let p = app.path();
    let pictures = p
        .picture_dir()
        .map_err(|_| "Couldn't find your Pictures folder".to_string())?;
    let videos = p
        .video_dir()
        .map_err(|_| "Couldn't find your Videos folder".to_string())?;
    Ok(Dirs {
        screenshots: pictures.join("MiroGlide").join("Screenshots"),
        recordings: videos.join("MiroGlide").join("Recordings"),
    })
}

fn check_stamp(stamp: &str) -> Result<(), String> {
    if captures::valid_stamp(stamp) {
        Ok(())
    } else {
        Err("Bad file name".into())
    }
}

/// Takes a screenshot of the phone and saves it in Pictures\MiroGlide\Screenshots.
#[tauri::command]
pub async fn captures_screenshot(app: AppHandle, serial: String, stamp: String) -> Result<CaptureItem, String> {
    files::check_serial(&serial)?;
    check_stamp(&stamp)?;
    captures::screenshot(&serial, &dirs(&app)?, &stamp).await
}

#[tauri::command]
pub async fn captures_list(app: AppHandle) -> Result<Vec<CaptureItem>, String> {
    let d = dirs(&app)?;
    tauri::async_runtime::spawn_blocking(move || captures::list(&d))
        .await
        .map_err(|e| e.to_string())
}

/// A saved screenshot's bytes, for previews.
#[tauri::command]
pub async fn captures_read(app: AppHandle, path: String) -> Result<Response, String> {
    let p = captures::inside_captures(&dirs(&app)?, &path)?;
    tauri::async_runtime::spawn_blocking(move || std::fs::read(p))
        .await
        .map_err(|e| e.to_string())?
        .map(Response::new)
        .map_err(|_| "Couldn't read that file".into())
}

/// Opens a capture with its normal Windows app (Photos, Media Player).
#[tauri::command]
pub fn captures_open(app: AppHandle, path: String) -> Result<(), String> {
    files::open_on_pc(&captures::inside_captures(&dirs(&app)?, &path)?)
}

#[tauri::command]
pub fn captures_reveal(app: AppHandle, path: String) -> Result<(), String> {
    files::reveal_on_pc(&captures::inside_captures(&dirs(&app)?, &path)?)
}

/// Opens the Screenshots or Recordings folder ("screenshot" | "recording").
#[tauri::command]
pub fn captures_open_folder(app: AppHandle, kind: String) -> Result<(), String> {
    let d = dirs(&app)?;
    let dir = if kind == "recording" { d.recordings } else { d.screenshots };
    std::fs::create_dir_all(&dir).map_err(|e| format!("Couldn't make the folder: {e}"))?;
    files::open_on_pc(&dir)
}

#[tauri::command]
pub async fn captures_record_start(app: AppHandle, serial: String, stamp: String) -> Result<RecordingStatus, String> {
    files::check_serial(&serial)?;
    check_stamp(&stamp)?;
    captures::start_recording(&serial, &dirs(&app)?, &stamp).await
}

#[tauri::command]
pub async fn captures_record_stop() -> Result<Option<CaptureItem>, String> {
    tauri::async_runtime::spawn_blocking(captures::stop_recording)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn captures_record_status() -> RecordingStatus {
    captures::status()
}
