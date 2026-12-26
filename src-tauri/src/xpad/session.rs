//! One controller session: what the phone last said, and what the game gets because of it.
//! The game gets a neutral controller whenever the phone can't be trusted to still hold something.

use super::pad::{Pad, PadError, PadState};
use std::time::{Duration, Instant};

/// The phone only sends changes, so a held stick is silent. After this it is asked for a sign of life…
const ASK_AFTER: Duration = Duration::from_millis(1000);
/// …and after this without any answer everything is let go.
const LET_GO_AFTER: Duration = Duration::from_millis(2500);

#[derive(Default)]
pub struct Session {
    pad: Option<Box<dyn Pad>>,
    /// The phone shows the controller.
    open: bool,
    /// What the phone holds.
    held: PadState,
    /// What the game sees.
    sent: PadState,
    heard: Option<Instant>,
    /// No sign of life: `held` doesn't count until there is one.
    silent: bool,
}

impl Session {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn is_plugged_in(&self) -> bool {
        self.pad.is_some()
    }

    /// The phone opened its controller. It starts with nothing pressed.
    pub fn open(&mut self, now: Instant) -> Result<(), PadError> {
        self.open = true;
        self.held = PadState::NEUTRAL;
        self.heard = Some(now);
        self.silent = false;
        self.pass_on()
    }

    /// The phone closed its controller, or the connection dropped (a phone that comes back opens it
    /// again). It stays plugged in, so the game doesn't stop with "controller disconnected".
    pub fn close(&mut self) -> Result<(), PadError> {
        self.open = false;
        self.held = PadState::NEUTRAL;
        self.pass_on()
    }

    pub fn state(&mut self, held: PadState, now: Instant) -> Result<(), PadError> {
        self.held = held;
        self.sign_of_life(now)
    }

    /// Any message from the phone. Messages arrive in order, so what was held before still is.
    pub fn sign_of_life(&mut self, now: Instant) -> Result<(), PadError> {
        self.heard = Some(now);
        self.silent = false;
        self.pass_on()
    }

    /// Call it often. `Ok(true)`: ask the phone for a sign of life.
    pub fn tick(&mut self, now: Instant) -> Result<bool, PadError> {
        if !self.open || self.held == PadState::NEUTRAL {
            return Ok(false);
        }
        let quiet = self.heard.map_or(Duration::MAX, |t| now.saturating_duration_since(t));
        self.silent = quiet >= LET_GO_AFTER;
        self.pass_on()?;
        Ok(quiet >= ASK_AFTER)
    }

    /// The virtual controller is ready.
    pub fn plug_in(&mut self, pad: Box<dyn Pad>) -> Result<(), PadError> {
        self.pad = Some(pad);
        self.sent = PadState::NEUTRAL;
        self.pass_on()
    }

    /// Ends the session. Drop the pad without holding a lock: unplugging takes a moment.
    #[must_use]
    pub fn end(&mut self) -> Option<Box<dyn Pad>> {
        let pad = self.pad.take();
        *self = Self::default();
        pad
    }

    fn pass_on(&mut self) -> Result<(), PadError> {
        let state = if self.open && !self.silent { self.held } else { PadState::NEUTRAL };
        if let Some(pad) = self.pad.as_mut().filter(|_| state != self.sent) {
            pad.update(&state)?;
            self.sent = state;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::pad::OnRumble;
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Default, Clone)]
    struct Fake(Arc<Mutex<Vec<PadState>>>);

    impl Pad for Fake {
        fn connect(&mut self, _: OnRumble) -> Result<(), PadError> {
            Ok(())
        }
        fn update(&mut self, state: &PadState) -> Result<(), PadError> {
            self.0.lock().unwrap().push(*state);
            Ok(())
        }
        fn disconnect(&mut self) {}
    }

    const A: PadState = PadState { buttons: 0x1000, ..PadState::NEUTRAL };

    fn playing(t: Instant) -> (Session, Fake) {
        let (mut s, pad) = (Session::default(), Fake::default());
        s.open(t).unwrap();
        s.plug_in(Box::new(pad.clone())).unwrap();
        s.state(A, t).unwrap();
        (s, pad)
    }

    fn seen(pad: &Fake) -> Vec<PadState> {
        pad.0.lock().unwrap().clone()
    }

    #[test]
    fn only_changes_reach_the_game() {
        let t = Instant::now();
        let (mut s, pad) = playing(t);
        s.state(A, t).unwrap();
        s.sign_of_life(t).unwrap();
        assert_eq!(seen(&pad), [A]);
    }

    #[test]
    fn what_was_pressed_while_plugging_in_is_not_lost() {
        let (mut s, pad) = (Session::default(), Fake::default());
        s.open(Instant::now()).unwrap();
        s.state(A, Instant::now()).unwrap();
        s.plug_in(Box::new(pad.clone())).unwrap();
        assert_eq!(seen(&pad), [A]);
    }

    #[test]
    fn closing_the_phones_screen_lets_go_but_stays_plugged_in() {
        let t = Instant::now();
        let (mut s, pad) = playing(t);
        s.close().unwrap();
        assert_eq!(seen(&pad), [A, PadState::NEUTRAL]);
        assert!(s.is_plugged_in() && !s.is_open());
        s.state(A, t).unwrap(); // a late message
        assert_eq!(seen(&pad).len(), 2);
    }

    #[test]
    fn a_dropped_connection_lets_go_and_goes_on_afterwards() {
        let t = Instant::now();
        let (mut s, pad) = playing(t);
        s.close().unwrap();
        s.sign_of_life(t).unwrap(); // the new connection's hello presses nothing
        s.open(t).unwrap();
        assert_eq!(seen(&pad), [A, PadState::NEUTRAL]);
        s.state(A, t).unwrap();
        assert_eq!(seen(&pad).last(), Some(&A));
    }

    #[test]
    fn a_silent_phone_is_asked_and_then_everything_is_let_go() {
        let t = Instant::now();
        let (mut s, pad) = playing(t);
        let after = |ms| t + Duration::from_millis(ms);
        assert_eq!(s.tick(after(500)), Ok(false));
        assert_eq!(s.tick(after(1100)), Ok(true));
        assert_eq!(seen(&pad), [A]); // still held
        assert_eq!(s.tick(after(2600)), Ok(true));
        assert_eq!(seen(&pad), [A, PadState::NEUTRAL]);
        s.sign_of_life(after(2700)).unwrap(); // a late answer: it is held after all
        assert_eq!(seen(&pad), [A, PadState::NEUTRAL, A]);
    }

    #[test]
    fn a_stick_held_for_long_stays_held_while_the_phone_answers() {
        let t = Instant::now();
        let (mut s, pad) = playing(t);
        for second in 1..60 {
            let now = t + Duration::from_secs(second);
            assert_eq!(s.tick(now), Ok(true));
            s.sign_of_life(now).unwrap();
        }
        assert_eq!(seen(&pad), [A]);
    }

    #[test]
    fn nothing_pressed_needs_no_questions() {
        let t = Instant::now();
        let (mut s, _) = playing(t);
        s.state(PadState::NEUTRAL, t).unwrap();
        assert_eq!(s.tick(t + Duration::from_secs(60)), Ok(false));
    }

    #[test]
    fn ending_starts_from_zero() {
        let (mut s, _) = playing(Instant::now());
        assert!(s.end().is_some());
        assert!(!s.is_open() && !s.is_plugged_in());
        assert!(s.end().is_none());
    }
}
