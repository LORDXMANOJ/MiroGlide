//! Sound on the phone: what each app is playing, and how loud each kind of sound is.
//!
//! The companion app reports both through [`crate::phone_link`]. Play, pause, next and seek go
//! back the same way. Volumes are set through adb, because newer Android versions ignore volume
//! changes from apps in the background. The own volume of each app is in [`app_volumes`]. Song titles stay in memory: never logged or saved.

pub mod app_volumes;

use crate::phone_link;
use app_volumes::AppVolume;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Sent to the window whenever [`state`] would return something new.
const CHANGED_EVENT: &str = "sound-changed";

/// The companion app's name for a kind of sound, and Android's stream number.
/// "system" is left out: on phones it is the ringtone's volume under another name.
const STREAMS: [(&str, &str); 5] = [("media", "3"), ("ring", "2"), ("notification", "5"), ("alarm", "4"), ("call", "0")];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playing {
    pub id: i64,
    #[serde(alias = "package")]
    pub package_name: String,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// 1 = normal, 0 = standing still.
    pub speed: f64,
    /// Milliseconds; 0 = not known (e.g. radio).
    pub duration: i64,
    pub position: i64,
    /// Unix ms on this PC when `position` was right.
    #[serde(default)]
    pub position_at: u64,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_seek: bool,
    /// Cover as a data URL.
    #[serde(default)]
    pub art: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Volume {
    /// media, ring, notification, alarm or call.
    pub id: String,
    pub level: u32,
    pub min: u32,
    pub max: u32,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundState {
    /// The phone is connected and has told its volumes.
    pub available: bool,
    pub playing: Vec<Playing>,
    pub volumes: Vec<Volume>,
    /// Own volume of each app; `None` while the phone can't do that.
    pub apps: Option<Vec<AppVolume>>,
    /// normal, vibrate or silent.
    pub ringer: String,
}

static STATE: Mutex<Option<SoundState>> = Mutex::new(None);
static ART: Mutex<Option<HashMap<i64, String>>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut SoundState) -> R) -> R {
    let mut guard = STATE.lock().unwrap_or_else(|p| p.into_inner());
    f(guard.get_or_insert_with(Default::default))
}

fn covers<R>(f: impl FnOnce(&mut HashMap<i64, String>) -> R) -> R {
    let mut guard = ART.lock().unwrap_or_else(|p| p.into_inner());
    f(guard.get_or_insert_with(Default::default))
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn state() -> SoundState {
    let mut s = with(|s| s.clone());
    s.apps = app_volumes::list();
    covers(|art| {
        for p in &mut s.playing {
            p.art = art.get(&p.id).cloned();
        }
    });
    s
}

pub fn changed() {
    phone_link::emit(CHANGED_EVENT, ());
}

// ---------- from the phone ----------

fn parse_playing(m: &Value, now: u64) -> Vec<Playing> {
    let list = m["sessions"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut all: Vec<Playing> = list
        .iter()
        .filter_map(|v| serde_json::from_value::<Playing>(v.clone()).ok())
        .map(|p| Playing { position_at: now, ..p })
        .collect();
    // What is heard right now comes first; the phone already sorts by "last used".
    all.sort_by_key(|p| !p.playing);
    all
}

pub fn on_media(m: &Value) {
    let playing = parse_playing(m, now_ms());
    covers(|art| art.retain(|id, _| playing.iter().any(|p| p.id == *id)));
    with(|s| s.playing = playing);
    changed();
}

/// The phone sends a cover right after the list that has its song.
pub fn on_art(m: &Value) {
    let (Some(id), jpeg) = (m["id"].as_i64(), m["jpeg"].as_str().unwrap_or_default()) else { return };
    let is_base64 = jpeg.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
    covers(|art| {
        if jpeg.is_empty() || !is_base64 {
            art.remove(&id);
        } else {
            art.insert(id, format!("data:image/jpeg;base64,{jpeg}"));
        }
    });
    changed();
}

fn parse_volumes(m: &Value) -> Vec<Volume> {
    let all: Vec<Volume> = serde_json::from_value(m["streams"].clone()).unwrap_or_default();
    all.into_iter().filter(|v| STREAMS.iter().any(|(name, _)| *name == v.id)).collect()
}

pub fn on_volume(m: &Value) {
    let volumes = parse_volumes(m);
    with(|s| {
        s.available = !volumes.is_empty();
        s.volumes = volumes;
        s.ringer = m["ringer"].as_str().unwrap_or("normal").to_string();
    });
    changed();
}

/// The phone is gone.
pub fn clear() {
    with(|s| *s = SoundState::default());
    covers(|art| art.clear());
    changed();
}

// ---------- from the user ----------

/// Blocking (waits for the phone's answer).
pub fn media(id: i64, action: &str, position: i64) -> Result<(), String> {
    if !matches!(action, "play" | "pause" | "next" | "previous" | "seek") {
        return Err("Unknown music action.".into());
    }
    phone_link::ask(json!({ "type": "media", "session": id, "action": action, "position": position.max(0) })).map_err(|e| {
        match e {
            phone_link::Problem::Offline => "Your phone isn't connected right now.",
            phone_link::Problem::NoAnswer => "Your phone didn't answer. Try again.",
            phone_link::Problem::Refused(code) if code == "gone" => "That app isn't playing any more.",
            phone_link::Problem::Refused(_) => "The app on your phone didn't accept that.",
        }
        .into()
    })
}

/// Best first. Android 17 answers "ok" to the second one and ignores it; older versions don't
/// know the first one.
fn volume_commands<'a>(stream: &'a str, level: &'a str) -> [Vec<&'a str>; 3] {
    [
        vec!["cmd", "audio", "set-volume", stream, level],
        vec!["cmd", "media_session", "volume", "--stream", stream, "--set", level],
        vec!["media", "volume", "--stream", stream, "--set", level],
    ]
}

pub async fn set_volume(id: &str, level: u32) -> Result<(), String> {
    let stream = STREAMS.iter().find(|(name, _)| *name == id).ok_or("Unknown kind of sound.")?.1;
    let serial = phone_link::serial().ok_or("Your phone isn't connected right now.")?;
    let level = with(|s| s.volumes.iter().find(|v| v.id == id).map_or(level, |v| level.clamp(v.min, v.max.max(v.min)))).to_string();
    for command in volume_commands(stream, &level) {
        if crate::adb::shell(&serial, &command).await.is_ok() {
            return Ok(());
        }
    }
    Err("Your phone didn't change the volume.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_phone_sends() {
        let m = json!({ "sessions": [
            { "id": 1, "package": "a.b", "app": "A", "title": "One", "artist": "", "playing": false, "speed": 0.0,
              "duration": 0, "position": 5, "canNext": true, "canPrevious": false, "canSeek": false },
            { "id": 2, "package": "c.d", "app": "C", "title": "Two", "artist": "X", "playing": true, "speed": 1,
              "duration": 9000, "position": 10, "canNext": true, "canPrevious": true, "canSeek": true },
            { "id": "broken" }
        ]});
        let all = parse_playing(&m, 77);
        assert_eq!(all.iter().map(|p| p.id).collect::<Vec<_>>(), [2, 1]); // the one you hear first
        assert_eq!((all[0].package_name.as_str(), all[0].position_at), ("c.d", 77));
        assert!(parse_playing(&json!({}), 1).is_empty());
    }

    #[test]
    fn the_command_that_really_works_comes_first() {
        assert_eq!(volume_commands("3", "7")[0].join(" "), "cmd audio set-volume 3 7");
    }

    #[test]
    fn shows_only_volumes_that_are_their_own() {
        let stream = |id: &str| json!({ "id": id, "level": 1, "min": 0, "max": 16 });
        let all = parse_volumes(&json!({ "streams": [stream("ring"), stream("system")] }));
        assert_eq!(all.iter().map(|v| v.id.as_str()).collect::<Vec<_>>(), ["ring"]);
    }

    #[test]
    fn every_volume_has_its_own_stream() {
        let mut numbers: Vec<_> = STREAMS.iter().map(|s| s.1).collect();
        numbers.sort();
        numbers.dedup();
        assert_eq!(numbers.len(), STREAMS.len());
    }
}
