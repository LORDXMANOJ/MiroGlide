//! Tauri commands, one file per feature. Each file holds thin `#[tauri::command]` wrappers
//! that call into the feature folder (`src-tauri/src/<feature>/`).
//!
//! To add a feature's commands:
//!   1. create `commands/<feature>.rs`,
//!   2. add `pub mod <feature>;` to the list below,
//!   3. add each command to the registration list in `lib.rs`.

// ===== COMMAND MODULES: add one line per feature (keep alphabetical) =====
pub mod adb;
pub mod apps;
pub mod captures;
pub mod desk;
pub mod desktop;
pub mod files;
pub mod games;
pub mod glide;
pub mod mirror;
pub mod notifications;
pub mod phone;
pub mod settings;
pub mod sound;
pub mod startup;
pub mod tools;
pub mod wireless;
pub mod xpad;
// ===== END COMMAND MODULES =====
