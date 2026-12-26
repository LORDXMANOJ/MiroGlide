//! Plays one open game: takes what the controller, keyboard and mouse do, and sends the touches to
//! the display of the game's window. Runs on its own thread; the connection to the phone is made
//! again when it breaks, and whatever ends it, all fingers are lifted first.

use super::keyboard::{KeyInput, Switches};
use super::maps::GameMap;
use super::touch::{Action, Machine, Pad, Touch};
use super::{android, Game};
use crate::desktop::{self, win32};
use glide_core::protocol::{self, ACTION_DOWN, ACTION_MOVE, ACTION_UP};
use glide_core::session::TouchSession;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Key(KeyInput),
    Pad(Pad),
    PadGone,
    Map(GameMap),
    Size((u32, u32)),
    Stop,
}

const RETRY: Duration = Duration::from_secs(3);
/// While looking with a stick; about once per picture of the game.
const TICK: Duration = Duration::from_millis(8);
const IDLE: Duration = Duration::from_millis(250);
/// The last touches must arrive before the connection ends.
const LAST_TOUCHES: Duration = Duration::from_millis(150);
/// How often the size of the game's display is asked for even if its window looks the same.
const SIZE_AGAIN: Duration = Duration::from_secs(5);

/// Starts playing. `tx` leads to `rx`; it is used to report changes of the display.
pub fn start(game: Game, map: GameMap, switches: Arc<Switches>, tx: Sender<Input>, rx: Receiver<Input>, stopped: Arc<AtomicBool>) {
    let (s, st) = (switches.clone(), stopped.clone());
    spawn("games-watch", move || watch(&s, &st));
    let (g, st) = (game.clone(), stopped);
    spawn("games-size", move || watch_size(&g, &tx, &st));
    spawn("games-touch", move || play(&game, map, &switches, &rx));
}

fn spawn(name: &str, run: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(run) {
        eprintln!("games: {name} didn't start: {e}");
    }
}

/// The state of all input, and the fingers when the phone is connected.
struct Hands {
    map: GameMap,
    pad: Pad,
    machine: Option<Machine>,
}

impl Hands {
    fn take(&mut self, input: Input, now: u64) -> Vec<Touch> {
        match &input {
            Input::Map(map) => self.map = map.clone(),
            Input::Pad(pad) => self.pad = *pad,
            Input::PadGone => self.pad = Pad::default(),
            _ => {}
        }
        let Some(m) = self.machine.as_mut() else { return Vec::new() };
        match input {
            Input::Key(KeyInput::Key { code, down }) => m.key(code, down),
            Input::Key(KeyInput::Wheel(code)) => m.wheel(code, now),
            Input::Key(KeyInput::Look { dx, dy }) => m.mouse(dx, dy, now),
            Input::Key(KeyInput::Release | KeyInput::Toggled) => m.release_keys(),
            Input::Pad(pad) => m.set_pad(pad),
            Input::PadGone => m.release_pad(),
            Input::Map(map) => m.set_map(&map),
            Input::Size(size) => m.set_size(size),
            Input::Stop => m.release_all(),
        }
    }
}

/// Everything that is waiting, in order; mouse movements that follow each other become one.
fn waiting(first: Input, rx: &Receiver<Input>) -> Vec<Input> {
    let mut all = vec![first];
    while let Ok(next) = rx.try_recv() {
        match (all.last_mut(), &next) {
            (Some(Input::Key(KeyInput::Look { dx, dy })), Input::Key(KeyInput::Look { dx: x, dy: y })) => {
                *dx = dx.saturating_add(*x);
                *dy = dy.saturating_add(*y);
            }
            _ => all.push(next),
        }
    }
    all
}

fn encode(touches: &[Touch], (w, h): (u32, u32)) -> Vec<u8> {
    let message = |t: &Touch| {
        let action = match t.action {
            Action::Down => ACTION_DOWN,
            Action::Move => ACTION_MOVE,
            Action::Up => ACTION_UP,
        };
        protocol::inject_finger(action, t.finger, t.x, t.y, w as u16, h as u16)
    };
    touches.iter().flat_map(message).collect()
}

fn connect(game: &Game) -> Result<(TouchSession, (u32, u32)), String> {
    let display = desktop::display_of(&game.window).ok_or("the game's display isn't known yet")?;
    let size = size_of(game, display).ok_or("the size of the game's display isn't known")?;
    let adb = crate::adb::adb_path().ok_or("adb is missing")?;
    let server = adb.with_file_name("scrcpy-server");
    let session = TouchSession::start(&adb, &game.serial, &server, display).map_err(|e| e.to_string())?;
    Ok((session, size))
}

fn size_of(game: &Game, display: i32) -> Option<(u32, u32)> {
    let tall = win32::client_size(game.hwnd).is_none_or(|(w, h)| h > w);
    tauri::async_runtime::block_on(android::display_size(&game.serial, display, tall))
}

fn play(game: &Game, map: GameMap, switches: &Switches, rx: &Receiver<Input>) {
    let start = Instant::now();
    let now = || start.elapsed().as_millis() as u64;
    let mut hands = Hands { map, pad: Pad::default(), machine: None };
    let mut session: Option<TouchSession> = None;
    let mut size = (1, 1);
    let mut try_at = Instant::now();
    loop {
        let mut touches = Vec::new();
        if session.is_none() && Instant::now() >= try_at {
            match connect(game) {
                Ok((s, display)) => {
                    (session, size) = (Some(s), display);
                    let mut m = Machine::new(&hands.map, size);
                    m.tick(now());
                    touches = m.set_pad(hands.pad);
                    hands.machine = Some(m);
                    switches.ready.store(true, Ordering::SeqCst);
                }
                Err(e) => {
                    eprintln!("games: can't touch the game yet: {e}");
                    try_at = Instant::now() + RETRY;
                }
            }
        }
        let wait = match &hands.machine {
            _ if !touches.is_empty() => Duration::ZERO,
            Some(m) if m.wants_ticks() => TICK,
            _ => IDLE,
        };
        let mut stop = false;
        match rx.recv_timeout(wait) {
            Ok(first) => {
                for input in waiting(first, rx) {
                    if input == Input::Key(KeyInput::Toggled) {
                        super::changed();
                    }
                    stop |= input == Input::Stop;
                    if let Input::Size(s) = input {
                        size = s;
                    }
                    touches.extend(hands.take(input, now()));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                stop = true;
                touches.extend(hands.take(Input::Stop, now()));
            }
        }
        if stop {
            switches.ready.store(false, Ordering::SeqCst);
        } else if let Some(m) = hands.machine.as_mut() {
            touches.extend(m.tick(now()));
        }
        let broken = session.as_ref().is_some_and(|s| {
            if touches.is_empty() { !s.is_alive() } else { s.send(&encode(&touches, size)).is_err() }
        });
        if stop {
            if session.is_some() && !broken {
                std::thread::sleep(LAST_TOUCHES);
            }
            return;
        }
        if broken {
            // Keys go to the game's window again until the phone is back.
            switches.ready.store(false, Ordering::SeqCst);
            (session, hands.machine) = (None, None);
            try_at = Instant::now() + RETRY;
        }
    }
}

/// Glide taking the keyboard, and the phone with the controller going away.
fn watch(switches: &Switches, stopped: &AtomicBool) {
    while !stopped.load(Ordering::SeqCst) {
        let glide = crate::glide::activity().is_some_and(|(_, on_phone)| on_phone);
        switches.glide.store(glide, Ordering::SeqCst);
        super::check_pad();
        std::thread::sleep(Duration::from_millis(40));
    }
}

/// A game that turns its screen gets a window of another shape: ask for the new size then.
fn watch_size(game: &Game, tx: &Sender<Input>, stopped: &AtomicBool) {
    let mut seen = win32::client_size(game.hwnd);
    let mut asked = Instant::now();
    while !stopped.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(200));
        let window = win32::client_size(game.hwnd);
        // Wait until the window has settled.
        let turned = window != seen;
        seen = window;
        if turned {
            asked = Instant::now() - SIZE_AGAIN + Duration::from_millis(250);
        }
        if win32::is_minimized(game.hwnd) || asked.elapsed() < SIZE_AGAIN {
            continue;
        }
        if let Some(size) = desktop::display_of(&game.window).and_then(|d| size_of(game, d)) {
            if tx.send(Input::Size(size)).is_err() {
                return;
            }
        }
        asked = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn look(dx: i32, dy: i32) -> Input {
        Input::Key(KeyInput::Look { dx, dy })
    }

    fn key(down: bool) -> Input {
        Input::Key(KeyInput::Key { code: 0x39, down })
    }

    fn map(x: f64) -> GameMap {
        serde_json::from_value(json!({"version":1,"look":{"speed":1.0},"controls":[
            {"id":"c1","kind":"button","x":x,"y":0.5,"r":0.1,"pad":"a","keys":["Space"]}]}))
        .unwrap()
    }

    #[test]
    fn mouse_movements_are_joined_but_nothing_changes_places() {
        let (tx, rx) = std::sync::mpsc::channel();
        for i in [look(2, 1), key(true), look(1, 0), look(1, -1), key(false)] {
            tx.send(i).unwrap();
        }
        assert_eq!(waiting(look(1, 1), &rx), [look(3, 2), key(true), look(2, -1), key(false)]);
    }

    #[test]
    fn what_changes_while_the_phone_is_away_counts_afterwards() {
        let mut h = Hands { map: map(0.1), pad: Pad::default(), machine: None };
        let pad = Pad { buttons: 0x1000, ..Pad::default() };
        assert_eq!(h.take(Input::Map(map(0.5)), 0), []);
        assert_eq!(h.take(Input::Pad(pad), 0), []);
        assert_eq!((h.map.clone(), h.pad), (map(0.5), pad));
        h.machine = Some(Machine::new(&h.map, (100, 100)));
        assert_eq!(h.take(Input::Pad(pad), 0), [Touch { finger: 0, action: Action::Down, x: 50, y: 50 }]);
        assert_eq!(h.take(key(true), 0), []);
        assert_eq!(h.take(Input::Key(KeyInput::Toggled), 0), [], "the controller still holds it");
        assert_eq!(h.take(Input::Stop, 0), [Touch { finger: 0, action: Action::Up, x: 50, y: 50 }]);
    }

    #[test]
    fn touches_become_scrcpy_messages_in_a_row() {
        let t = |action| Touch { finger: 2, action, x: 7, y: 9 };
        let bytes = encode(&[t(Action::Down), t(Action::Up)], (2800, 1272));
        assert_eq!(bytes.len(), 64);
        assert_eq!((bytes[1], bytes[33]), (0, 1));
        assert_eq!(bytes[..32], protocol::inject_finger(ACTION_DOWN, 2, 7, 9, 2800, 1272));
    }
}
