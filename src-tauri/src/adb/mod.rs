//! adb: finding the binary and listing phones.

pub mod devices;
pub mod discovery;

pub use devices::{list_devices, ConnectionKind, Device, DeviceState, Link};
pub use discovery::{adb_path, find_adb, AdbInfo};

use crate::system;
use std::time::Duration;

/// Runs adb with `args` and returns stdout. Errors when adb is missing.
pub async fn adb(args: &[&str]) -> Result<String, String> {
    adb_with_timeout(args, system::DEFAULT_TIMEOUT).await
}

pub async fn adb_with_timeout(args: &[&str], timeout: Duration) -> Result<String, String> {
    let path = adb_path().ok_or_else(|| discovery::MISSING_MESSAGE.to_string())?;
    system::run(&path, args, timeout).await
}

/// Runs `adb -s <serial> shell <args…>`.
pub async fn shell(serial: &str, args: &[&str]) -> Result<String, String> {
    let mut full = vec!["-s", serial, "shell"];
    full.extend_from_slice(args);
    adb(&full).await
}
