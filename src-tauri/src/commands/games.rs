//! Commands: phone games with the phone as controller, or with keyboard and mouse.

use crate::games::{self, maps::GameMap, GameApp, GamesStatus};
use tauri::ipc::Response;

/// Every app on the phone, with what is known about it as a game.
#[tauri::command]
pub async fn games_list(serial: String) -> Result<Vec<GameApp>, String> {
    games::list(&serial).await
}

/// The user's own choice; `null` = whatever Android says.
#[tauri::command]
pub fn games_set(package_name: String, is_game: Option<bool>) -> Result<(), String> {
    games::set_game(&package_name, is_game)
}

/// Saves the controls of a game; `null` removes them.
#[tauri::command]
pub fn games_map_set(package_name: String, map: Option<GameMap>) -> Result<(), String> {
    games::set_map(&package_name, map)
}

/// JPEG of what the open game shows right now.
#[tauri::command]
pub async fn games_picture(serial: String, package_name: String) -> Result<Response, String> {
    crate::apps::check(&serial, &package_name)?;
    games::picture(&package_name).await.map(Response::new)
}

/// Keyboard and mouse for this game on or off.
#[tauri::command]
pub fn games_keyboard(package_name: String, on: bool) -> Result<(), String> {
    games::set_keyboard(&package_name, on)
}

#[tauri::command]
pub fn games_status() -> GamesStatus {
    games::status()
}

/// The user has read that some games ban players who use this.
#[tauri::command]
pub fn games_accept_risk(package_name: String) -> Result<(), String> {
    games::accept_risk(&package_name)
}
