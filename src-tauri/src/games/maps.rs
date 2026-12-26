//! Where the controls of a phone game are on its screen, and which key or controller button uses
//! each. One map per game, saved in the settings; the phone controller and the PC use the same one.

use super::keys;
use crate::apps::is_package_name;
use crate::settings::SettingsStore;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::Mutex;

pub const VERSION: u32 = 1;
const MAX_CONTROLS: usize = 48;
/// Size of one map as text.
const MAX_BYTES: usize = 12 * 1024;

const MAPS: &str = "games.maps";
const IS_GAME: &str = "games.isGame";
const RISK_ACCEPTED: &str = "games.riskAccepted";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameMap {
    pub version: u32,
    pub look: Look,
    pub controls: Vec<Control>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    pub speed: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub id: String,
    pub kind: Kind,
    /// Centre, as part of the game's width and height.
    pub x: f64,
    pub y: f64,
    /// Radius, as part of the game's height.
    pub r: f64,
    #[serde(default)]
    pub pad: Option<PadName>,
    #[serde(default)]
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Button,
    Stick,
    Look,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PadName {
    A,
    B,
    X,
    Y,
    Lb,
    Rb,
    Lt,
    Rt,
    L3,
    R3,
    Start,
    Back,
    Up,
    Down,
    Left,
    Right,
    LeftStick,
    RightStick,
    Dpad,
}

impl PadName {
    fn fits(self, kind: Kind) -> bool {
        match self {
            PadName::LeftStick | PadName::RightStick => kind != Kind::Button,
            PadName::Dpad => kind == Kind::Stick,
            _ => kind == Kind::Button,
        }
    }
}

impl GameMap {
    /// The map as it is stored, or why it can't be used.
    pub fn checked(mut self) -> Result<Self, String> {
        let broken = || "These controls can't be read. Set them up again.".to_string();
        if self.version != VERSION {
            return Err("These controls were made with another version of MiroGlide. Update it on your PC and phone.".into());
        }
        if self.controls.len() > MAX_CONTROLS {
            return Err(format!("A game can have up to {MAX_CONTROLS} controls."));
        }
        if !(0.05..=10.0).contains(&self.look.speed) {
            return Err("The look speed is too low or too high.".into());
        }
        let mut ids = HashSet::new();
        for c in &mut self.controls {
            let id_ok = !c.id.is_empty() && c.id.len() <= 40 && c.id.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c));
            if !id_ok || !ids.insert(c.id.clone()) {
                return Err(broken());
            }
            // "contains" is false for a number that isn't one.
            if !(0.0..=1.0).contains(&c.x) || !(0.0..=1.0).contains(&c.y) || !(0.005..=1.0).contains(&c.r) {
                return Err("One of the controls is outside the game's picture.".into());
            }
            let round = |v: f64| (v * 10_000.0).round() / 10_000.0;
            (c.x, c.y, c.r) = (round(c.x), round(c.y), round(c.r));
            if c.pad.is_some_and(|p| !p.fits(c.kind)) {
                return Err(broken());
            }
            // "" = not chosen yet.
            match c.kind {
                Kind::Button => c.keys.retain(|k| !k.is_empty()),
                Kind::Stick if c.keys.is_empty() => c.keys = vec![String::new(); 4],
                _ => {}
            }
            let count_ok = match c.kind {
                Kind::Button => c.keys.len() <= 1,
                Kind::Stick => c.keys.len() == 4,
                Kind::Look => c.keys.is_empty(),
            };
            if !count_ok {
                return Err(broken());
            }
            if c.keys.iter().any(|k| k == "F8") {
                return Err("F8 turns keyboard and mouse on and off. Choose another key.".into());
            }
            if c.keys.iter().any(|k| !k.is_empty() && keys::code(k).is_none()) {
                return Err("One of the keys can't be used in a game. Choose another key.".into());
            }
        }
        if serde_json::to_string(&self).map_or(true, |t| t.len() > MAX_BYTES) {
            return Err(broken());
        }
        Ok(self)
    }

    /// Something in it reacts to the keyboard or the mouse.
    pub fn has_keys(&self) -> bool {
        self.controls.iter().any(|c| c.kind == Kind::Look || c.keys.iter().any(|k| !k.is_empty()))
    }
}

// ---------- settings ----------

/// Each of these settings holds all games, so two changes at once would lose one of them.
static CHANGING: Mutex<()> = Mutex::new(());

fn read<T: DeserializeOwned + Default>(store: &SettingsStore, key: &str) -> T {
    serde_json::from_value(store.get(key)).unwrap_or_default()
}

fn change<T: DeserializeOwned + Default + Serialize>(
    store: &SettingsStore,
    key: &str,
    package: &str,
    how: impl FnOnce(&mut T),
) -> Result<(), String> {
    if !is_package_name(package) {
        return Err("That doesn't look like an app on your phone.".into());
    }
    let _one_at_a_time = CHANGING.lock().unwrap_or_else(|p| p.into_inner());
    let mut all: T = read(store, key);
    how(&mut all);
    store.set(key, serde_json::to_value(all).map_err(|e| e.to_string())?).map_err(|e| {
        if e.contains("too large") {
            "There is no room for the controls of another game. Remove those of a game you no longer play.".into()
        } else {
            e
        }
    })
}

/// Maps are kept as they are in the file: one that can't be read must not take the others with it.
type Maps = BTreeMap<String, serde_json::Value>;

fn parse(value: serde_json::Value) -> Option<GameMap> {
    serde_json::from_value::<GameMap>(value).ok()?.checked().ok()
}

pub fn all(store: &SettingsStore) -> BTreeMap<String, GameMap> {
    read::<Maps>(store, MAPS).into_iter().filter_map(|(p, m)| Some((p, parse(m)?))).collect()
}

pub fn get(store: &SettingsStore, package: &str) -> Option<GameMap> {
    parse(read::<Maps>(store, MAPS).remove(package)?)
}

pub fn set(store: &SettingsStore, package: &str, map: Option<GameMap>) -> Result<(), String> {
    let map = map.map(GameMap::checked).transpose()?.map(serde_json::to_value).transpose().map_err(|e| e.to_string())?;
    change(store, MAPS, package, |maps: &mut Maps| match map {
        Some(m) => drop(maps.insert(package.into(), m)),
        None => drop(maps.remove(package)),
    })
}

/// What the user said about apps; the others are up to Android.
pub fn choices(store: &SettingsStore) -> BTreeMap<String, bool> {
    read(store, IS_GAME)
}

pub fn choose(store: &SettingsStore, package: &str, is_game: Option<bool>) -> Result<(), String> {
    change(store, IS_GAME, package, |c: &mut BTreeMap<String, bool>| match is_game {
        Some(yes) => drop(c.insert(package.into(), yes)),
        None => drop(c.remove(package)),
    })
}

/// Games whose ban warning the user has read and accepted.
pub fn risk_accepted(store: &SettingsStore) -> Vec<String> {
    read(store, RISK_ACCEPTED)
}

pub fn accept_risk(store: &SettingsStore, package: &str) -> Result<(), String> {
    change(store, RISK_ACCEPTED, package, |all: &mut Vec<String>| {
        if !all.iter().any(|p| p == package) {
            all.push(package.into());
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn example() -> serde_json::Value {
        json!({"version":1,"look":{"speed":1.0},"controls":[
            {"id":"c1","kind":"stick","x":0.14,"y":0.7,"r":0.17,"pad":"leftStick","keys":["KeyW","KeyA","KeyS","KeyD"]},
            {"id":"c2","kind":"look","x":0.6,"y":0.42,"r":0.27,"pad":"rightStick","keys":[]},
            {"id":"c3","kind":"button","x":0.9,"y":0.62,"r":0.085,"pad":"rt","keys":["Mouse0"]},
            {"id":"c4","kind":"button","x":0.5,"y":0.5,"r":0.07,"pad":null,"keys":[]}]})
    }

    fn with(path: &str, value: serde_json::Value) -> Result<GameMap, String> {
        let mut m = example();
        *m.pointer_mut(path).unwrap() = value;
        serde_json::from_value::<GameMap>(m).map_err(|e| e.to_string())?.checked()
    }

    /// Settings in a file of their own, which is removed afterwards.
    fn with_store(name: &str, test: impl FnOnce(&SettingsStore)) {
        let path = std::env::temp_dir().join(format!("miroglide-games-{name}-{}.json", std::process::id()));
        test(&SettingsStore::load(path.clone()));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn reads_and_writes_exactly_the_contract() {
        let map: GameMap = serde_json::from_value(example()).unwrap();
        assert_eq!(serde_json::to_value(map.checked().unwrap()).unwrap(), example());
        for name in ["a", "lb", "l3", "r3", "start", "back", "up", "leftStick", "rightStick", "dpad"] {
            let pad: PadName = serde_json::from_value(json!(name)).unwrap();
            assert_eq!(serde_json::to_value(pad).unwrap(), json!(name));
        }
    }

    #[test]
    fn refuses_what_does_not_fit() {
        assert!(with("/version", json!(2)).is_err());
        assert!(with("/look/speed", json!(0)).is_err());
        assert!(with("/controls/0/x", json!(1.01)).is_err());
        assert!(with("/controls/0/r", json!(0)).is_err());
        assert!(with("/controls/0/id", json!("c2")).is_err(), "same id twice");
        assert!(with("/controls/0/id", json!("a b")).is_err());
        assert!(with("/controls/0/keys", json!(["KeyW"])).is_err());
        assert!(with("/controls/0/pad", json!("a")).is_err(), "a stick on a button");
        assert!(with("/controls/1/keys", json!(["KeyW"])).is_err());
        assert!(with("/controls/1/pad", json!("dpad")).is_err());
        assert!(with("/controls/2/keys", json!(["KeyW", "KeyE"])).is_err());
        assert!(with("/controls/2/keys", json!(["F8"])).unwrap_err().contains("F8"));
        assert!(with("/controls/2/keys", json!(["MetaLeft"])).is_err());
        assert!(with("/controls/2/pad", json!("guide")).is_err());
        let mut many: GameMap = serde_json::from_value(example()).unwrap();
        many.controls = (0..=MAX_CONTROLS).map(|i| Control { id: format!("c{i}"), ..many.controls[3].clone() }).collect();
        assert!(many.clone().checked().is_err());
        many.controls.pop();
        assert!(many.clone().checked().is_ok());
        many.look.speed = f64::NAN;
        assert!(many.checked().is_err());
    }

    #[test]
    fn keys_that_are_not_chosen_yet_are_fine() {
        assert!(with("/controls/0/keys", json!(["KeyW", "", "", ""])).is_ok());
        assert_eq!(with("/controls/0/keys", json!([])).unwrap().controls[0].keys.len(), 4);
        assert!(with("/controls/2/keys", json!([""])).unwrap().controls[2].keys.is_empty());
        assert_eq!(with("/controls/0/x", json!(0.123456)).unwrap().controls[0].x, 0.1235);
    }

    #[test]
    fn maps_choices_and_warnings_are_kept_per_game() {
        with_store("kept", keeps);
    }

    fn keeps(s: &SettingsStore) {
        let map: GameMap = serde_json::from_value(example()).unwrap();
        set(s, "com.a.game", Some(map.clone())).unwrap();
        set(s, "com.b.game", Some(map.clone())).unwrap();
        set(s, "com.a.game", None).unwrap();
        assert_eq!(get(s, "com.a.game"), None);
        assert_eq!(get(s, "com.b.game"), Some(map.clone()));
        assert!(set(s, "not a package", Some(map)).is_err());

        choose(s, "com.a.game", Some(true)).unwrap();
        choose(s, "com.c.app", Some(false)).unwrap();
        choose(s, "com.a.game", None).unwrap();
        assert_eq!(choices(s), BTreeMap::from([("com.c.app".to_string(), false)]));

        accept_risk(s, "com.a.game").unwrap();
        accept_risk(s, "com.a.game").unwrap();
        assert_eq!(risk_accepted(s), ["com.a.game"]);
    }

    #[test]
    fn one_broken_map_does_not_hide_or_delete_the_others() {
        with_store("broken", survives);
    }

    fn survives(s: &SettingsStore) {
        s.set(MAPS, json!({"com.new.game": {"version": 7}, "com.b.game": example()})).unwrap();
        assert_eq!(all(s).len(), 1);
        set(s, "com.b.game", None).unwrap();
        assert_eq!(s.get(MAPS), json!({"com.new.game": {"version": 7}}));
    }
}
