//! Turns the state of a controller, the keyboard and the mouse into fingers on the game's screen.
//! Pure: no clock (times come in as milliseconds), no phone, no Windows.
//!
//! Every control has at most one finger, whose number is the control's place in the map. What
//! should be pressed is compared with what is pressed, so a finger can't be forgotten:
//! [`Machine::release_all`] lifts every finger that was ever reported as down.

use super::keys::{self, Code};
use super::maps::{Control, GameMap, Kind, PadName};
use serde::Deserialize;
use std::collections::HashSet;

/// Android and scrcpy take this many fingers at once.
const MAX_FINGERS: usize = 10;

// Controller, the usual XInput values: how far a stick or trigger moves before it counts.
const LEFT_REST: f64 = 7849.0 / 32767.0;
const RIGHT_REST: f64 = 8689.0 / 32767.0;
/// A stick that was moved counts as let go below this part of the rest zone.
const REST_AGAIN: f64 = 0.7;
const TRIGGER_ON: u8 = 40;
const TRIGGER_OFF: u8 = 20;

/// Look with a stick at speed 1: heights of the game's picture per second.
const STICK_LOOK: f64 = 1.5;
/// Look with the mouse at speed 1: pixels per mouse step on a picture 1080 pixels high.
const MOUSE_LOOK: f64 = 1.0;
/// The looking finger lifts when nothing moved for so long.
const LOOK_IDLE_MS: u64 = 200;
/// Most times the looking finger starts again for one movement; the rest of a wild jerk is dropped.
const MAX_RESTARTS: usize = 4;

/// One notch of the wheel presses its button for this long, with a pause before the next one.
const NOTCH_MS: u64 = 50;
const NOTCH_PAUSE_MS: u64 = 40;
const MAX_NOTCHES: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Down,
    Move,
    Up,
}

/// One change of one finger, in pixels of the game's display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Touch {
    pub finger: u8,
    pub action: Action,
    pub x: i32,
    pub y: i32,
}

/// "padState" from the phone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct Pad {
    #[serde(rename = "b")]
    pub buttons: u32,
    pub lt: u8,
    pub rt: u8,
    pub lx: i16,
    pub ly: i16,
    pub rx: i16,
    pub ry: i16,
}

/// What of a controller has a hysteresis: once pressed, it is let go a little later.
#[derive(Debug, Clone, Copy, Default)]
struct Pressed {
    lt: bool,
    rt: bool,
    left: bool,
    right: bool,
}

type Vector = (f64, f64);

struct Spot {
    kind: Kind,
    /// Centre and radius as in the map.
    at: (f64, f64, f64),
    pad: Option<PadName>,
    /// Button: its key. Stick: up, left, down, right.
    keys: Vec<Option<Code>>,
    /// Where its finger is.
    finger: Option<(i32, i32)>,
}

struct Notch {
    code: Code,
    down: bool,
    until: u64,
    more: u8,
}

pub struct Machine {
    size: (u32, u32),
    speed: f64,
    spots: Vec<Spot>,
    pad: Pad,
    pressed: Pressed,
    held: HashSet<Code>,
    notches: Vec<Notch>,
    /// Exact position of each looking finger; the whole pixels are in its spot.
    look_at: Vec<Vector>,
    looked: u64,
    ticked: u64,
}

fn spots(map: &GameMap) -> Vec<Spot> {
    let spot = |c: &Control| Spot {
        kind: c.kind,
        at: (c.x, c.y, c.r),
        pad: c.pad,
        keys: c.keys.iter().map(|k| keys::code(k)).collect(),
        finger: None,
    };
    map.controls.iter().map(spot).collect()
}

fn stick(x: i16, y: i16) -> Vector {
    // Up is positive on a controller and negative on a screen.
    ((x as f64 / 32767.0).max(-1.0), -(y as f64 / 32767.0).max(-1.0))
}

fn length((x, y): Vector) -> f64 {
    x.hypot(y)
}

/// The movement outside the rest zone, stretched to 0..1.
fn without_rest(v: Vector, rest: f64) -> Vector {
    let l = length(v);
    if l <= rest {
        return (0.0, 0.0);
    }
    let f = ((l - rest) / (1.0 - rest)).min(1.0) / l;
    (v.0 * f, v.1 * f)
}

fn to_circle(v: Vector) -> Vector {
    let l = length(v);
    if l > 1.0 { (v.0 / l, v.1 / l) } else { v }
}

impl Machine {
    pub fn new(map: &GameMap, size: (u32, u32)) -> Self {
        let spots = spots(map);
        Self {
            size,
            speed: map.look.speed,
            look_at: vec![(0.0, 0.0); spots.len()],
            spots,
            pad: Pad::default(),
            pressed: Pressed::default(),
            held: HashSet::new(),
            notches: Vec::new(),
            looked: 0,
            ticked: 0,
        }
    }

    // ---------- input ----------

    pub fn set_pad(&mut self, pad: Pad) -> Vec<Touch> {
        let trigger = |was: bool, v: u8| v >= if was { TRIGGER_OFF } else { TRIGGER_ON };
        let moved = |was: bool, v: Vector, rest: f64| length(v) > if was { rest * REST_AGAIN } else { rest };
        self.pressed = Pressed {
            lt: trigger(self.pressed.lt, pad.lt),
            rt: trigger(self.pressed.rt, pad.rt),
            left: moved(self.pressed.left, stick(pad.lx, pad.ly), LEFT_REST),
            right: moved(self.pressed.right, stick(pad.rx, pad.ry), RIGHT_REST),
        };
        self.pad = pad;
        self.update()
    }

    pub fn key(&mut self, code: Code, down: bool) -> Vec<Touch> {
        if down {
            self.held.insert(code);
        } else {
            self.held.remove(&code);
        }
        self.update()
    }

    /// One notch of the mouse wheel.
    pub fn wheel(&mut self, code: Code, now: u64) -> Vec<Touch> {
        if let Some(n) = self.notches.iter_mut().find(|n| n.code == code) {
            n.more = (n.more + 1).min(MAX_NOTCHES);
            return Vec::new();
        }
        self.notches.push(Notch { code, down: true, until: now + NOTCH_MS, more: 0 });
        self.key(code, true)
    }

    /// The mouse moved by so many steps.
    pub fn mouse(&mut self, dx: i32, dy: i32, now: u64) -> Vec<Touch> {
        let mut out = Vec::new();
        if let Some(i) = self.spots.iter().position(|s| s.kind == Kind::Look) {
            let f = self.speed * MOUSE_LOOK * self.size.1 as f64 / 1080.0;
            self.look(i, (dx as f64 * f, dy as f64 * f), now, &mut out);
        }
        out
    }

    /// True while [`Machine::tick`] has something to do.
    pub fn wants_ticks(&self) -> bool {
        !self.notches.is_empty()
            || self.spots.iter().any(|s| s.kind == Kind::Look && (s.finger.is_some() || self.pad_moves(s.pad)))
    }

    /// Time passed: looking with a stick, letting go of the wheel, lifting an idle looking finger.
    pub fn tick(&mut self, now: u64) -> Vec<Touch> {
        let seconds = now.saturating_sub(self.ticked).min(50) as f64 / 1000.0;
        self.ticked = now;
        for n in self.notches.iter_mut().filter(|n| now >= n.until) {
            if n.down {
                self.held.remove(&n.code);
                (n.down, n.until) = (false, now + NOTCH_PAUSE_MS);
            } else if n.more > 0 {
                self.held.insert(n.code);
                (n.down, n.until, n.more) = (true, now + NOTCH_MS, n.more - 1);
            } else {
                n.until = 0;
            }
        }
        self.notches.retain(|n| n.until > 0);

        let mut out = self.update();
        for i in 0..self.spots.len() {
            if self.spots[i].kind != Kind::Look {
                continue;
            }
            if self.pad_moves(self.spots[i].pad) {
                let v = self.pad_stick(self.spots[i].pad);
                // Small movements aim finely, a full one turns fast.
                let f = length(v) * self.speed * STICK_LOOK * self.size.1 as f64 * seconds;
                self.look(i, (v.0 * f, v.1 * f), now, &mut out);
            } else if now.saturating_sub(self.looked) >= LOOK_IDLE_MS {
                self.lift(i, &mut out);
            }
        }
        out
    }

    // ---------- changes ----------

    /// The game turned or its window got another shape. What is held is pressed again.
    pub fn set_size(&mut self, size: (u32, u32)) -> Vec<Touch> {
        if size == self.size {
            return Vec::new();
        }
        let mut out = self.lift_all();
        self.size = size;
        out.extend(self.update());
        out
    }

    /// Lifts everything and starts afresh with other controls.
    pub fn set_map(&mut self, map: &GameMap) -> Vec<Touch> {
        let out = self.release_all();
        *self = Self::new(map, self.size);
        out
    }

    /// Keyboard and mouse are gone; a controller keeps its fingers.
    pub fn release_keys(&mut self) -> Vec<Touch> {
        self.held.clear();
        self.notches.clear();
        let mut out = self.update();
        for i in 0..self.spots.len() {
            if self.spots[i].kind == Kind::Look && !self.pad_moves(self.spots[i].pad) {
                self.lift(i, &mut out);
            }
        }
        out
    }

    /// The controller is gone.
    pub fn release_pad(&mut self) -> Vec<Touch> {
        let mut out = self.set_pad(Pad::default());
        for i in 0..self.spots.len() {
            if self.spots[i].kind == Kind::Look {
                self.lift(i, &mut out);
            }
        }
        out
    }

    /// Lifts every finger and forgets everything that is held.
    pub fn release_all(&mut self) -> Vec<Touch> {
        self.held.clear();
        self.notches.clear();
        self.pad = Pad::default();
        self.pressed = Pressed::default();
        self.lift_all()
    }

    // ---------- fingers ----------

    fn pad_button(&self, pad: PadName) -> bool {
        let bit = match pad {
            PadName::Lt => return self.pressed.lt,
            PadName::Rt => return self.pressed.rt,
            PadName::Up => 0x1,
            PadName::Down => 0x2,
            PadName::Left => 0x4,
            PadName::Right => 0x8,
            PadName::Start => 0x10,
            PadName::Back => 0x20,
            PadName::L3 => 0x40,
            PadName::R3 => 0x80,
            PadName::Lb => 0x100,
            PadName::Rb => 0x200,
            PadName::A => 0x1000,
            PadName::B => 0x2000,
            PadName::X => 0x4000,
            PadName::Y => 0x8000,
            PadName::LeftStick | PadName::RightStick | PadName::Dpad => return false,
        };
        self.pad.buttons & bit != 0
    }

    fn pad_moves(&self, pad: Option<PadName>) -> bool {
        match pad {
            Some(PadName::LeftStick) => self.pressed.left,
            Some(PadName::RightStick) => self.pressed.right,
            Some(PadName::Dpad) => self.pad.buttons & 0xF != 0,
            _ => false,
        }
    }

    fn pad_stick(&self, pad: Option<PadName>) -> Vector {
        match pad {
            Some(PadName::LeftStick) => without_rest(stick(self.pad.lx, self.pad.ly), LEFT_REST),
            Some(PadName::RightStick) => without_rest(stick(self.pad.rx, self.pad.ry), RIGHT_REST),
            Some(PadName::Dpad) => {
                let on = |p| self.pad_button(p) as i32 as f64;
                to_circle((on(PadName::Right) - on(PadName::Left), on(PadName::Down) - on(PadName::Up)))
            }
            _ => (0.0, 0.0),
        }
    }

    fn holds(&self, key: Option<&Option<Code>>) -> bool {
        key.copied().flatten().is_some_and(|k| self.held.contains(&k))
    }

    fn centre(&self, i: usize) -> Vector {
        let (x, y, _) = self.spots[i].at;
        (x * self.size.0 as f64, y * self.size.1 as f64)
    }

    fn pixel(&self, (x, y): Vector) -> (i32, i32) {
        let inside = |v: f64, size: u32| (v.round() as i32).clamp(0, size.max(1) as i32 - 1);
        (inside(x, self.size.0), inside(y, self.size.1))
    }

    /// Where the finger of a button or stick should be now.
    fn wanted(&self, i: usize) -> Option<Vector> {
        let s = &self.spots[i];
        let (cx, cy) = self.centre(i);
        if s.kind == Kind::Button {
            let on = s.pad.is_some_and(|p| self.pad_button(p)) || self.holds(s.keys.first());
            return on.then_some((cx, cy));
        }
        let (dx, dy) = if self.pad_moves(s.pad) {
            self.pad_stick(s.pad)
        } else {
            let on = |n: usize| self.holds(s.keys.get(n)) as i32 as f64;
            if !(0..4).any(|n| self.holds(s.keys.get(n))) {
                return None;
            }
            to_circle((on(3) - on(1), on(2) - on(0)))
        };
        let r = s.at.2 * self.size.1 as f64;
        Some((cx + dx * r, cy + dy * r))
    }

    /// Makes the fingers of all buttons and sticks what they should be.
    fn update(&mut self) -> Vec<Touch> {
        let mut out = Vec::new();
        let wanted: Vec<Option<Vector>> =
            (0..self.spots.len()).map(|i| if self.spots[i].kind == Kind::Look { None } else { self.wanted(i) }).collect();
        // Lifting first makes room for new fingers.
        for (i, w) in wanted.iter().enumerate() {
            if w.is_none() && self.spots[i].kind != Kind::Look {
                self.lift(i, &mut out);
            }
        }
        for (i, w) in wanted.into_iter().enumerate() {
            let Some(to) = w else { continue };
            // A stick is dragged from its centre: many games put it where the finger lands.
            if self.spots[i].finger.is_some() || self.press(i, &mut out) {
                self.drag(i, to, &mut out);
            }
        }
        out
    }

    /// Puts the finger on the centre. False when there are too many fingers already.
    fn press(&mut self, i: usize, out: &mut Vec<Touch>) -> bool {
        if self.spots.iter().filter(|s| s.finger.is_some()).count() >= MAX_FINGERS {
            return false;
        }
        let centre = self.centre(i);
        let (x, y) = self.pixel(centre);
        self.look_at[i] = centre;
        self.spots[i].finger = Some((x, y));
        out.push(Touch { finger: i as u8, action: Action::Down, x, y });
        true
    }

    fn drag(&mut self, i: usize, to: Vector, out: &mut Vec<Touch>) {
        let (x, y) = self.pixel(to);
        if self.spots[i].finger.is_some_and(|at| at != (x, y)) {
            self.spots[i].finger = Some((x, y));
            out.push(Touch { finger: i as u8, action: Action::Move, x, y });
        }
    }

    fn lift(&mut self, i: usize, out: &mut Vec<Touch>) {
        if let Some((x, y)) = self.spots[i].finger.take() {
            out.push(Touch { finger: i as u8, action: Action::Up, x, y });
        }
    }

    fn lift_all(&mut self) -> Vec<Touch> {
        let mut out = Vec::new();
        for i in 0..self.spots.len() {
            self.lift(i, &mut out);
        }
        out
    }

    /// How far a looking finger gets from its centre: `r`, but not over the edge of the screen.
    fn reach(&self, i: usize) -> f64 {
        let (cx, cy) = self.centre(i);
        let (w, h) = (self.size.0 as f64 - 1.0, self.size.1 as f64 - 1.0);
        (self.spots[i].at.2 * self.size.1 as f64).min(cx).min(cy).min(w - cx).min(h - cy).max(16.0)
    }

    /// Drags the looking finger on. At the edge of its area it lifts and starts again in the centre.
    fn look(&mut self, i: usize, by: Vector, now: u64, out: &mut Vec<Touch>) {
        if by == (0.0, 0.0) {
            return;
        }
        self.looked = now;
        let (centre, reach) = (self.centre(i), self.reach(i));
        let mut left = by;
        for _ in 0..=MAX_RESTARTS {
            if self.spots[i].finger.is_none() && !self.press(i, out) {
                return;
            }
            let from = (self.look_at[i].0 - centre.0, self.look_at[i].1 - centre.1);
            let to = (from.0 + left.0, from.1 + left.1);
            let part = if length(to) <= reach { 1.0 } else { until_edge(from, left, reach) };
            let at = (centre.0 + from.0 + left.0 * part, centre.1 + from.1 + left.1 * part);
            self.look_at[i] = at;
            self.drag(i, at, out);
            if part >= 1.0 {
                return;
            }
            self.lift(i, out);
            left = (left.0 * (1.0 - part), left.1 * (1.0 - part));
        }
    }
}

/// Part (0..1) of the way `by`, starting inside the circle at `from`, that is inside the circle.
fn until_edge(from: Vector, by: Vector, radius: f64) -> f64 {
    let a = by.0 * by.0 + by.1 * by.1;
    let b = from.0 * by.0 + from.1 * by.1;
    let c = from.0 * from.0 + from.1 * from.1 - radius * radius;
    ((-b + (b * b - a * c).max(0.0).sqrt()) / a).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use Action::*;

    const SIZE: (u32, u32) = (2000, 1000);
    const STICK: u8 = 0;
    const LOOK: u8 = 1;
    const FIRE: u8 = 2;
    const JUMP: u8 = 3;
    const DPAD: u8 = 4;

    fn map() -> GameMap {
        let map: GameMap = serde_json::from_value(json!({"version":1,"look":{"speed":1.0},"controls":[
            {"id":"c1","kind":"stick","x":0.2,"y":0.7,"r":0.2,"pad":"leftStick","keys":["KeyW","KeyA","KeyS","KeyD"]},
            {"id":"c2","kind":"look","x":0.6,"y":0.5,"r":0.2,"pad":"rightStick","keys":[]},
            {"id":"c3","kind":"button","x":0.9,"y":0.6,"r":0.08,"pad":"rt","keys":["Mouse0"]},
            {"id":"c4","kind":"button","x":0.8,"y":0.8,"r":0.08,"pad":"a","keys":["Space"]},
            {"id":"c5","kind":"stick","x":0.1,"y":0.3,"r":0.1,"pad":"dpad","keys":["","","",""]},
            {"id":"c6","kind":"button","x":0.5,"y":0.1,"r":0.05,"pad":null,"keys":["WheelUp"]}]}))
        .unwrap();
        map.checked().unwrap()
    }

    fn code(name: &str) -> Code {
        keys::code(name).unwrap()
    }

    fn t(finger: u8, action: Action, x: i32, y: i32) -> Touch {
        Touch { finger, action, x, y }
    }

    /// The phone's side: fails on anything Android would not understand.
    #[derive(Default)]
    struct Phone(std::collections::HashMap<u8, (i32, i32)>);

    impl Phone {
        fn feel(&mut self, touches: &[Touch], size: (u32, u32)) {
            for t in touches {
                match t.action {
                    Down => assert!(self.0.insert(t.finger, (t.x, t.y)).is_none(), "{t:?} is down already"),
                    Move => assert_ne!(self.0.insert(t.finger, (t.x, t.y)).expect("moved without touching"), (t.x, t.y)),
                    Up => drop(self.0.remove(&t.finger).expect("lifted without touching")),
                }
                assert!(self.0.len() <= MAX_FINGERS);
                if t.action != Up {
                    assert!((0..size.0 as i32).contains(&t.x) && (0..size.1 as i32).contains(&t.y), "{t:?}");
                }
            }
        }
    }

    #[test]
    fn a_button_is_a_finger_that_stays_while_it_is_held() {
        let mut m = Machine::new(&map(), SIZE);
        assert_eq!(m.key(code("Space"), true), [t(JUMP, Down, 1600, 800)]);
        assert_eq!(m.key(code("Space"), true), [], "a key that repeats");
        assert_eq!(m.set_pad(Pad { buttons: 0x1000, ..Pad::default() }), []);
        assert_eq!(m.key(code("Space"), false), [], "the controller still holds it");
        assert_eq!(m.set_pad(Pad::default()), [t(JUMP, Up, 1600, 800)]);
        assert_eq!(m.key(code("KeyZ"), true), [], "not in the map");
    }

    #[test]
    fn keys_drag_a_stick_from_its_centre() {
        let mut m = Machine::new(&map(), SIZE);
        assert_eq!(m.key(code("KeyW"), true), [t(STICK, Down, 400, 700), t(STICK, Move, 400, 500)]);
        // Diagonal: the same distance from the centre.
        assert_eq!(m.key(code("KeyD"), true), [t(STICK, Move, 541, 559)]);
        assert_eq!(m.key(code("KeyW"), false), [t(STICK, Move, 600, 700)]);
        // Opposite keys cancel each other out, the finger stays.
        assert_eq!(m.key(code("KeyA"), true), [t(STICK, Move, 400, 700)]);
        assert_eq!(m.key(code("KeyA"), false), [t(STICK, Move, 600, 700)]);
        assert_eq!(m.key(code("KeyD"), false), [t(STICK, Up, 600, 700)]);
    }

    #[test]
    fn a_controller_stick_moves_all_the_way_and_rests() {
        let mut m = Machine::new(&map(), SIZE);
        let left = |lx, ly| Pad { lx, ly, ..Pad::default() };
        assert_eq!(m.set_pad(left(5000, 5000)), [], "inside the rest zone");
        assert_eq!(m.set_pad(left(0, 32767)), [t(STICK, Down, 400, 700), t(STICK, Move, 400, 500)]);
        assert_eq!(m.set_pad(left(-32768, 0)), [t(STICK, Move, 200, 700)]);
        // A little less than the rest zone: centre, but not let go yet.
        assert_eq!(m.set_pad(left(7000, 0)), [t(STICK, Move, 400, 700)]);
        assert_eq!(m.set_pad(left(3000, 0)), [t(STICK, Up, 400, 700)]);
        assert_eq!(m.set_pad(left(7000, 0)), []);
    }

    #[test]
    fn triggers_and_the_dpad() {
        let mut m = Machine::new(&map(), SIZE);
        assert_eq!(m.set_pad(Pad { rt: 30, ..Pad::default() }), []);
        assert_eq!(m.set_pad(Pad { rt: 60, ..Pad::default() }), [t(FIRE, Down, 1800, 600)]);
        assert_eq!(m.set_pad(Pad { rt: 30, ..Pad::default() }), []);
        assert_eq!(m.set_pad(Pad { rt: 10, ..Pad::default() }), [t(FIRE, Up, 1800, 600)]);
        assert_eq!(m.set_pad(Pad { buttons: 0x8, ..Pad::default() }), [t(DPAD, Down, 200, 300), t(DPAD, Move, 300, 300)]);
        assert_eq!(m.set_pad(Pad { buttons: 0x9, ..Pad::default() }), [t(DPAD, Move, 271, 229)]);
        assert_eq!(m.set_pad(Pad::default()), [t(DPAD, Up, 271, 229)]);
    }

    #[test]
    fn the_mouse_drags_the_looking_finger_and_starts_again_at_the_edge() {
        let mut m = Machine::new(&map(), (2160, 1080));
        assert_eq!(m.mouse(100, 0, 0), [t(LOOK, Down, 1296, 540), t(LOOK, Move, 1396, 540)]);
        // The area ends at 216: lift there, go on from the centre with what is left.
        assert_eq!(
            m.mouse(150, 0, 5),
            [t(LOOK, Move, 1512, 540), t(LOOK, Up, 1512, 540), t(LOOK, Down, 1296, 540), t(LOOK, Move, 1330, 540)]
        );
        assert_eq!(m.tick(100), [], "still looking around");
        assert_eq!(m.tick(205), [t(LOOK, Up, 1330, 540)]);
        assert!(!m.wants_ticks());
        // A wild jerk does not send hundreds of touches.
        assert!(m.mouse(1_000_000, 3, 300).len() <= 3 * (MAX_RESTARTS + 1));
    }

    #[test]
    fn slow_mouse_movements_add_up() {
        let mut slow = map();
        slow.look.speed = 0.25;
        let mut m = Machine::new(&slow, (2160, 1080));
        m.mouse(1, 0, 0);
        m.mouse(1, 0, 1);
        m.mouse(1, 0, 2);
        m.mouse(1, 0, 3);
        assert_eq!(m.release_keys(), [t(LOOK, Up, 1297, 540)]);
    }

    #[test]
    fn a_controller_stick_looks_as_long_as_it_is_held() {
        let mut m = Machine::new(&map(), SIZE);
        m.tick(1000);
        assert_eq!(m.set_pad(Pad { rx: 32767, ..Pad::default() }), []);
        assert!(m.wants_ticks());
        assert_eq!(m.tick(1010), [t(LOOK, Down, 1200, 500), t(LOOK, Move, 1215, 500)]);
        assert_eq!(m.tick(1020), [t(LOOK, Move, 1230, 500)]);
        m.set_pad(Pad::default());
        assert_eq!(m.tick(1030), []);
        assert_eq!(m.tick(1300), [t(LOOK, Up, 1230, 500)]);
    }

    #[test]
    fn a_wheel_notch_is_a_short_press() {
        let mut m = Machine::new(&map(), SIZE);
        let up = code("WheelUp");
        assert_eq!(m.wheel(up, 0), [t(5, Down, 1000, 100)]);
        assert_eq!(m.wheel(up, 10), []);
        assert_eq!(m.tick(30), []);
        assert_eq!(m.tick(50), [t(5, Up, 1000, 100)]);
        assert_eq!(m.tick(90), [t(5, Down, 1000, 100)], "the second notch");
        assert_eq!(m.tick(140), [t(5, Up, 1000, 100)]);
        assert_eq!(m.tick(180), []);
        assert!(!m.wants_ticks());
    }

    #[test]
    fn everything_is_lifted_when_the_input_goes_away() {
        let all_down = |m: &mut Machine| {
            m.key(code("KeyW"), true);
            m.key(code("Mouse0"), true);
            m.mouse(30, 0, 0);
            m.set_pad(Pad { buttons: 0x1008, ..Pad::default() });
        };
        let lifted = |touches: Vec<Touch>| {
            assert!(touches.iter().all(|t| t.action == Up), "{touches:?}");
            touches.into_iter().map(|t| t.finger).collect::<Vec<_>>()
        };
        let mut m = Machine::new(&map(), SIZE);
        all_down(&mut m);
        let mut all = lifted(m.release_all());
        all.sort();
        assert_eq!(all, [STICK, LOOK, FIRE, JUMP, DPAD]);
        assert_eq!(m.release_all(), []);
        assert_eq!(m.tick(10_000), []);

        all_down(&mut m);
        assert_eq!(lifted(m.set_map(&map())).len(), 5);
        assert_eq!(m.set_pad(Pad::default()), []);

        all_down(&mut m);
        assert_eq!(lifted(m.release_keys()), [STICK, FIRE, LOOK]);
        assert_eq!(lifted(m.release_pad()), [JUMP, DPAD]);
    }

    #[test]
    fn a_turned_game_is_touched_again_at_the_new_place() {
        let mut m = Machine::new(&map(), SIZE);
        m.key(code("Space"), true);
        assert_eq!(m.set_size(SIZE), []);
        assert_eq!(m.set_size((1000, 2000)), [t(JUMP, Up, 1600, 800), t(JUMP, Down, 800, 1600)]);
        assert_eq!(m.key(code("Space"), false), [t(JUMP, Up, 800, 1600)]);
    }

    #[test]
    fn never_more_than_ten_fingers() {
        let mut many = map();
        let names = ["KeyA", "KeyB", "KeyC", "KeyD", "KeyE", "KeyF", "KeyG", "KeyH", "KeyI", "KeyJ", "KeyK", "KeyL"];
        many.controls = names
            .iter()
            .enumerate()
            .map(|(i, k)| Control { id: format!("c{i}"), keys: vec![k.to_string()], pad: None, ..many.controls[3].clone() })
            .collect();
        let mut m = Machine::new(&many, SIZE);
        let down: usize = names.iter().map(|k| m.key(code(k), true).len()).sum();
        assert_eq!(down, MAX_FINGERS);
        // The next one in line gets the finger that is free now.
        assert_eq!(m.key(code("KeyA"), false), [t(0, Up, 1600, 800), t(10, Down, 1600, 800)]);
        assert_eq!(m.release_all().len(), MAX_FINGERS);
    }

    /// Random input of all kinds: the phone never sees nonsense, and no finger is left at the end.
    #[test]
    fn no_finger_is_ever_stuck() {
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        let mut random = move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        let names = ["KeyW", "KeyA", "KeyS", "KeyD", "Space", "Mouse0", "KeyQ"];
        for round in 0..300 {
            let mut m = Machine::new(&map(), SIZE);
            let (mut phone, mut size, mut now) = (Phone::default(), SIZE, 0);
            for _ in 0..200 {
                now += random(40);
                let old = size;
                let touches = match random(24) {
                    0..=7 => m.key(code(names[random(7) as usize]), random(2) == 0),
                    8..=11 => m.mouse(random(900) as i32 - 450, random(900) as i32 - 450, now),
                    12..=14 => m.set_pad(Pad {
                        buttons: random(0x10000) as u32,
                        lt: random(256) as u8,
                        rt: random(256) as u8,
                        lx: random(65536) as u16 as i16,
                        ly: random(65536) as u16 as i16,
                        rx: random(65536) as u16 as i16,
                        ry: random(65536) as u16 as i16,
                    }),
                    15..=17 => m.tick(now),
                    18 => m.wheel(keys::WHEEL_UP, now),
                    19 => m.release_keys(),
                    20 => m.release_pad(),
                    21 => m.set_map(&map()),
                    22 => {
                        size = (size.1, size.0);
                        m.set_size(size)
                    }
                    _ => m.release_all(),
                };
                phone.feel(&touches, (old.0.max(size.0), old.1.max(size.1)));
            }
            let end = match round % 3 {
                0 => m.release_all(),
                1 => m.set_map(&map()),
                _ => [m.release_keys(), m.release_pad()].concat(),
            };
            phone.feel(&end, SIZE);
            assert!(phone.0.is_empty(), "round {round}: {:?}", phone.0);
        }
    }
}
