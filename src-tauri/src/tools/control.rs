//! Phone controls: screen, lock, volume, restart options and quick toggles.
//! The volume sliders are in [`crate::sound`].
//! Ported from the old app's `device_control/control.rs`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum PhoneAction {
    Wake,
    ScreenOff,
    Lock,
    VolumeUp,
    VolumeDown,
    Mute,
    PowerMenu,
    Restart,
    RestartRecovery,
    RestartBootloader,
}

pub async fn run_action(serial: &str, action: PhoneAction) -> Result<(), String> {
    super::check_serial(serial)?;
    let key = |k: &'static str| vec!["-s", serial, "shell", "input", "keyevent", k];
    let args: Vec<&str> = match action {
        PhoneAction::Wake => key("224"),
        PhoneAction::ScreenOff => key("223"),
        PhoneAction::Lock => key("26"),
        PhoneAction::VolumeUp => key("24"),
        PhoneAction::VolumeDown => key("25"),
        PhoneAction::Mute => key("164"),
        PhoneAction::PowerMenu => vec!["-s", serial, "shell", "input", "keyevent", "--longpress", "26"],
        PhoneAction::Restart => vec!["-s", serial, "reboot"],
        PhoneAction::RestartRecovery => vec!["-s", serial, "reboot", "recovery"],
        PhoneAction::RestartBootloader => vec!["-s", serial, "reboot", "bootloader"],
    };
    crate::adb::adb(&args).await.map(|_| ())
}

/// Quick toggles: (id, settings namespace, key, value when on).
const TOGGLES: &[(&str, &str, &str, &str)] = &[
    ("autoRotate", "system", "accelerometer_rotation", "1"),
    ("autoBrightness", "system", "screen_brightness_mode", "1"),
    ("stayAwake", "global", "stay_on_while_plugged_in", "7"),
    ("showTouches", "system", "show_touches", "1"),
    ("pointerLocation", "system", "pointer_location", "1"),
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToggleState {
    pub id: String,
    pub on: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlState {
    pub screen_on: Option<bool>,
    pub toggles: Vec<ToggleState>,
}

/// Reads all toggles and the screen state in one adb call.
pub async fn get_state(serial: &str) -> Result<ControlState, String> {
    super::check_serial(serial)?;
    let mut script: Vec<String> = TOGGLES
        .iter()
        .map(|(_, ns, key, _)| format!("settings get {ns} {key}"))
        .collect();
    script.push("dumpsys power | grep -m1 mWakefulness=".into());
    let joined = script.join("; ");
    let out = crate::adb::shell(serial, &[joined.as_str()]).await?;
    let lines: Vec<&str> = out.lines().map(str::trim).collect();
    let toggles = TOGGLES
        .iter()
        .enumerate()
        .map(|(i, (id, _, _, on))| ToggleState {
            id: id.to_string(),
            on: lines.get(i).map(|v| v == on || (*on == "7" && *v != "0" && *v != "null")).unwrap_or(false),
        })
        .collect();
    let screen_on = lines
        .iter()
        .find_map(|l| l.strip_prefix("mWakefulness="))
        .map(|v| v.eq_ignore_ascii_case("Awake"));
    Ok(ControlState { screen_on, toggles })
}

pub async fn set_toggle(serial: &str, id: &str, on: bool) -> Result<(), String> {
    super::check_serial(serial)?;
    let (_, ns, key, on_value) = TOGGLES
        .iter()
        .find(|t| t.0 == id)
        .ok_or("Unknown setting")?;
    let value = if on { on_value } else { "0" };
    crate::adb::shell(serial, &["settings", "put", ns, key, value])
        .await
        .map(|_| ())
}
