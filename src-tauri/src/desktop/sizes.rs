//! Remembers each app's last window size (per package) in `desktop-windows.json`, and the
//! window shape the user chose for it in `desktop-shapes.json`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

fn file(config_dir: &Path) -> PathBuf {
    config_dir.join("desktop-windows.json")
}

/// What shape an app's window has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    /// The phone's own screen, scaled as a picture.
    Phone,
    /// Any size; the app rearranges itself.
    Free,
}

fn shapes_file(config_dir: &Path) -> PathBuf {
    config_dir.join("desktop-shapes.json")
}

pub fn shapes(config_dir: &Path) -> HashMap<String, Shape> {
    std::fs::read_to_string(shapes_file(config_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn set_shape(config_dir: &Path, package: &str, shape: Shape) -> Result<(), String> {
    let _g = LOCK.lock().map_err(|_| "Settings are busy")?;
    let mut all = shapes(config_dir);
    all.insert(package.to_string(), shape);
    let _ = std::fs::create_dir_all(config_dir);
    let json = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    std::fs::write(shapes_file(config_dir), json).map_err(|e| format!("Couldn't save the window shape: {e}"))
}

fn load(config_dir: &Path) -> HashMap<String, (u32, u32)> {
    std::fs::read_to_string(file(config_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn get(config_dir: &Path, package: &str) -> Option<(u32, u32)> {
    let _g = LOCK.lock().ok()?;
    load(config_dir).get(package).copied()
}

pub fn set(config_dir: &Path, package: &str, size: (u32, u32)) {
    let Ok(_g) = LOCK.lock() else { return };
    let mut all = load(config_dir);
    all.insert(package.to_string(), size);
    let _ = std::fs::create_dir_all(config_dir);
    if let Ok(json) = serde_json::to_string_pretty(&all) {
        let _ = std::fs::write(file(config_dir), json);
    }
}

pub fn all(config_dir: &Path) -> Vec<(String, (u32, u32))> {
    let Ok(_g) = LOCK.lock() else { return Vec::new() };
    load(config_dir).into_iter().collect()
}

pub fn forget_all(config_dir: &Path) {
    let Ok(_g) = LOCK.lock() else { return };
    let _ = std::fs::remove_file(file(config_dir));
}
