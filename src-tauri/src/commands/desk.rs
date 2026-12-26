//! Commands: the full-screen desktop.

use crate::desk::home_screen::{self, HomeScreen};
use crate::desk::preview::{self, Place, Size};
use crate::desk::wallpaper::{self, Picture};
use crate::desk::widgets::{self, Widget};
use crate::desk;
use serde::Serialize;
use std::path::PathBuf;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager};

fn config_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path().app_config_dir().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn desk_open(app: AppHandle) -> Result<(), String> {
    desk::open(&app).await
}

#[tauri::command]
pub async fn desk_close(app: AppHandle) {
    desk::close(&app);
}

/// The bar shows a panel or menu above its strip.
#[tauri::command]
pub fn desk_show_panels(whole: bool) {
    desk::show_panels(whole);
}

/// Gets the preview of an app window ready and says how big its content is.
#[tauri::command]
pub fn desk_preview(id: String) -> Result<Size, String> {
    preview::prepare(&id)
}

/// Shows the preview: `picture` inside `card`, both in real pixels.
#[tauri::command]
pub fn desk_preview_show(id: String, card: Place, picture: Place) {
    preview::show(&id, card, picture);
}

#[tauri::command]
pub fn desk_preview_hide() {
    preview::hide(false);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopiedHomeScreen {
    /// `None` when this phone's home screen can't be read; `problem` says why.
    home: Option<HomeScreen>,
    problem: Option<String>,
    /// Its picture was saved.
    wallpaper: bool,
}

/// Where everything is on the phone's home screen. Its picture is saved as `Picture::Phone`.
#[tauri::command]
pub async fn desk_copy_home_screen(app: AppHandle, serial: String) -> Result<CopiedHomeScreen, String> {
    let dir = config_dir(&app)?;
    let (home, picture) = tokio::join!(home_screen::read(&serial), home_screen::wallpaper(&serial));
    let wallpaper = picture.and_then(|bytes| wallpaper::save(&dir, Picture::Phone, &bytes));
    let (home, problem) = match home {
        Ok(h) => (Some(h), None),
        Err(e) => (None, Some(e)),
    };
    Ok(CopiedHomeScreen { home, problem, wallpaper: wallpaper.is_ok() })
}

/// The widgets now on the desktop. Pictures come as `desk://widget` events.
#[tauri::command]
pub async fn desk_widgets(widgets: Vec<Widget>) {
    let _ = tauri::async_runtime::spawn_blocking(|| widgets::show(Some(widgets))).await;
}

/// Asks for all widgets the phone has; they come as one `desk://widget-kinds` event.
#[tauri::command]
pub async fn desk_widget_kinds() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(widgets::ask_kinds).await.map_err(|e| e.to_string())?
}

/// x and y as a part (0 to 1) of the widget.
#[tauri::command]
pub async fn desk_widget_tap(key: String, x: f64, y: f64) -> Result<(), String> {
    widgets::tap(key, x, y).await
}

/// A wallpaper picture; empty when there is none.
#[tauri::command]
pub async fn desk_wallpaper(app: AppHandle, which: Picture) -> Result<Response, String> {
    Ok(Response::new(wallpaper::load(&config_dir(&app)?, which)))
}

/// Takes the picture's bytes as the request body.
#[tauri::command]
pub fn desk_set_wallpaper(app: AppHandle, request: Request<'_>) -> Result<(), String> {
    let InvokeBody::Raw(bytes) = request.body() else { return Err("No picture was sent.".into()) };
    wallpaper::save(&config_dir(&app)?, Picture::Own, bytes)
}
