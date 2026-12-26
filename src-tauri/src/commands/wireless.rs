//! Commands: automatic Wi-Fi and the manual ways to connect (Connect section).

use crate::wireless::auto::{self, AutoWifiStatus};
use crate::wireless::manual::{self, FoundPhone, PairResult};
use crate::wireless::{valid_serial, SavedPhone};

/// The automatic Wi-Fi switch, remembered phone addresses and any problem to show.
#[tauri::command]
pub fn auto_wifi_status() -> AutoWifiStatus {
    auto::status()
}

/// Turns automatic Wi-Fi on or off. Turning it on prepares a plugged-in phone right away.
#[tauri::command]
pub fn auto_wifi_set_enabled(enabled: bool) -> AutoWifiStatus {
    auto::set_enabled(enabled)
}

/// "Turn off Wi-Fi access" for one phone (by hardware serial).
#[tauri::command]
pub async fn auto_wifi_turn_off(hardware_serial: String) -> Result<String, String> {
    if !valid_serial(&hardware_serial) {
        return Err("Unknown phone.".into());
    }
    auto::turn_off(&hardware_serial).await
}

/// Android 11+ wireless debugging: pair with the 6-digit code, then connect.
#[tauri::command]
pub async fn wireless_pair(address: String, code: String) -> Result<PairResult, String> {
    manual::pair(&address, &code).await
}

/// Connects to `host:port` over Wi-Fi and saves the phone.
#[tauri::command]
pub async fn wireless_connect(address: String) -> Result<String, String> {
    manual::connect(&address).await
}

#[tauri::command]
pub async fn wireless_disconnect(address: String) -> Result<String, String> {
    manual::disconnect(&address).await
}

/// Looks for phones on the network (a few seconds).
#[tauri::command]
pub async fn wireless_scan() -> Result<Vec<FoundPhone>, String> {
    manual::scan().await
}

/// Phones connected by hand before, newest first.
#[tauri::command]
pub fn wireless_saved() -> Vec<SavedPhone> {
    manual::saved()
}

#[tauri::command]
pub fn wireless_forget(address: String) -> Vec<SavedPhone> {
    manual::forget(&address)
}
