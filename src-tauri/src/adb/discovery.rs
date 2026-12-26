//! Finds `adb.exe`. Search order:
//! 1. `bin/adb.exe` next to the running app (installed layout),
//! 2. a `bin/adb.exe` in any parent folder of the app (project `bin/` during development),
//! 3. `adb.exe` on `PATH`.

use serde::Serialize;
use std::env;
use std::path::PathBuf;
use std::sync::Mutex;

#[cfg(windows)]
pub const ADB_FILE: &str = "adb.exe";
#[cfg(not(windows))]
pub const ADB_FILE: &str = "adb";

pub const MISSING_MESSAGE: &str =
    "The phone tools (adb) are missing. Copy them into the app's bin folder.";

static CACHE: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdbInfo {
    pub found: bool,
    pub path: Option<String>,
}

/// Cached adb path. Re-searches when nothing was found before or the file has gone.
pub fn adb_path() -> Option<PathBuf> {
    let mut cache = CACHE.lock().ok()?;
    if let Some(p) = cache.as_ref() {
        if p.is_file() {
            return Some(p.clone());
        }
    }
    let found = find_adb();
    *cache = found.clone();
    found
}

pub fn find_adb() -> Option<PathBuf> {
    candidates().into_iter().find(|p| p.is_file())
}

fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            out.push(dir.join("bin").join(ADB_FILE));
            // Walk up: src-tauri/target/debug -> project root/bin
            for ancestor in dir.ancestors().skip(1) {
                out.push(ancestor.join("bin").join(ADB_FILE));
            }
        }
    }
    if let Ok(cwd) = env::current_dir() {
        for ancestor in cwd.ancestors().take(3) {
            out.push(ancestor.join("bin").join(ADB_FILE));
        }
    }
    if let Some(path) = env::var_os("PATH") {
        for dir in env::split_paths(&path) {
            out.push(dir.join(ADB_FILE));
        }
    }
    out
}

pub fn info() -> AdbInfo {
    let path = adb_path();
    AdbInfo {
        found: path.is_some(),
        path: path.map(|p| p.to_string_lossy().replace(r"\?\", "")),
    }
}
