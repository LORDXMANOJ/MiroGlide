//! PC games with the phone as an Xbox controller.
//!
//! A game in front (`games.rs`, `libraries.rs`) is offered to the phone ("pad", mode "pc"). When
//! the phone opens its controller, a virtual one is plugged in (`pad.rs`, `vigem.rs`) and gets what
//! the phone sends (`session.rs`); the game's rumble goes back. It is unplugged when the game ends.
//! Button presses are never logged.

mod games;
mod libraries;
mod pad;
mod session;
mod vigem;
mod win32;

use crate::phone_link;
use games::{Game, InFront, Installed, Watch};
use pad::{Pad, PadError, PadState, Rumble, RumbleGate};
use serde::Serialize;
use serde_json::{json, Value};
use session::Session;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use vigem::{Driver, Vigem};

pub const ENABLED: &str = "xpad.enabled";
/// Programs the user added, full paths.
pub const GAMES: &str = "xpad.games";
const CHANGED: &str = "xpad://changed";
const MAX_ADDED: usize = 200;

const TICK: Duration = Duration::from_millis(500);
/// New games turn up while MiroGlide runs; the lists are read again at most this often.
const READ_AGAIN: Duration = Duration::from_secs(30);
/// After a failure. An open controller on the phone takes a new offer at once, so without a
/// pause both sides would try without end.
const OFFER_AFTER_FAILURE: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    DriverMissing,
    Ready,
    Connected,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Program {
    pub path: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct XpadStatus {
    pub state: Kind,
    /// In plain words, to be shown as it is.
    pub message: String,
    pub enabled: bool,
    /// Where the user gets the driver, only while it is missing.
    pub download_page: Option<&'static str>,
    /// Title of the PC game that runs now.
    pub game: Option<String>,
    /// The user's own additions.
    pub added: Vec<Program>,
    /// The last program in front that isn't known as a game: "Is this a game?"
    pub last_program: Option<Program>,
}

#[derive(Default)]
struct State {
    watch: Watch,
    session: Session,
    connecting: bool,
    /// Package of the game the phone was told about.
    offered: Option<String>,
    /// The connection dropped since then.
    offer_again: bool,
    /// The controller failed: nothing is offered before this.
    pause_until: Option<Instant>,
    driver: Driver,
    problem: Option<String>,
    last_program: Option<Program>,
    /// What the window was told last.
    shown: Option<XpadStatus>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// Apart from `STATE`: rumble comes on the pad's own thread, also while the pad is unplugged.
static RUMBLE: Mutex<Option<RumbleGate>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(STATE.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert_with(State::default))
}

/// Sends while holding the lock, so a "stop" can't be overtaken by an older rumble.
fn rumble(f: impl FnOnce(&mut RumbleGate) -> Option<Rumble>) {
    let mut gate = RUMBLE.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(r) = f(gate.get_or_insert_with(RumbleGate::default)) {
        let _ = phone_link::send(json!({ "type": "rumble", "strong": r.strong, "weak": r.weak }));
    }
}

fn enabled() -> bool {
    phone_link::setting(ENABLED) != false
}

fn added() -> Vec<String> {
    paths(&phone_link::setting(GAMES))
}

fn paths(setting: &Value) -> Vec<String> {
    setting.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

fn program(path: &str) -> Program {
    Program { path: path.to_string(), title: games::name_of(path).to_string() }
}

// ----- For the window -----

pub fn status() -> XpadStatus {
    let driver = vigem::driver();
    let (enabled, added) = (enabled(), added());
    with(|s| {
        s.driver = driver;
        s.status(enabled, &added)
    })
}

impl State {
    fn status(&self, enabled: bool, added: &[String]) -> XpadStatus {
        let game = self.watch.game().map(|g| g.title.clone());
        let (state, message) = if self.driver == Driver::Missing {
            (Kind::DriverMissing, "To play PC games with your phone, Windows needs a small free driver called ViGEmBus. Download it from its official page, install it, then come back here.".to_string())
        } else if let Some(problem) = &self.problem {
            (Kind::Error, problem.clone())
        } else if self.driver == Driver::Stopped {
            (Kind::Error, "The controller driver is installed, but Windows hasn't started it. Restart your PC.".to_string())
        } else if self.session.is_plugged_in() {
            let message = if self.session.is_open() {
                "Your phone is the controller now."
            } else {
                "The controller is connected. Open it on your phone to play."
            };
            (Kind::Connected, message.to_string())
        } else if !enabled {
            (Kind::Ready, "Phone controller for PC games is off.".to_string())
        } else {
            (Kind::Ready, "Ready. Start a PC game, then tap the message on your phone.".to_string())
        };
        XpadStatus {
            state,
            message,
            enabled,
            download_page: (state == Kind::DriverMissing).then_some(vigem::DOWNLOAD_PAGE),
            game,
            added: added.iter().map(|p| program(p)).collect(),
            last_program: self.last_program.clone(),
        }
    }

    /// The game the phone should know about.
    fn wanted(&self, enabled: bool) -> Option<&Game> {
        let paused = self.pause_until.is_some_and(|t| Instant::now() < t);
        self.watch.game().filter(|_| enabled && self.driver == Driver::Ready && !paused)
    }
}

/// Tells the window, if there is anything new.
fn publish() {
    let (enabled, added) = (enabled(), added());
    let changed = with(|s| {
        let now = Some(s.status(enabled, &added));
        let changed = now != s.shown;
        s.shown = now;
        changed
    });
    if changed {
        phone_link::emit(CHANGED, ());
    }
}

/// Call after the setting was saved.
pub fn enabled_changed() {
    if !enabled() {
        turn_off();
    }
    publish();
}

/// The new value of the `GAMES` setting.
pub fn with_game(setting: &Value, exe: &str) -> Result<Value, String> {
    let path = std::path::Path::new(exe);
    if !path.is_absolute() || !exe.to_lowercase().ends_with(".exe") {
        return Err("Choose the game's program file. Its name ends with .exe.".into());
    }
    if !path.is_file() {
        return Err("This file isn't there any more. Choose the game again.".into());
    }
    if games::is_never_a_game(exe) {
        return Err(format!("{} can't be added, because it isn't a game.", games::name_of(exe)));
    }
    let mut all = paths(setting);
    if !all.iter().any(|p| games::same_path(p, exe)) {
        if all.len() >= MAX_ADDED {
            return Err("Your list is full. Remove a game first.".into());
        }
        all.push(exe.to_string());
    }
    Ok(json!(all))
}

pub fn without_game(setting: &Value, exe: &str) -> Value {
    let mut all = paths(setting);
    all.retain(|p| !games::same_path(p, exe));
    json!(all)
}

/// Call after the setting was saved. The background thread looks at the program in front again.
pub fn games_changed(removed: Option<&str>) {
    let ended = with(|s| {
        s.last_program = None;
        let gone = removed.is_some_and(|exe| s.watch.game().is_some_and(|g| games::same_path(&g.place, exe)));
        if gone {
            s.watch.clear();
        }
        gone
    });
    if ended {
        end_session();
        offer();
    }
    publish();
}

/// Opens the driver's official page in the browser. Only because the user clicked the link.
pub fn open_download_page() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg(vigem::DOWNLOAD_PAGE)
        .spawn()
        .map(|_| ())
        .map_err(|_| format!("Your browser didn't open. The page is {}", vigem::DOWNLOAD_PAGE))
}

// ----- From the phone -----

/// "padOpen", "padClosed" and "padState". False when it isn't about a PC game.
pub fn on_message(m: &Value) -> bool {
    let now = Instant::now();
    match m["type"].as_str().unwrap_or_default() {
        "padState" => {
            let Some(state) = PadState::parse(m) else { return false };
            let Some(result) = with(|s| s.session.is_open().then(|| s.session.state(state, now))) else { return false };
            check(result);
            true
        }
        "padOpen" => {
            let package = m["package"].as_str().unwrap_or_default();
            if package.starts_with(games::PACKAGE_PREFIX) {
                open(package, now);
                return true;
            }
            close(); // an Android game took over
            false
        }
        "padClosed" => close(),
        _ => false,
    }
}

/// Any message from the phone: it is there, so what it holds counts.
pub fn on_sign_of_life() {
    let result = with(|s| if s.session.is_open() { s.session.sign_of_life(Instant::now()) } else { Ok(()) });
    check(result);
}

/// The connection to the phone ended.
pub fn on_link_lost() {
    let result = with(|s| {
        s.offer_again = true;
        s.session.close()
    });
    rumble(|g| {
        g.link_lost();
        None
    });
    check(result);
    publish();
}

/// A PC game runs that the phone was told about.
pub fn has_offer() -> bool {
    with(|s| s.offered.is_some())
}

/// The phone forgot the offer, because a phone game ended.
pub fn offer_again() {
    with(|s| s.offer_again = true);
}

fn open(package: &str, now: Instant) {
    enum Next {
        TakeBack,
        Go(Result<(), PadError>),
        Connect,
    }
    let enabled = enabled();
    let next = with(|s| {
        if s.wanted(enabled).is_none_or(|g| g.package() != package) {
            return Next::TakeBack; // an old offer: that game has ended
        }
        let result = s.session.open(now);
        if s.session.is_plugged_in() || s.connecting {
            return Next::Go(result);
        }
        s.connecting = true;
        s.problem = None;
        Next::Connect
    });
    match next {
        Next::TakeBack => return take_back(),
        Next::Go(result) => {
            rumble(|g| g.open(true));
            check(result);
        }
        Next::Connect => {
            // Takes a moment; the phone's messages must not wait for it.
            rumble(|g| g.open(true));
            let package = package.to_string();
            std::thread::spawn(move || connect(&package));
        }
    }
    publish();
}

fn connect(package: &str) {
    let mut pad: Box<dyn Pad> = Box::<Vigem>::default();
    let result = pad.connect(Box::new(|r| rumble(|g| g.set(r))));
    let enabled = enabled();
    let (result, unused) = with(|s| {
        s.connecting = false;
        if let Err(e) = result {
            return (Err(e), Some(pad));
        }
        // The game may have ended meanwhile.
        if s.wanted(enabled).is_none_or(|g| g.package() != package) {
            return (Ok(()), Some(pad));
        }
        (s.session.plug_in(pad), None)
    });
    drop(unused);
    check(result);
    publish();
}

/// True if the controller was open for a PC game.
fn close() -> bool {
    let Some(result) = with(|s| s.session.is_open().then(|| s.session.close())) else { return false };
    rumble(|g| g.open(false));
    check(result);
    publish();
    true
}

/// A controller that doesn't work is unplugged and closed on the phone too. The offer comes back
/// after a pause, so a tap on it tries again.
fn check(result: Result<(), PadError>) {
    if let Err(e) = result {
        with(|s| {
            s.problem = Some(e.to_string());
            s.pause_until = Some(Instant::now() + OFFER_AFTER_FAILURE);
        });
        end_session();
        take_back();
        publish();
    }
}

fn take_back() {
    let _ = phone_link::send(json!({ "type": "padOff" }));
    with(|s| s.offered = None);
}

fn end_session() {
    let pad = with(|s| s.session.end());
    drop(pad); // unplugs; without the lock, because it takes a moment
    rumble(RumbleGate::unplugged);
}

fn turn_off() {
    let was_on = with(|s| {
        let on = s.watch.game().is_some() || s.session.is_open() || s.session.is_plugged_in() || s.offered.is_some();
        s.watch.clear();
        s.problem = None;
        s.pause_until = None;
        s.last_program = None;
        on
    });
    if was_on {
        end_session();
        offer();
    }
}

// ----- Background thread -----

/// Call once from `lib.rs` setup, after `phone_link::init`.
pub fn init() {
    let _ = std::thread::Builder::new().name("xpad".into()).spawn(|| {
        let mut lists = Lists::default();
        loop {
            std::thread::sleep(TICK);
            if enabled() {
                look(&mut lists);
                hold();
            } else {
                turn_off();
            }
            publish();
        }
    });
}

#[derive(Default)]
struct Lists {
    installed: Vec<Installed>,
    read_at: Option<Instant>,
    /// Looked up last, so the lists are only read again for a program that is new in front.
    unknown: Option<String>,
}

impl Lists {
    fn find(&mut self, exe: &str) -> Option<Game> {
        let added = added();
        let mut found = games::find(exe, &self.installed, &added);
        let is_new = self.unknown.as_deref() != Some(exe);
        if found.is_none() && is_new && self.read_at.is_none_or(|t| t.elapsed() >= READ_AGAIN) {
            self.installed = libraries::read();
            self.read_at = Some(Instant::now());
            found = games::find(exe, &self.installed, &added);
            self.unknown = Some(exe.to_string());
        }
        found
    }
}

/// Which game runs, and whether the phone knows.
fn look(lists: &mut Lists) {
    let front = win32::front_program();
    let game = front.as_ref().and_then(|(_, path)| lists.find(path));
    let driver = vigem::driver();
    let ended = with(|s| {
        if s.driver != driver {
            s.driver = driver;
            s.problem = None;
        }
        if let Some((_, path)) = front.as_ref().filter(|(_, p)| game.is_none() && !games::is_never_a_game(p)) {
            s.last_program = Some(program(path));
        }
        let front = front.zip(game).map(|((pid, path), game)| InFront { pid, path, game });
        let playing = s.session.is_open();
        let changed = s.watch.tick(front, playing, win32::program_path, Instant::now());
        if changed {
            s.problem = None;
            s.pause_until = None;
        }
        changed && (playing || s.session.is_plugged_in())
    });
    if ended {
        end_session();
    }
    offer();
}

/// Lets go of everything when the phone has gone silent.
fn hold() {
    match with(|s| s.session.tick(Instant::now())) {
        Ok(true) => {
            let _ = phone_link::send(json!({ "type": "ping" }));
        }
        Ok(false) => {}
        Err(e) => check(Err(e)),
    }
}

/// Offers the controller for the running game, or takes the offer back. Without a phone it is
/// tried again on the next round.
fn offer() {
    let enabled = enabled();
    let (wanted, offered, again) = with(|s| (s.wanted(enabled).cloned(), s.offered.clone(), s.offer_again));
    let package = wanted.as_ref().map(Game::package);
    if package == offered && !(again && offered.is_some()) {
        return;
    }
    if offered.is_some() && package != offered {
        if phone_link::send(json!({ "type": "padOff" })).is_err() {
            return;
        }
        with(|s| s.offered = None);
        crate::games::phone_ready(); // "padOff" also took away the offer of a phone game
    }
    if let Some(game) = wanted {
        if phone_link::send(offer_message(&game)).is_ok() {
            with(|s| {
                s.offered = package;
                s.offer_again = false;
            });
        }
    }
}

fn offer_message(game: &Game) -> Value {
    json!({ "type": "pad", "mode": "pc", "package": game.package(), "title": game.title, "map": null })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        Game { title: "Half-Life 2".into(), place: r"d:\hl2".into() }
    }

    fn running(driver: Driver) -> State {
        let mut s = State { driver, ..State::default() };
        let front = InFront { pid: 1, path: "x".into(), game: game() };
        s.watch.tick(Some(front), false, |_| Some("x".into()), Instant::now());
        s
    }

    #[test]
    fn the_offer_follows_the_contract() {
        let m = offer_message(&game());
        assert_eq!((&m["type"], &m["mode"], &m["title"]), (&json!("pad"), &json!("pc"), &json!("Half-Life 2")));
        assert_eq!(m["map"], Value::Null);
        assert!(m["package"].as_str().unwrap().starts_with("pc."));
    }

    #[test]
    fn the_phone_is_only_offered_what_works() {
        assert!(running(Driver::Ready).wanted(true).is_some());
        assert!(running(Driver::Ready).wanted(false).is_none());
        assert!(running(Driver::Missing).wanted(true).is_none());
        assert!(running(Driver::Stopped).wanted(true).is_none());
        let mut failed = running(Driver::Ready);
        failed.pause_until = Some(Instant::now() + OFFER_AFTER_FAILURE);
        assert!(failed.wanted(true).is_none());
        failed.pause_until = Some(Instant::now());
        assert!(failed.wanted(true).is_some());
    }

    #[test]
    fn the_window_gets_a_clear_state() {
        let missing = running(Driver::Missing).status(true, &[]);
        assert_eq!((missing.state, missing.download_page), (Kind::DriverMissing, Some(vigem::DOWNLOAD_PAGE)));
        let ready = running(Driver::Ready).status(true, &[r"C:\a\b.exe".into()]);
        assert_eq!((ready.state, ready.download_page, ready.game.as_deref()), (Kind::Ready, None, Some("Half-Life 2")));
        assert_eq!(ready.added, [Program { path: r"C:\a\b.exe".into(), title: "b".into() }]);
        assert_eq!(running(Driver::Stopped).status(true, &[]).state, Kind::Error);
        let mut broken = running(Driver::Ready);
        broken.problem = Some("x".into());
        assert_eq!(broken.status(true, &[]).state, Kind::Error);
        assert_eq!(serde_json::to_value(missing).unwrap()["state"], "driverMissing");
    }

    #[test]
    fn games_can_be_added_once_and_removed() {
        let dir = std::env::temp_dir().join(format!("miroglide-xpad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str| {
            let p = dir.join(name);
            std::fs::write(&p, "").unwrap();
            p.to_string_lossy().into_owned()
        };
        let (quake, vlc, text) = (file("Quake.exe"), file("vlc.exe"), file("notes.txt"));
        let one = with_game(&Value::Null, &quake).unwrap();
        assert_eq!(one, json!([quake]));
        assert_eq!(with_game(&one, &quake.to_uppercase()).unwrap(), one);
        assert!(with_game(&one, &vlc).is_err());
        assert!(with_game(&one, &text).is_err());
        assert!(with_game(&one, "Quake.exe").is_err());
        assert!(with_game(&one, &dir.join("gone.exe").to_string_lossy()).is_err());
        assert_eq!(without_game(&one, &quake.to_lowercase()), json!([]));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn messages_about_android_games_are_left_to_others() {
        assert!(!on_message(&json!({"type":"padOpen","package":"com.some.game"})));
        assert!(!on_message(&json!({"type":"padState","b":1})));
        assert!(!on_message(&json!({"type":"padClosed"})));
        assert!(!on_message(&json!({"type":"posted"})));
    }
}
