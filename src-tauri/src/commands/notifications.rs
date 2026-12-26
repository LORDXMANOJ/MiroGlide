//! Commands: phone notifications.

use crate::notifications::{self, NotificationsState};

#[tauri::command]
pub fn notifications_state() -> NotificationsState {
    notifications::state()
}

#[tauri::command]
pub fn notifications_mark_read() {
    notifications::mark_read()
}

/// Removes these notifications here and on the phone.
#[tauri::command]
pub async fn notifications_dismiss(ids: Vec<String>) -> Result<(), String> {
    blocking(move || notifications::dismiss(&ids)).await
}

/// Answers through the notification's own reply action.
#[tauri::command]
pub async fn notifications_reply(id: String, text: String) -> Result<(), String> {
    blocking(move || notifications::reply(&id, &text)).await
}

/// `action`: answer, decline or hangUp.
#[tauri::command]
pub async fn notifications_call(id: String, action: String) -> Result<(), String> {
    blocking(move || notifications::calls::act(&id, &action)).await
}

/// Tries again to install the phone app or to get notification access.
#[tauri::command]
pub fn notifications_retry() {
    notifications::retry()
}

/// Opens the notification's app in its own window.
#[tauri::command]
pub async fn notifications_open(id: String) -> Result<(), String> {
    notifications::open(&id).await
}

async fn blocking(f: impl FnOnce() -> Result<(), String> + Send + 'static) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .unwrap_or_else(|_| Err("Something went wrong. Try again.".into()))
}
