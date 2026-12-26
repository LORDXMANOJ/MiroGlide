//! One scrcpy start at a time.
//!
//! Every scrcpy copies its server to the same file on the phone, and the server deletes that file
//! shortly after it started. Two starts at once break each other: the app window failed with
//! "Server connection failed" when the keep-awake helper started beside it.
//! Take a turn before starting scrcpy; [`Turn::started`] once its server runs.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A turn ends by itself after this, whatever happened to its scrcpy.
const LONGEST: Duration = Duration::from_secs(12);
/// From "the server runs" until it has deleted its file.
const SETTLE: Duration = Duration::from_millis(1500);

static FREE_AT: Mutex<Option<(u64, Instant)>> = Mutex::new(None);

/// Dropped without [`Turn::started`]: scrcpy is gone already, the next one may start.
pub struct Turn {
    number: u64,
    over: bool,
}

fn try_turn(slot: &Mutex<Option<(u64, Instant)>>, now: Instant) -> Option<u64> {
    let mut slot = slot.lock().unwrap_or_else(|p| p.into_inner());
    let last = match *slot {
        Some((_, free_at)) if now < free_at => return None,
        Some((number, _)) => number,
        None => 0,
    };
    *slot = Some((last + 1, now + LONGEST));
    Some(last + 1)
}

/// Only the turn that is still running may change when the next one starts.
fn end(slot: &Mutex<Option<(u64, Instant)>>, number: u64, free_at: Instant) {
    let mut slot = slot.lock().unwrap_or_else(|p| p.into_inner());
    if let Some((current, at)) = slot.as_mut() {
        if *current == number {
            *at = free_at;
        }
    }
}

pub async fn turn() -> Turn {
    loop {
        if let Some(number) = try_turn(&FREE_AT, Instant::now()) {
            return Turn { number, over: false };
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

impl Turn {
    pub fn started(self) {
        self.started_in(Duration::ZERO);
    }

    /// For a scrcpy whose output nobody reads: its server runs after about `wait`.
    pub fn started_in(mut self, wait: Duration) {
        self.over = true;
        end(&FREE_AT, self.number, Instant::now() + wait + SETTLE);
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        if !self.over {
            end(&FREE_AT, self.number, Instant::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_start_waits_for_the_first() {
        let slot = Mutex::new(None);
        let now = Instant::now();
        let first = try_turn(&slot, now).unwrap();
        assert!(try_turn(&slot, now + Duration::from_secs(1)).is_none());
        end(&slot, first, now + Duration::from_secs(2));
        assert!(try_turn(&slot, now + Duration::from_millis(1900)).is_none());
        let second = try_turn(&slot, now + Duration::from_secs(2)).unwrap();
        // A late word from the first must not cut the second short.
        end(&slot, first, now);
        assert!(try_turn(&slot, now + Duration::from_secs(3)).is_none());
        end(&slot, second, now + Duration::from_secs(3));
        assert!(try_turn(&slot, now + Duration::from_secs(3)).is_some());
    }

    #[test]
    fn a_lost_start_does_not_block_forever() {
        let slot = Mutex::new(None);
        let now = Instant::now();
        try_turn(&slot, now).unwrap();
        assert!(try_turn(&slot, now + LONGEST).is_some());
    }
}
