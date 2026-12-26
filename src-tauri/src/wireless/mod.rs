//! Wireless: "Wi-Fi that just works" (`auto`) plus the manual ways to connect (`manual`).
//! Ported from the first prototype.
//!
//! Everything this feature remembers lives in one small JSON file in the app's config
//! folder (`wireless.json`): the automatic Wi-Fi switch, the address each phone can be
//! reached at, and phones connected by hand ("saved phones").

pub mod auto;
pub mod find;
pub mod manual;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::process::Command;

/// Port adb listens on after `adb tcpip`.
pub const TCP_PORT: u16 = 5555;

// ---------------------------------------------------------------------------------------------
// Stored state
// ---------------------------------------------------------------------------------------------

/// A phone prepared for Wi-Fi: its hardware serial and the address it answers on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RememberedPhone {
    pub hardware_serial: String,
    /// `ip:port` (port 5555 after USB setup). Empty until the phone and the PC first share a
    /// network.
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub name: Option<String>,
}

/// A phone the user connected by hand (pairing code or address).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedPhone {
    /// `host:port`
    pub address: String,
    #[serde(default)]
    pub name: Option<String>,
    /// Unix ms of the last successful connection.
    #[serde(default)]
    pub last_connected: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WirelessState {
    /// Automatic Wi-Fi (default on).
    #[serde(default = "default_true")]
    pub auto_enabled: bool,
    #[serde(default)]
    pub remembered: Vec<RememberedPhone>,
    #[serde(default)]
    pub saved: Vec<SavedPhone>,
}

fn default_true() -> bool {
    true
}

impl Default for WirelessState {
    fn default() -> Self {
        Self {
            auto_enabled: true,
            remembered: Vec::new(),
            saved: Vec::new(),
        }
    }
}

static PATH: OnceLock<PathBuf> = OnceLock::new();

fn store() -> &'static Mutex<WirelessState> {
    static STORE: OnceLock<Mutex<WirelessState>> = OnceLock::new();
    STORE.get_or_init(|| {
        let state = PATH
            .get()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str::<WirelessState>(&s).ok())
            .unwrap_or_default();
        Mutex::new(state)
    })
}

/// Sets where the state is saved. Call once from `lib.rs` setup, before anything else.
pub fn init(path: PathBuf) {
    let _ = PATH.set(path);
    let _ = store();
}

pub fn state() -> WirelessState {
    store().lock().map(|s| s.clone()).unwrap_or_default()
}

/// Changes the state and saves it (atomically: temp file + rename).
pub fn update<R>(f: impl FnOnce(&mut WirelessState) -> R) -> R {
    let mut guard = match store().lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    let out = f(&mut guard);
    if let Some(path) = PATH.get() {
        save(path, &guard);
    }
    out
}

fn save(path: &Path, state: &WirelessState) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(state) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

/// `ip:port -> hardware serial` for remembered phones. The device list uses this to put an
/// offline Wi-Fi connection under the right phone.
pub fn remembered_addresses() -> HashMap<String, String> {
    state()
        .remembered
        .into_iter()
        .filter(|p| !p.address.is_empty())
        .map(|p| (p.address, p.hardware_serial))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Input checks and running adb
// ---------------------------------------------------------------------------------------------

/// `host:port` with a plain host name or IPv4 address. Rejects anything adb could read as
/// an option.
pub fn valid_address(addr: &str) -> bool {
    let Some((host, port)) = addr.rsplit_once(':') else {
        return false;
    };
    !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['-', '.'])
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        && port.parse::<u16>().is_ok_and(|p| p > 0)
}

/// A hardware serial as reported by the phone (letters, digits, a few separators).
pub fn valid_serial(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && !s.starts_with('-')
        && s
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
}

/// Windows `CREATE_NO_WINDOW`.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Runs adb and returns stdout + stderr together, whatever the exit code. `adb connect`
/// and `adb pair` explain failures in their normal output, so both are needed.
pub async fn adb_text(args: &[&str], timeout: Duration) -> Result<String, String> {
    let path = crate::adb::adb_path().ok_or_else(|| crate::adb::discovery::MISSING_MESSAGE.to_string())?;
    let mut cmd = Command::new(path);
    cmd.args(args).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| "The phone took too long to answer.".to_string())?
        .map_err(|e| format!("Could not start the phone tools: {e}"))?;
    let mut text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !err.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&err);
    }
    Ok(text)
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_checks() {
        assert!(valid_address("10.20.30.118:5555"));
        assert!(valid_address("adb-0A1B-abc._adb-tls-connect._tcp:1"));
        assert!(!valid_address("10.0.0.1"));
        assert!(!valid_address("-s:5555"));
        assert!(!valid_address("10.0.0.1:0"));
        assert!(!valid_address("10.0.0.1:99999"));
        assert!(!valid_address("a b:5555"));
    }

    #[test]
    fn serial_checks() {
        assert!(valid_serial("0A1B2C3D4E5F6789"));
        assert!(!valid_serial("-rf"));
        assert!(!valid_serial(""));
        assert!(!valid_serial("a;b"));
    }

    #[test]
    fn old_files_load_with_defaults() {
        let s: WirelessState = serde_json::from_str("{}").unwrap();
        assert!(s.auto_enabled);
        assert!(s.remembered.is_empty());
    }
}
