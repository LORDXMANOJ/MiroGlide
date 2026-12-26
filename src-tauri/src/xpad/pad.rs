//! What the phone sends, what a game gets, and what a virtual controller has to be able to do.

use serde_json::Value;
use std::fmt;

/// The buttons an Xbox 360 controller has (bit 0x800 is unused).
const BUTTONS: i64 = 0xF7FF;

/// One moment of the controller, in XInput's own units: up and right are positive.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PadState {
    pub buttons: u16,
    pub left_trigger: u8,
    pub right_trigger: u8,
    pub left: (i16, i16),
    pub right: (i16, i16),
}

impl PadState {
    /// Nothing pressed, sticks in the middle.
    pub const NEUTRAL: Self = Self { buttons: 0, left_trigger: 0, right_trigger: 0, left: (0, 0), right: (0, 0) };

    /// A "padState" message. `None` if it has no buttons field, so isn't one.
    pub fn parse(m: &Value) -> Option<Self> {
        let trigger = |key: &str| m[key].as_i64().unwrap_or_default().clamp(0, 255) as u8;
        let axis = |key: &str| m[key].as_i64().unwrap_or_default().clamp(i16::MIN.into(), i16::MAX.into()) as i16;
        Some(Self {
            buttons: (m["b"].as_i64()? & BUTTONS) as u16,
            left_trigger: trigger("lt"),
            right_trigger: trigger("rt"),
            left: (axis("lx"), axis("ly")),
            right: (axis("rx"), axis("ry")),
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rumble {
    pub strong: u8,
    pub weak: u8,
}

/// Called on the pad's own thread each time the game sets the motors.
pub type OnRumble = Box<dyn Fn(Rumble) + Send>;

/// A virtual controller that games see. Dropping it unplugs it.
pub trait Pad: Send {
    /// Plugs it in. May take a few seconds.
    fn connect(&mut self, on_rumble: OnRumble) -> Result<(), PadError>;
    fn update(&mut self, state: &PadState) -> Result<(), PadError>;
    /// Unplugs it and waits until `on_rumble` is no longer used.
    fn disconnect(&mut self);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadError {
    /// The driver isn't there or isn't running.
    NoDriver,
    /// Windows doesn't let us use the driver.
    NoAccess,
    /// The driver speaks another version.
    WrongVersion,
    /// No free place for one more controller.
    Full,
    /// Windows error code.
    Failed(u32),
}

impl fmt::Display for PadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDriver => f.write_str("The controller driver isn't running. Restart your PC and try again."),
            Self::NoAccess => f.write_str("Windows didn't let MiroGlide use the controller driver. Restart your PC and try again."),
            Self::WrongVersion => f.write_str("The controller driver on this PC is a different version. Install version 1.22.0."),
            Self::Full => f.write_str("Too many controllers are connected. Turn one off and try again."),
            Self::Failed(code) => write!(f, "The controller stopped working. Open it again on your phone. (Windows error {code})"),
        }
    }
}

/// Lets rumble through to the phone only when it changes, and only while the phone shows the controller.
#[derive(Debug, Default)]
pub struct RumbleGate {
    open: bool,
    wanted: Rumble,
    sent: Rumble,
}

impl RumbleGate {
    /// The game set the motors. Returns what to send.
    pub fn set(&mut self, rumble: Rumble) -> Option<Rumble> {
        self.wanted = rumble;
        self.change()
    }

    pub fn open(&mut self, open: bool) -> Option<Rumble> {
        self.open = open;
        self.change()
    }

    /// The phone is out of reach. It stops its motor by itself, and opens the controller again
    /// when it is back.
    pub fn link_lost(&mut self) {
        self.open = false;
        self.sent = Rumble::default();
    }

    /// The controller was unplugged: no game holds the motors any more.
    pub fn unplugged(&mut self) -> Option<Rumble> {
        self.wanted = Rumble::default();
        self.open(false)
    }

    fn change(&mut self) -> Option<Rumble> {
        let now = if self.open { self.wanted } else { Rumble::default() };
        (now != self.sent).then(|| {
            self.sent = now;
            now
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_a_state_message() {
        let m = json!({"type":"padState","b":0x1001,"lt":255,"rt":3,"lx":-32768,"ly":32767,"rx":5,"ry":-6});
        assert_eq!(
            PadState::parse(&m),
            Some(PadState { buttons: 0x1001, left_trigger: 255, right_trigger: 3, left: (-32768, 32767), right: (5, -6) })
        );
        assert_eq!(PadState::parse(&json!({"b":0})), Some(PadState::NEUTRAL));
        assert_eq!(PadState::parse(&json!({"lt":255})), None);
    }

    #[test]
    fn values_out_of_range_stay_in_range() {
        let m = json!({"b":0xF_FFFF,"lt":900,"rt":-4,"lx":-99999,"ly":99999});
        let s = PadState::parse(&m).unwrap();
        assert_eq!((s.buttons, s.left_trigger, s.right_trigger, s.left), (0xF7FF, 255, 0, (i16::MIN, i16::MAX)));
    }

    #[test]
    fn rumble_is_sent_only_when_it_changes_and_the_phone_shows_the_controller() {
        let on = Rumble { strong: 200, weak: 10 };
        let off = Rumble::default();
        let mut g = RumbleGate::default();
        assert_eq!(g.set(on), None); // phone's screen is closed
        assert_eq!(g.open(true), Some(on));
        assert_eq!(g.set(on), None);
        assert_eq!(g.set(off), Some(off));
        assert_eq!(g.set(off), None);
        assert_eq!(g.set(on), Some(on));
        assert_eq!(g.open(false), Some(off));
        assert_eq!(g.open(true), Some(on));
        assert_eq!(g.unplugged(), Some(off));
        assert_eq!(g.open(true), None); // the old game's rumble is forgotten
    }

    #[test]
    fn after_a_lost_link_the_phone_hears_of_the_rumble_again() {
        let on = Rumble { strong: 1, weak: 1 };
        let mut g = RumbleGate::default();
        g.open(true);
        g.set(on);
        g.link_lost();
        assert_eq!(g.set(on), None);
        assert_eq!(g.open(true), Some(on));
    }
}
