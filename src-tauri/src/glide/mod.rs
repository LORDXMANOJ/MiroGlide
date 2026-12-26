//! Glide: owns the single running `glide-core` engine (edge control + clipboard sync).
//! The engine lives in `glide-core/`; this module only starts, stops and reports on it.
//! Companion-app setup (install + "display over other apps") is in [`setup`].

pub mod setup;

use glide_core::edge::Edge;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlideStartRequest {
    pub serial: String,
    /// Any combination of PC edges that lead to the phone (at least one).
    pub edges: Vec<Edge>,
    /// Pointer speed multiplier.
    pub speed: f32,
    /// How long the mouse must push against the edge, in ms.
    pub dwell_ms: u64,
    /// Copy on one, paste on the other.
    #[serde(default = "default_true")]
    pub sync_clipboard: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GlideStatus {
    pub running: bool,
    pub serial: Option<String>,
    /// The PC mouse and keyboard are on the phone right now.
    pub captured: bool,
    pub phone_alive: bool,
    /// "overlay" (our cursor, drawn by the companion app) or "android-pointer" (fallback).
    pub cursor_mode: Option<String>,
    pub sync_clipboard: bool,
    /// New messages from the engine since the last call.
    pub events: Vec<String>,
}

/// The scrcpy-server file next to adb (`bin/scrcpy-server`).
fn server_jar() -> Option<PathBuf> {
    let adb = crate::adb::adb_path()?;
    let jar = adb.parent()?.join("scrcpy-server");
    jar.is_file().then_some(jar)
}

/// `%APPDATA%\MiroGlide\glide\calibration.json`: { "<hardware id>": px_per_count }.
mod calibration {
    use std::collections::HashMap;
    use std::path::PathBuf;

    fn file() -> Option<PathBuf> {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("MiroGlide").join("glide").join("calibration.json"))
    }

    fn read_all() -> HashMap<String, f32> {
        file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn load(device_id: &str) -> Option<f32> {
        read_all().get(device_id).copied().filter(|v| (0.3..=15.0).contains(v))
    }

    pub fn save(device_id: &str, px_per_count: f32) {
        let Some(f) = file() else { return };
        let mut all = read_all();
        all.insert(device_id.to_string(), px_per_count);
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(json) = serde_json::to_string_pretty(&all) {
            let _ = std::fs::write(f, json);
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use glide_core::capture::ReleaseReason;
    use glide_core::edge::GlideSettings;
    use glide_core::engine::{CursorMode, GlideEngine};
    use std::sync::Mutex;

    struct Running {
        engine: GlideEngine,
        serial: String,
        sync_clipboard: bool,
    }

    static ENGINE: Mutex<Option<Running>> = Mutex::new(None);

    pub fn start(req: GlideStartRequest) -> Result<(), String> {
        let mut slot = ENGINE.lock().map_err(|_| "Glide stopped working. Restart the app.")?;
        if slot.is_some() {
            return Err("Glide is already on.".into());
        }
        if !(0.1..=5.0).contains(&req.speed) {
            return Err("Pointer speed must be between 0.1 and 5.".into());
        }
        let adb = crate::adb::adb_path().ok_or(crate::adb::discovery::MISSING_MESSAGE)?;
        let jar = server_jar()
            .ok_or("A phone tool (scrcpy-server) is missing from the app's bin folder.")?;
        let device_id = glide_core::calibrate::device_id(&adb, &req.serial);
        let remembered = device_id.as_deref().and_then(calibration::load);
        let edges = if req.edges.is_empty() { vec![Edge::Right] } else { req.edges.clone() };
        let settings = GlideSettings {
            edge: edges[0],
            all_edges: false,
            edges: GlideSettings::mask(&edges),
            dwell_ms: req.dwell_ms.min(2000),
            speed: req.speed,
            px_per_count: remembered,
            sync_clipboard: req.sync_clipboard,
            ..GlideSettings::default()
        };
        let engine = GlideEngine::start(&adb, &req.serial, &jar, false, settings)
            .map_err(|e| format!("Glide couldn't start on your phone ({e})."))?;
        if engine.calibrated_now {
            if let Some(id) = &device_id {
                calibration::save(id, engine.px_per_count);
            }
        }
        *slot = Some(Running { engine, serial: req.serial, sync_clipboard: req.sync_clipboard });
        Ok(())
    }

    pub fn stop() {
        if let Ok(mut slot) = ENGINE.lock() {
            if let Some(mut r) = slot.take() {
                r.engine.stop();
            }
        }
    }

    /// Same as Ctrl+Alt+Esc: give the mouse and keyboard back to the PC.
    pub fn release() -> bool {
        ENGINE
            .lock()
            .ok()
            .and_then(|s| s.as_ref().map(|r| r.engine.release(ReleaseReason::UserRequested)))
            .unwrap_or(false)
    }

    /// The phone Glide runs on and whether the mouse is there right now. Unlike [`status`],
    /// this leaves the engine's messages alone.
    pub fn activity() -> Option<(String, bool)> {
        let slot = ENGINE.lock().ok()?;
        slot.as_ref().map(|r| (r.serial.clone(), r.engine.control.is_captured()))
    }

    pub fn status() -> GlideStatus {
        let Ok(slot) = ENGINE.lock() else { return GlideStatus::default() };
        match slot.as_ref() {
            None => GlideStatus::default(),
            Some(r) => GlideStatus {
                running: true,
                serial: Some(r.serial.clone()),
                captured: r.engine.control.is_captured(),
                phone_alive: r.engine.session().is_alive(),
                cursor_mode: Some(
                    match r.engine.cursor_mode {
                        CursorMode::Overlay => "overlay",
                        CursorMode::AndroidPointer => "android-pointer",
                    }
                    .into(),
                ),
                sync_clipboard: r.sync_clipboard,
                events: r.engine.drain_events(),
            },
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn start(_r: GlideStartRequest) -> Result<(), String> {
        Err("Glide works on Windows only.".into())
    }
    pub fn stop() {}
    pub fn release() -> bool {
        false
    }
    pub fn activity() -> Option<(String, bool)> {
        None
    }
    pub fn status() -> GlideStatus {
        GlideStatus::default()
    }
}

pub use imp::{activity, release, start, status, stop};
