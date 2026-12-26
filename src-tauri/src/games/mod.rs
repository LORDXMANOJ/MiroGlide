//! Phone games in a PC window, played with the phone as a controller or with keyboard and mouse.
//!
//! * `maps`: where a game's controls are and what uses them; saved in the settings.
//! * `touch`: controller, keys and mouse become fingers (pure).
//! * `player`: sends the fingers to the display of the game's window.
//! * `held`: lets go when the phone falls silent (pure).
//! * `keyboard`: takes keys and mouse while the game's window is in front.
//! * `picture`: a picture of the game for setting up its controls.
//! * `android`: which apps are games, and the size of a display.
//!
//! From outside: [`init`] at the start, [`window_opened`] / [`window_closed`] from `desktop`,
//! [`on_message`], [`on_sign_of_life`] and [`phone_ready`] from `phone_link`, [`shutdown`] when MiroGlide quits.
//!
//! One thread (`work`) compares what should be going on with what is, after every change. It
//! alone talks to the phone about it, so nobody else has to wait.

mod android;
mod held;
mod keyboard;
mod keys;
pub mod maps;
mod picture;
mod player;
mod touch;

use crate::apps::{self, is_package_name};
use crate::desktop::win32::Hwnd;
use crate::phone_link;
use crate::settings::SettingsStore;
use base64::{engine::general_purpose::STANDARD, Engine};
use held::Held;
use keyboard::{Hooks, Switches};
use maps::{GameMap, Kind};
use player::Input;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Ask `games_status` and `games_list` again.
const CHANGED_EVENT: &str = "games://changed";
/// When the phone couldn't say which apps are games.
const ASK_AGAIN: Duration = Duration::from_secs(30);

/// An open app window.
#[derive(Debug, Clone, PartialEq)]
struct Game {
    /// Its id in `desktop`.
    window: String,
    hwnd: Hwnd,
    serial: String,
    package: String,
    title: String,
}

#[derive(Default)]
struct State {
    /// All app windows, the one opened last at the end; also those that aren't games.
    open: Vec<Game>,
    /// Keyboard and mouse are on for these.
    keyboard: HashSet<String>,
    /// The phone controller is open for this one, and holds this.
    pad: Option<(String, Held)>,
    /// What the phone was offered last.
    offered: Option<(String, Option<GameMap>)>,
    /// Per phone: when it was asked, and which of its apps are games.
    android: HashMap<String, (Instant, Option<HashSet<String>>)>,
    /// Where input goes while a game is played: the window, its input, its switches.
    playing: Option<(String, Sender<Input>, Arc<Switches>)>,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static WORK: OnceLock<Mutex<Sender<()>>> = OnceLock::new();
static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut s: MutexGuard<_> = STATE.lock().unwrap_or_else(|p| p.into_inner());
    f(s.get_or_insert_with(State::default))
}

fn store<T>(f: impl FnOnce(&SettingsStore) -> T) -> Result<T, String> {
    let app = APP.get().ok_or("MiroGlide is still starting. Try again.")?;
    Ok(f(&app.state::<SettingsStore>()))
}

fn changed() {
    phone_link::emit(CHANGED_EVENT, ());
}

/// Something is different: `work` looks at everything again.
fn look_again() {
    if let Some(tx) = WORK.get().and_then(|w| w.lock().ok()) {
        let _ = tx.send(());
    }
}

// ---------- from the rest of MiroGlide ----------

/// Call once from `lib.rs` setup, after the settings are loaded.
pub fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let (tx, rx) = channel();
    if WORK.set(Mutex::new(tx)).is_err() {
        return;
    }
    let work = move || {
        let mut running = None;
        while rx.recv().is_ok() {
            while rx.try_recv().is_ok() {}
            work(&mut running);
            changed();
        }
    };
    if let Err(e) = std::thread::Builder::new().name("games".into()).spawn(work) {
        eprintln!("games: didn't start: {e}");
    }
}

/// An app window is on screen (or has a new `hwnd`): offers the controller if it is a game.
pub fn window_opened(window: &str, hwnd: Hwnd) {
    let Some(w) = crate::desktop::list().into_iter().find(|w| w.id == window) else { return };
    let game = Game { window: w.id, hwnd, serial: w.serial, package: w.package_name, title: w.label };
    state(|s| {
        s.open.retain(|g| g.window != game.window);
        s.open.push(game);
    });
    look_again();
}

/// An app window was closed: takes the controller away and lets go of everything.
pub fn window_closed(window: &str) {
    state(|s| {
        s.open.retain(|g| g.window != window);
        if s.playing.as_ref().is_some_and(|(w, ..)| w == window) {
            s.stop_playing();
        }
    });
    look_again();
}

/// The phone is connected (again): it doesn't know of any offer.
pub fn phone_ready() {
    // A game that ended while it was away: its controller may still be open there.
    if state(|s| s.open.is_empty()) && !crate::xpad::has_offer() {
        let _ = phone_link::send(json!({"type": "padOff"}));
    }
    state(|s| s.offered = None);
    look_again();
}

/// MiroGlide quits: lifts all fingers and gives keyboard and mouse back. Takes a moment.
pub fn shutdown() {
    let playing = state(|s| {
        s.open.clear();
        let playing = s.playing.is_some();
        s.stop_playing();
        playing
    });
    look_again();
    if playing {
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// A message from the phone. True if it was for a phone game: "padState" of a controller that is
/// open for something else (a PC game) is left to others.
pub fn on_message(m: &Value) -> bool {
    let package = m["package"].as_str().unwrap_or_default();
    match m["type"].as_str().unwrap_or_default() {
        "padState" => {
            return state(|s| {
                let Some((_, held)) = s.pad.as_mut() else { return false };
                if let Ok(pad) = touch::Pad::deserialize(m) {
                    held.state(pad, Instant::now());
                    s.pad_moved(pad);
                }
                true
            });
        }
        "padOpen" => {
            let ours = state(|s| {
                let ours = s.put_last(package);
                s.pad_gone();
                s.pad = ours.then(|| (package.to_string(), Held::new(Instant::now())));
                ours
            });
            look_again();
            return ours;
        }
        "padClosed" => {
            if !state(State::pad_gone) {
                return false;
            }
            look_again();
        }
        "mapPictureAsk" => {
            let package = package.to_string();
            std::thread::spawn(move || {
                let picture = tauri::async_runtime::block_on(picture(&package));
                if let Ok(jpeg) = picture {
                    let _ = phone_link::send(json!({"type": "mapPicture", "package": package, "jpeg": STANDARD.encode(jpeg)}));
                }
            });
        }
        "mapSave" => {
            let map = serde_json::from_value::<GameMap>(m["map"].clone()).map_err(|e| e.to_string());
            if let Ok(map) = map.and_then(GameMap::checked) {
                state(|s| {
                    // The phone has this map already: no need to offer it again.
                    if let Some((_, offered)) = s.offered.as_mut().filter(|(p, _)| p == package) {
                        *offered = Some(map.clone());
                    }
                });
                let _ = set_map(package, Some(map));
            }
        }
        _ => return false,
    }
    true
}

/// Call for every message from the phone, before [`on_message`]: a stick that is held only counts
/// while the phone is there.
pub fn on_sign_of_life() {
    state(|s| {
        if let Some(pad) = s.pad.as_mut().and_then(|(_, held)| held.sign_of_life(Instant::now())) {
            s.pad_moved(pad);
        }
    });
}

/// Called often while a game is played: is the phone with the controller still there?
fn check_pad() {
    let Some(what) = state(|s| {
        let what = s.pad.as_mut().map(|(_, held)| held.check(Instant::now()))?;
        if what == held::Do::LetGo {
            s.pad_moved(touch::Pad::default());
        }
        Some(what)
    }) else {
        return;
    };
    if phone_link::serial().is_none() {
        if state(State::pad_gone) {
            look_again();
        }
    } else if what == held::Do::Ask {
        let _ = phone_link::send(json!({"type": "ping"}));
    }
}

impl State {
    fn stop_playing(&mut self) {
        if let Some((_, tx, switches)) = self.playing.take() {
            switches.ready.store(false, Ordering::SeqCst);
            let _ = tx.send(Input::Stop);
        }
    }

    /// Of several open games, the user means this one. False if it isn't open.
    fn put_last(&mut self, package: &str) -> bool {
        let Some(i) = self.open.iter().rposition(|g| g.package == package) else { return false };
        let game = self.open.remove(i);
        self.open.push(game);
        true
    }

    /// Before the ban warning was accepted nothing is played, and this goes nowhere.
    fn pad_moved(&self, pad: touch::Pad) {
        if let Some((_, tx, _)) = &self.playing {
            let _ = tx.send(Input::Pad(pad));
        }
    }

    fn pad_open_for(&self, package: &str) -> bool {
        self.pad.as_ref().is_some_and(|(p, _)| p == package)
    }

    /// True if a controller was open.
    fn pad_gone(&mut self) -> bool {
        if let Some((_, tx, _)) = &self.playing {
            let _ = tx.send(Input::PadGone);
        }
        self.pad.take().is_some()
    }

    fn is_game(&self, g: &Game, choices: &BTreeMap<String, bool>) -> bool {
        choices.get(&g.package).copied().unwrap_or_else(|| {
            self.android.get(&g.serial).and_then(|(_, games)| games.as_ref()).is_some_and(|games| games.contains(&g.package))
        })
    }

    /// The game that counts: the one opened last.
    fn game(&self, choices: &BTreeMap<String, bool>) -> Option<&Game> {
        self.open.iter().rev().find(|g| self.is_game(g, choices))
    }

    /// A phone with an open app of which nobody knows yet whether it is a game.
    fn unknown_phone(&self, choices: &BTreeMap<String, bool>, now: Instant) -> Option<String> {
        let asked = |g: &Game| {
            self.android.get(&g.serial).is_some_and(|(at, games)| games.is_some() || now.duration_since(*at) < ASK_AGAIN)
        };
        self.open.iter().find(|g| !choices.contains_key(&g.package) && !asked(g)).map(|g| g.serial.clone())
    }
}

// ---------- the thread that does it ----------

/// A game that is being played.
struct Running {
    game: Game,
    map: GameMap,
    tx: Sender<Input>,
    switches: Arc<Switches>,
    stopped: Arc<AtomicBool>,
    hooks: Option<Hooks>,
}

impl Drop for Running {
    fn drop(&mut self) {
        // The keyboard first, so that nothing is pressed any more after everything was lifted.
        self.hooks = None;
        self.stopped.store(true, Ordering::SeqCst);
        let _ = self.tx.send(Input::Stop);
    }
}

fn work(running: &mut Option<Running>) {
    let choices = store(maps::choices).unwrap_or_default();
    while let Some(serial) = state(|s| s.unknown_phone(&choices, Instant::now())) {
        let games = tauri::async_runtime::block_on(android::games(&serial)).ok();
        state(|s| s.android.insert(serial, (Instant::now(), games)));
    }
    let game = state(|s| s.game(&choices).cloned());
    let map = game.as_ref().and_then(|g| map_of(&g.package));
    offer(game.as_ref(), map.as_ref());

    let accepted = game.as_ref().is_some_and(|g| is_accepted(&g.package));
    let (keyboard, pad) = state(|s| {
        let Some(g) = &game else { return (false, false) };
        (s.keyboard.contains(&g.package), s.pad_open_for(&g.package))
    });
    let play = match (game, map) {
        (Some(g), Some(m)) if accepted && (keyboard || pad) => Some((g, m)),
        _ => None,
    };
    let Some((game, map)) = play else {
        state(State::stop_playing);
        *running = None;
        return;
    };
    // Stopped by `window_closed`, or another game's window.
    let current = state(|s| s.playing.as_ref().map(|p| p.0.clone()));
    if running.as_ref().is_some_and(|r| r.game != game || current.as_ref() != Some(&game.window)) {
        state(State::stop_playing);
        *running = None;
    }
    let r = running.get_or_insert_with(|| {
        let (tx, rx) = channel();
        let r = Running { game: game.clone(), map: map.clone(), tx, switches: Arc::default(), stopped: Arc::default(), hooks: None };
        player::start(game, map.clone(), r.switches.clone(), r.tx.clone(), rx, r.stopped.clone());
        state(|s| {
            s.playing = Some((r.game.window.clone(), r.tx.clone(), r.switches.clone()));
            // What was pressed since the controller was opened.
            if let Some((_, held)) = &s.pad {
                s.pad_moved(held.pad());
            }
        });
        r
    });
    if r.map != map {
        r.hooks = None;
        let _ = r.tx.send(Input::Map(map.clone()));
        r.map = map;
    }
    if !keyboard {
        r.hooks = None;
    } else if r.hooks.is_none() && r.map.has_keys() {
        let look = r.map.controls.iter().any(|c| c.kind == Kind::Look);
        let used = r.map.controls.iter().flat_map(|c| &c.keys).filter_map(|k| keys::code(k)).collect();
        match Hooks::start(r.game.hwnd, used, look, r.switches.clone(), keyboard::to(r.tx.clone(), Input::Key)) {
            Ok(h) => r.hooks = Some(h),
            Err(e) => {
                eprintln!("games: {e}");
                state(|s| s.keyboard.remove(&r.game.package));
            }
        }
    }
}

/// Offers the controller for this game on the phone, or takes the offer back.
fn offer(game: Option<&Game>, map: Option<&GameMap>) {
    let wanted = game.map(|g| (g.package.clone(), map.cloned()));
    let offered = state(|s| s.offered.clone());
    if wanted == offered {
        return;
    }
    let sent = match game {
        Some(g) => phone_link::send(pad_message(g, map)),
        None => phone_link::send(json!({"type": "padOff"})),
    };
    if game.is_none() {
        crate::xpad::offer_again(); // that took away the offer of a PC game too
    }
    state(|s| {
        // Not sent: `phone_ready` tries again.
        s.offered = wanted.filter(|_| sent.is_ok());
        if !s.offered.as_ref().is_some_and(|(p, _)| s.pad_open_for(p)) {
            s.pad_gone();
        }
    });
}

fn pad_message(g: &Game, map: Option<&GameMap>) -> Value {
    json!({"type": "pad", "mode": "game", "package": g.package, "title": g.title, "map": map})
}

// ---------- commands ----------

fn map_of(package: &str) -> Option<GameMap> {
    store(|s| maps::get(s, package)).ok().flatten()
}

fn is_accepted(package: &str) -> bool {
    store(|s| maps::risk_accepted(s).iter().any(|p| p == package)).unwrap_or(false)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameApp {
    pub package_name: String,
    pub label: String,
    /// Android says so, or the user does.
    pub is_game: bool,
    pub map: Option<GameMap>,
    /// The phone controller is open for it.
    pub controller: bool,
    /// Keyboard and mouse are on for it.
    pub keyboard: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct GamesStatus {
    /// The game that is open now.
    pub package: Option<String>,
    pub keyboard: bool,
    pub controller: bool,
    /// Games whose ban warning was accepted.
    pub warned: Vec<String>,
}

/// All apps on the phone, games and others.
pub async fn list(serial: &str) -> Result<Vec<GameApp>, String> {
    let (all, games) = tokio::join!(apps::list_apps(serial), android::games(serial));
    let all = all?;
    if let Ok(games) = games {
        let before = state(|s| s.android.insert(serial.to_string(), (Instant::now(), Some(games.clone()))));
        // Only when it is news: the window answers every change with another `games_list`.
        if before.and_then(|(_, known)| known).as_ref() != Some(&games) {
            look_again();
        }
    }
    let (choices, mut all_maps) = store(|s| (maps::choices(s), maps::all(s)))?;
    Ok(state(|s| {
        let app = |a: apps::LauncherApp| {
            let android = s.android.get(serial).and_then(|(_, g)| g.as_ref()).is_some_and(|g| g.contains(&a.package_name));
            GameApp {
                is_game: choices.get(&a.package_name).copied().unwrap_or(android),
                map: all_maps.remove(&a.package_name),
                controller: s.pad_open_for(&a.package_name),
                keyboard: s.keyboard_on(&a.package_name),
                package_name: a.package_name,
                label: a.label,
            }
        };
        all.into_iter().map(app).collect()
    }))
}

impl State {
    fn keyboard_on(&self, package: &str) -> bool {
        let paused = || {
            let window = self.open.iter().rev().find(|g| g.package == package).map(|g| &g.window);
            self.playing.as_ref().is_some_and(|(w, _, s)| Some(w) == window && s.paused.load(Ordering::SeqCst))
        };
        self.keyboard.contains(package) && !paused()
    }
}

pub fn status() -> GamesStatus {
    let (choices, warned) = store(|s| (maps::choices(s), maps::risk_accepted(s))).unwrap_or_default();
    state(|s| {
        let package = s.game(&choices).map(|g| g.package.clone());
        GamesStatus {
            keyboard: package.as_ref().is_some_and(|p| s.keyboard_on(p)),
            controller: package.as_ref().is_some_and(|p| s.pad_open_for(p)),
            package,
            warned,
        }
    })
}

pub fn set_game(package: &str, is_game: Option<bool>) -> Result<(), String> {
    store(|s| maps::choose(s, package, is_game))??;
    look_again();
    Ok(())
}

pub fn set_map(package: &str, map: Option<GameMap>) -> Result<(), String> {
    let keys = map.as_ref().is_some_and(GameMap::has_keys);
    store(|s| maps::set(s, package, map))??;
    if !keys {
        state(|s| s.keyboard.remove(package));
    }
    look_again();
    Ok(())
}

pub fn accept_risk(package: &str) -> Result<(), String> {
    store(|s| maps::accept_risk(s, package))??;
    look_again();
    Ok(())
}

/// Keyboard and mouse for this game on or off; F8 pauses it meanwhile.
pub fn set_keyboard(package: &str, on: bool) -> Result<(), String> {
    if !is_package_name(package) {
        return Err("That doesn't look like an app on your phone.".into());
    }
    if on {
        may_use_keys(is_accepted(package), map_of(package).as_ref())?;
    }
    state(|s| {
        if !on {
            s.keyboard.remove(package);
            return;
        }
        s.keyboard.insert(package.to_string());
        s.put_last(package);
        // Another game's player is replaced, so its switches don't matter.
        if let Some((_, _, switches)) = &s.playing {
            switches.paused.store(false, Ordering::SeqCst);
        }
    });
    look_again();
    Ok(())
}

fn may_use_keys(accepted: bool, map: Option<&GameMap>) -> Result<(), String> {
    if !accepted {
        return Err("Read the warning about bans for this game first.".into());
    }
    match map {
        None => Err("Set up the controls of this game first.".into()),
        Some(m) if !m.has_keys() => Err("Choose a key for at least one control of this game first.".into()),
        Some(_) => Ok(()),
    }
}

/// JPEG of what the game shows right now.
pub async fn picture(package: &str) -> Result<Vec<u8>, String> {
    let open = state(|s| s.open.iter().rev().find(|g| g.package == package).cloned());
    let game = open.ok_or("Open the game first. Its picture is taken from its window.")?;
    let tall = crate::desktop::win32::client_size(game.hwnd).is_none_or(|(w, h)| h > w);
    let display = match crate::desktop::display_of(&game.window) {
        Some(id) => android::display_size(&game.serial, id, tall).await,
        None => None,
    };
    tauri::async_runtime::spawn_blocking(move || picture::jpeg(game.hwnd, display)).await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(window: &str, package: &str) -> Game {
        Game { window: window.into(), hwnd: 1, serial: "phone".into(), package: package.into(), title: "Title".into() }
    }

    fn some_state() -> State {
        let mut s = State { open: vec![game("w1", "com.a.game"), game("w2", "com.b.game"), game("w3", "com.c.app")], ..State::default() };
        s.android.insert("phone".into(), (Instant::now(), Some(HashSet::from(["com.a.game".into(), "com.b.game".into()]))));
        s
    }

    #[test]
    fn the_game_opened_last_counts_and_the_user_knows_better_than_android() {
        let mut s = some_state();
        let none = BTreeMap::new();
        assert_eq!(s.game(&none).unwrap().window, "w2");
        assert_eq!(s.game(&BTreeMap::from([("com.c.app".to_string(), true)])).unwrap().window, "w3");
        assert_eq!(s.game(&BTreeMap::from([("com.b.game".to_string(), false)])).unwrap().window, "w1");
        s.android.clear();
        assert_eq!(s.game(&none), None);
    }

    #[test]
    fn the_phone_is_asked_once_and_not_again_at_once_after_a_failure() {
        let mut s = some_state();
        let (none, now) = (BTreeMap::new(), Instant::now());
        assert_eq!(s.unknown_phone(&none, now), None);
        s.android.clear();
        assert_eq!(s.unknown_phone(&none, now), Some("phone".into()));
        s.android.insert("phone".into(), (now, None));
        assert_eq!(s.unknown_phone(&none, now), None);
        assert_eq!(s.unknown_phone(&none, now + ASK_AGAIN), Some("phone".into()));
        let known = s.open.iter().map(|g| (g.package.clone(), false)).collect();
        assert_eq!(s.unknown_phone(&known, now + ASK_AGAIN), None);
    }

    #[test]
    fn no_keys_before_the_warning_was_accepted() {
        let map = |keys: Value| -> GameMap {
            let c = json!({"id": "c1", "kind": "button", "x": 0.5, "y": 0.5, "r": 0.1, "pad": "a", "keys": keys});
            serde_json::from_value(json!({"version": 1, "look": {"speed": 1.0}, "controls": [c]})).unwrap()
        };
        assert!(may_use_keys(false, Some(&map(json!(["Space"])))).unwrap_err().contains("warning"));
        assert!(may_use_keys(true, None).is_err());
        assert!(may_use_keys(true, Some(&map(json!([])))).is_err());
        assert!(may_use_keys(true, Some(&map(json!(["Space"])))).is_ok());
    }

    #[test]
    fn closing_and_losing_the_controller_reach_the_player() {
        let (tx, rx) = channel();
        let switches = Arc::new(Switches::default());
        switches.ready.store(true, Ordering::SeqCst);
        let mut s = some_state();
        s.playing = Some(("w2".into(), tx, switches.clone()));
        s.pad = Some(("com.b.game".into(), Held::new(Instant::now())));
        assert!(s.pad_open_for("com.b.game") && !s.pad_open_for("com.a.game"));
        assert!(s.pad_gone());
        assert!(!s.pad_gone());
        s.keyboard.insert("com.b.game".into());
        assert!(s.keyboard_on("com.b.game"));
        switches.paused.store(true, Ordering::SeqCst);
        assert!(!s.keyboard_on("com.b.game"));
        assert!(s.put_last("com.a.game"));
        assert_eq!(s.game(&BTreeMap::new()).unwrap().window, "w1");
        assert!(!s.put_last("com.closed.game"));
        s.stop_playing();
        assert!(!switches.ready.load(Ordering::SeqCst));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [Input::PadGone, Input::PadGone, Input::Stop]);
    }

    #[test]
    fn the_offer_is_what_the_phone_expects() {
        assert_eq!(
            pad_message(&game("w1", "com.a.game"), None),
            json!({"type": "pad", "mode": "game", "package": "com.a.game", "title": "Title", "map": null})
        );
    }

    #[test]
    fn a_controller_for_something_else_is_left_to_others() {
        assert!(!on_message(&json!({"type": "padState", "b": 1})));
        assert!(!on_message(&json!({"type": "padClosed"})));
        assert!(!on_message(&json!({"type": "volume"})));
    }
}
