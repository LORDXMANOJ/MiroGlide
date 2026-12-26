//! Own volume for each app on the phone.
//!
//! Android has no such setting. `AppVolumes` in the companion app does it, started here over adb
//! because only adb has the rights. It ends by itself when the connection does, and every app is
//! back at full volume then; the chosen volumes are kept in the settings and sent again.

use crate::apps::icons;
use crate::phone_link;
use glide_core::overlay::COMPANION_PACKAGE;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

/// Package name -> percent. Apps at 100 are not in it.
pub const SETTING: &str = "sound.appVolumes";
const HELPER: &str = "com.mirrorforge.companion.sound.AppVolumes";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppVolume {
    pub package_name: String,
    pub app: String,
    pub playing: bool,
    /// Percent.
    pub volume: u32,
}

struct Helper {
    serial: String,
    child: Child,
    input: ChildStdin,
    /// Apps that can be heard now or a moment ago -> playing. `None` until it has answered.
    apps: Option<BTreeMap<String, bool>>,
}

static HELPER_NOW: Mutex<Option<Helper>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Option<Helper>) -> R) -> R {
    f(&mut HELPER_NOW.lock().unwrap_or_else(|p| p.into_inner()))
}

fn chosen() -> Map<String, Value> {
    phone_link::setting(SETTING).as_object().cloned().unwrap_or_default()
}

/// Ears hear loudness, not signal: half the slider should sound about half as loud.
fn gain(percent: u32) -> f64 {
    (f64::from(percent.min(100)) / 100.0).powi(2)
}

fn command(package: &str, percent: u32) -> String {
    format!("{}\n", json!({ "package": package, "volume": gain(percent) }))
}

/// `None` while the phone can't do it (yet).
pub fn list() -> Option<Vec<AppVolume>> {
    let apps = with(|h| h.as_ref()?.apps.clone())?;
    Some(merge(&apps, &chosen(), icons::name_of))
}

/// Apps with sound first; then apps that are quiet now but have their own volume.
fn merge(apps: &BTreeMap<String, bool>, chosen: &Map<String, Value>, name: impl Fn(&str) -> String) -> Vec<AppVolume> {
    let percent = |p: &str| chosen.get(p).and_then(Value::as_u64).map_or(100, |v| v.min(100) as u32);
    let quiet = chosen.keys().filter(|p| !apps.contains_key(*p)).map(|p| (p, false));
    let mut all: Vec<AppVolume> = apps
        .iter()
        .map(|(p, playing)| (p, *playing))
        .chain(quiet)
        .map(|(p, playing)| AppVolume { package_name: p.clone(), app: name(p), playing, volume: percent(p) })
        .collect();
    all.sort_by_key(|a| (!a.playing, a.app.to_lowercase()));
    all
}

/// Starts the helper on that phone. Nothing happens if it runs there already.
pub fn start(serial: &str) {
    if with(|h| h.as_mut().is_some_and(|h| h.serial == serial && matches!(h.child.try_wait(), Ok(None)))) {
        return;
    }
    stop();
    let script = format!("CLASSPATH=$(pm path {COMPANION_PACKAGE} | head -n 1 | cut -d: -f2) exec app_process / {HELPER}");
    let Some(adb) = crate::adb::adb_path() else { return };
    let mut cmd = Command::new(adb);
    cmd.args(["-s", serial, "shell", &script]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(crate::desktop::CREATE_NO_WINDOW);
    }
    let Ok(mut child) = cmd.spawn() else { return };
    let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else { return };
    let pid = child.id();
    for (package, percent) in chosen() {
        let _ = input.write_all(command(&package, percent.as_u64().unwrap_or(100) as u32).as_bytes());
    }
    with(|h| *h = Some(Helper { serial: serial.to_string(), child, input, apps: None }));
    let serial = serial.to_string();
    std::thread::spawn(move || {
        let mut unsupported = false;
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            let Ok(m) = serde_json::from_str::<Value>(&line) else { continue };
            if let Some(why) = m["error"].as_str() {
                eprintln!("[sound] this phone doesn't allow a volume for each app: {why}");
                unsupported = true;
            }
            if let Some(apps) = parse(&m) {
                with(|h| h.iter_mut().filter(|h| h.child.id() == pid).for_each(|h| h.apps = Some(apps.clone())));
                super::changed();
            }
        }
        // Ended. If nobody replaced it, the phone is still there and it can work: start again.
        let mine = with(|h| {
            let mine = h.as_ref().is_some_and(|h| h.child.id() == pid);
            if mine {
                *h = None;
            }
            mine
        });
        if mine {
            super::changed();
            std::thread::sleep(Duration::from_secs(5));
            if !unsupported && phone_link::serial().as_deref() == Some(serial.as_str()) {
                start(&serial);
            }
        }
    });
}

fn parse(m: &Value) -> Option<BTreeMap<String, bool>> {
    let apps = m["apps"].as_array()?;
    Some(apps.iter().filter_map(|a| Some((a["package"].as_str()?.to_string(), a["playing"] == true))).collect())
}

/// The phone is gone. Closing its input ends the helper on the phone too.
pub fn stop() {
    if let Some(mut h) = with(Option::take) {
        drop(h.input);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(1));
            let _ = h.child.kill();
            let _ = h.child.wait();
        });
    }
}

/// Returns the volumes to save.
pub fn set(package: &str, percent: u32) -> Result<Value, String> {
    if !crate::apps::is_package_name(package) {
        return Err("Unknown app.".into());
    }
    let percent = percent.min(100);
    with(|h| h.as_mut().and_then(|h| h.input.write_all(command(package, percent).as_bytes()).ok()))
        .ok_or("Your phone isn't connected right now.")?;
    let mut all = chosen();
    if percent == 100 {
        all.remove(package);
    } else {
        all.insert(package.to_string(), percent.into());
    }
    Ok(Value::Object(all))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slider_follows_the_ear() {
        assert_eq!((gain(0), gain(50), gain(100), gain(400)), (0.0, 0.25, 1.0, 1.0));
    }

    #[test]
    fn lists_what_plays_first_and_keeps_quiet_apps_with_their_own_volume() {
        let apps = parse(&json!({ "apps": [{ "package": "b", "playing": false }, { "package": "c", "playing": true }] })).unwrap();
        let chosen = json!({ "a": 30, "c": 60 }).as_object().unwrap().clone();
        let all = merge(&apps, &chosen, str::to_string);
        let short: Vec<_> = all.iter().map(|a| (a.app.as_str(), a.playing, a.volume)).collect();
        assert_eq!(short, [("c", true, 60), ("a", false, 30), ("b", false, 100)]);
    }

    #[test]
    fn an_error_line_is_not_a_list() {
        assert!(parse(&json!({ "error": "SecurityException: no" })).is_none());
    }
}
