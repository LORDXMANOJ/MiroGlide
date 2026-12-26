//! glide-core: GlideX-style edge-crossing control of an Android phone from a Windows PC.
//!
//! Push the PC mouse past a chosen screen edge and the PC mouse + keyboard drive the phone
//! through virtual HID devices created by a control-only scrcpy-server (v4.1). Push back, or
//! press Ctrl+Alt+Esc, to return. Shared by MirrorForge and the standalone Glide app.
//!
//! Callers provide the paths to `adb` and `scrcpy-server`; this crate has no app dependencies.

pub mod calibrate;
pub mod capture;
pub mod clipboard;
pub mod edge;
pub mod hid;
pub mod overlay;
pub mod protocol;
pub mod session;

#[cfg(windows)]
pub mod engine;
#[cfg(windows)]
pub mod hooks;

/// Windows `CREATE_NO_WINDOW` process flag (no console popup for adb).
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GlideError {
    AdbNotFound,
    BinaryNotFound(String),
    ProcessFailed(String),
    Io(String),
}

impl std::fmt::Display for GlideError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GlideError::AdbNotFound => write!(f, "adb was not found"),
            GlideError::BinaryNotFound(p) => write!(f, "binary not found: {p}"),
            GlideError::ProcessFailed(m) => write!(f, "process failed: {m}"),
            GlideError::Io(m) => write!(f, "I/O error: {m}"),
        }
    }
}

impl std::error::Error for GlideError {}
