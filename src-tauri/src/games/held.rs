//! Whether what the phone controller holds still counts. The phone only sends changes, so a stick
//! that is held says nothing; when the Wi-Fi is gone it is just as quiet. After a moment the phone
//! is asked for a sign of life, and without an answer everything is let go. Pure.

use super::touch::Pad;
use std::time::{Duration, Instant};

const ASK_AFTER: Duration = Duration::from_millis(1000);
const ASK_EVERY: Duration = Duration::from_millis(500);
const LET_GO_AFTER: Duration = Duration::from_millis(2500);

pub struct Held {
    pad: Pad,
    heard: Instant,
    asked: Instant,
    /// Let go, although the phone never said so.
    silent: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Do {
    Nothing,
    Ask,
    LetGo,
}

impl Held {
    pub fn new(now: Instant) -> Self {
        Self { pad: Pad::default(), heard: now, asked: now, silent: false }
    }

    pub fn state(&mut self, pad: Pad, now: Instant) {
        (self.pad, self.heard, self.silent) = (pad, now, false);
    }

    pub fn pad(&self) -> Pad {
        if self.silent { Pad::default() } else { self.pad }
    }

    /// Any message from the phone. They arrive in order, so what was held still is: returns it when
    /// it was let go meanwhile.
    pub fn sign_of_life(&mut self, now: Instant) -> Option<Pad> {
        self.heard = now;
        std::mem::take(&mut self.silent).then_some(self.pad)
    }

    /// Call it often.
    pub fn check(&mut self, now: Instant) -> Do {
        let quiet = now.saturating_duration_since(self.heard);
        if self.pad == Pad::default() || quiet < ASK_AFTER {
            return Do::Nothing;
        }
        if quiet >= LET_GO_AFTER && !self.silent {
            self.silent = true;
            return Do::LetGo;
        }
        if now.saturating_duration_since(self.asked) < ASK_EVERY {
            return Do::Nothing;
        }
        self.asked = now;
        Do::Ask
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phone_that_says_nothing_any_more_lets_go() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let stick = Pad { lx: 32767, ..Pad::default() };
        let mut h = Held::new(start);
        assert_eq!(h.check(at(60_000)), Do::Nothing, "nothing is held");

        h.state(stick, at(100_000));
        assert_eq!(h.check(at(100_900)), Do::Nothing);
        assert_eq!(h.check(at(101_000)), Do::Ask);
        assert_eq!(h.check(at(101_100)), Do::Nothing);
        assert_eq!(h.sign_of_life(at(101_200)), None, "still held, nothing changed");
        assert_eq!(h.check(at(102_100)), Do::Nothing);
        assert_eq!(h.check(at(102_200)), Do::Ask);
        assert_eq!(h.check(at(103_700)), Do::LetGo);
        assert_eq!(h.check(at(103_750)), Do::Ask, "it may come back");
        assert_eq!(h.sign_of_life(at(104_000)), Some(stick));
        assert_eq!(h.sign_of_life(at(104_100)), None);
    }
}
