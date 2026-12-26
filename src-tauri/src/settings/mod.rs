//! Small key/value settings store (e.g. "welcome seen", "glide pop-up seen").
//!
//! Saved as JSON in the app's config folder (`%APPDATA%\com.miroglide.app\settings.json`).
//! Writes are atomic: a temporary sibling file is written and then renamed over the old one.

use serde_json::{Map, Value};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

/// Managed with `app.manage(SettingsStore::load(path))`.
pub struct SettingsStore {
    path: PathBuf,
    values: Mutex<Map<String, Value>>,
}

/// Keys are short identifiers like `firstRun.welcomeSeen`; values are bounded in size.
const MAX_KEY_LEN: usize = 128;
const MAX_VALUE_BYTES: usize = 64 * 1024;

impl SettingsStore {
    pub fn load(path: PathBuf) -> Self {
        let values = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();
        Self {
            path,
            values: Mutex::new(values),
        }
    }

    pub fn all(&self) -> Map<String, Value> {
        self.values.lock().map(|v| v.clone()).unwrap_or_default()
    }

    /// `null` when it was never set.
    pub fn get(&self, key: &str) -> Value {
        self.values.lock().ok().and_then(|v| v.get(key).cloned()).unwrap_or_default()
    }

    pub fn set(&self, key: &str, value: Value) -> Result<(), String> {
        if key.is_empty()
            || key.len() > MAX_KEY_LEN
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        {
            return Err("Invalid setting name".into());
        }
        if value.to_string().len() > MAX_VALUE_BYTES {
            return Err("Setting value is too large".into());
        }
        let snapshot = {
            let mut values = self.values.lock().map_err(|_| "Settings are busy")?;
            if value.is_null() {
                values.remove(key);
            } else {
                values.insert(key.to_string(), value);
            }
            values.clone()
        };
        self.save(&snapshot)
    }

    fn save(&self, values: &Map<String, Value>) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("Could not save settings: {e}"))?;
        }
        let text = serde_json::to_string_pretty(values).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, text).map_err(|e| format!("Could not save settings: {e}"))?;
        fs::rename(&tmp, &self.path).map_err(|e| format!("Could not save settings: {e}"))
    }
}
