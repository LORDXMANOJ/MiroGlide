//! Commands: live phone status (battery, storage).

use crate::phone::{self, PhoneStatus};

fn valid_serial(serial: &str) -> bool {
    !serial.is_empty()
        && serial.len() <= 128
        && serial
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_'))
}

/// Battery and storage for one phone. `serial` is a `Device.serial` from `list_devices`.
#[tauri::command]
pub async fn phone_status(serial: String) -> Result<PhoneStatus, String> {
    if !valid_serial(&serial) {
        return Err("Unknown phone".into());
    }
    Ok(phone::read_status(&serial).await)
}
