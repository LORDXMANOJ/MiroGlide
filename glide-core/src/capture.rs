//! Capture state machine + safety logic. Pure and cross-platform so every release path is
//! unit-tested. The Windows hook layer only *reads* `should_swallow()`; anything that can
//! release (emergency hotkey, dead socket, stalled worker, shutdown) just calls `release()`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseReason {
    /// Ctrl+Alt+Esc.
    Emergency,
    /// User toggled glide off / pushed back across the return edge.
    UserRequested,
    /// Socket to the phone died.
    SessionDied,
    /// adb no longer lists the device (unplugged).
    DeviceGone,
    /// The forwarding worker stopped making progress (hung write, etc.).
    WorkerStalled,
    /// App or session is shutting down.
    Shutdown,
}

pub struct CaptureControl {
    captured: AtomicBool,
    dry_run: AtomicBool,
    last_beat_ms: AtomicU64,
    epoch: Instant,
    last_release: Mutex<Option<ReleaseReason>>,
    swallow_injected: AtomicBool,
}

impl CaptureControl {
    pub fn new(dry_run: bool) -> Self {
        Self {
            captured: AtomicBool::new(false),
            dry_run: AtomicBool::new(dry_run),
            last_beat_ms: AtomicU64::new(0),
            epoch: Instant::now(),
            last_release: Mutex::new(None),
            swallow_injected: AtomicBool::new(false),
        }
    }

    /// TEST ONLY: treat injected (SendInput) events like real ones, so automated tests can
    /// exercise the swallow path. Never enabled by the app.
    pub fn set_swallow_injected_for_tests(&self, on: bool) {
        self.swallow_injected.store(on, Ordering::SeqCst);
    }

    pub fn swallows_injected(&self) -> bool {
        self.swallow_injected.load(Ordering::SeqCst)
    }

    pub fn is_dry_run(&self) -> bool {
        self.dry_run.load(Ordering::SeqCst)
    }

    pub fn is_captured(&self) -> bool {
        self.captured.load(Ordering::SeqCst)
    }

    /// The only question the input hooks ask. Dry-run never swallows.
    pub fn should_swallow(&self) -> bool {
        self.is_captured() && !self.is_dry_run()
    }

    /// Enter captured mode. Resets the heartbeat so a stale value can't trigger a false stall.
    pub fn capture(&self) {
        self.beat();
        *self.last_release.lock().unwrap() = None;
        self.captured.store(true, Ordering::SeqCst);
    }

    /// Leave captured mode. Returns true if we were captured. Safe to call from any thread.
    pub fn release(&self, reason: ReleaseReason) -> bool {
        // Hold the lock across the flip so anyone who sees `captured == false` and then asks
        // `last_release()` gets this reason, not the stale one.
        let mut last = self.last_release.lock().unwrap();
        let was = self.captured.swap(false, Ordering::SeqCst);
        if was {
            *last = Some(reason);
        }
        was
    }

    pub fn last_release(&self) -> Option<ReleaseReason> {
        *self.last_release.lock().unwrap()
    }

    /// Worker heartbeat.
    pub fn beat(&self) {
        let ms = self.epoch.elapsed().as_millis() as u64;
        self.last_beat_ms.store(ms, Ordering::SeqCst);
    }

    pub fn stalled_for(&self) -> Duration {
        let now = self.epoch.elapsed().as_millis() as u64;
        Duration::from_millis(now.saturating_sub(self.last_beat_ms.load(Ordering::SeqCst)))
    }

    /// One watchdog tick. `session_alive` / `device_present` come from the caller.
    /// Releases (if captured) when any safety condition is violated; returns the reason.
    pub fn watchdog_tick(
        &self,
        session_alive: bool,
        device_present: bool,
        stall_limit: Duration,
    ) -> Option<ReleaseReason> {
        if !self.is_captured() {
            return None;
        }
        let reason = if !device_present {
            ReleaseReason::DeviceGone
        } else if !session_alive {
            ReleaseReason::SessionDied
        } else if self.stalled_for() > stall_limit {
            ReleaseReason::WorkerStalled
        } else {
            return None;
        };
        self.release(reason).then_some(reason)
    }
}

impl Drop for CaptureControl {
    fn drop(&mut self) {
        self.captured.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    Emergency,
}

/// Tracks modifier state from the raw key stream and detects Ctrl+Alt+Esc.
/// Fed *before* any swallow decision, from the keyboard hook.
#[derive(Default)]
pub struct HotkeyTracker {
    ctrl: bool,
    alt: bool,
}

impl HotkeyTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, vk: u32, down: bool) -> Option<HotkeyAction> {
        match vk {
            0x11 | 0xA2 | 0xA3 => self.ctrl = down,
            0x12 | 0xA4 | 0xA5 => self.alt = down,
            0x1B if down && self.ctrl && self.alt => return Some(HotkeyAction::Emergency),
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_run_never_swallows() {
        let c = CaptureControl::new(true);
        c.capture();
        assert!(c.is_captured());
        assert!(!c.should_swallow());
    }

    #[test]
    fn live_swallows_only_while_captured() {
        let c = CaptureControl::new(false);
        assert!(!c.should_swallow());
        c.capture();
        assert!(c.should_swallow());
        assert!(c.release(ReleaseReason::UserRequested));
        assert!(!c.should_swallow());
        assert!(!c.release(ReleaseReason::Shutdown), "second release is a no-op");
        assert_eq!(c.last_release(), Some(ReleaseReason::UserRequested));
    }

    #[test]
    fn hotkey_ctrl_alt_esc() {
        let mut t = HotkeyTracker::new();
        assert_eq!(t.feed(0x1B, true), None, "Esc alone");
        t.feed(0xA2, true);
        assert_eq!(t.feed(0x1B, true), None, "Ctrl+Esc");
        t.feed(0xA4, true);
        assert_eq!(t.feed(0x1B, true), Some(HotkeyAction::Emergency));
        t.feed(0xA4, false);
        assert_eq!(t.feed(0x1B, true), None, "Alt released");
    }

    #[test]
    fn watchdog_releases_on_each_failure() {
        let lim = Duration::from_millis(100);
        for (alive, present, want) in [
            (false, true, ReleaseReason::SessionDied),
            (true, false, ReleaseReason::DeviceGone),
            (false, false, ReleaseReason::DeviceGone),
        ] {
            let c = CaptureControl::new(false);
            c.capture();
            assert_eq!(c.watchdog_tick(alive, present, lim), Some(want));
            assert!(!c.should_swallow());
        }
    }

    #[test]
    fn watchdog_healthy_does_nothing_and_idle_is_ignored() {
        let c = CaptureControl::new(false);
        assert_eq!(c.watchdog_tick(false, false, Duration::ZERO), None, "not captured");
        c.capture();
        assert_eq!(c.watchdog_tick(true, true, Duration::from_secs(2)), None);
        assert!(c.is_captured());
    }

    #[test]
    fn watchdog_detects_stalled_worker() {
        let c = CaptureControl::new(false);
        c.capture();
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(
            c.watchdog_tick(true, true, Duration::from_millis(30)),
            Some(ReleaseReason::WorkerStalled)
        );
        // heartbeats keep it alive
        c.capture();
        c.beat();
        assert_eq!(c.watchdog_tick(true, true, Duration::from_millis(500)), None);
    }

    #[test]
    fn drop_clears_capture() {
        let c = CaptureControl::new(false);
        c.capture();
        drop(c); // must not panic; flag is gone with the object
    }
}
