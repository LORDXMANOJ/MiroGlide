//! Commands: adb tools and the phone list.

use crate::adb::{self, AdbInfo, Device};
use crate::settings::SettingsStore;
use tauri::State;

/// Setting (hardware serial) of the phone the user chose as "main phone" on Connect.
pub const MAIN_PHONE_KEY: &str = "connect.mainPhone";

/// Where adb was found (or that it is missing).
#[tauri::command]
pub fn adb_info() -> AdbInfo {
    adb::discovery::info()
}

/// One entry per phone (USB and Wi-Fi transports merged). Empty when no phone is attached.
/// The main phone (if chosen) comes first, so the app works with it when it is online.
#[tauri::command]
pub async fn list_devices(store: State<'_, SettingsStore>) -> Result<Vec<Device>, String> {
    let main = store
        .all()
        .get(MAIN_PHONE_KEY)
        .and_then(|v| v.as_str().map(str::to_string));
    let mut list = adb::list_devices().await?;
    adb::devices::put_main_first(&mut list, main.as_deref());
    Ok(list)
}
