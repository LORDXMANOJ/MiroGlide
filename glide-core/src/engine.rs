//! Glide engine: ties session + hooks + watchdog together. Owns every thread and tears them
//! all down (releasing input first) on `stop()` or drop.

use crate::capture::{CaptureControl, ReleaseReason};
use crate::clipboard::ClipboardFollower;
use crate::edge::{EdgeDetector, GlideSettings, PhonePointer};
use crate::hooks::{HookRunner, InputEvent};
use crate::overlay::OverlayClient;
use crate::protocol::{self, POINTER_ID_MOUSE};
use crate::session::GlideSession;
use crate::GlideError;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Events the worker received while captured: [raw deltas, keys, buttons/wheel].
#[derive(Default)]
pub struct GlideStats {
    pub raw_deltas: AtomicU64,
    pub keys: AtomicU64,
    pub buttons: AtomicU64,
}

/// Live re-sync: a background thread reads the real phone pointer (via `dumpsys input`) while
/// the user is on the phone and corrects the estimate. Without it, Android's pointer
/// acceleration on fast flicks makes the estimate drift and push-back becomes unreliable.
#[derive(Default)]
struct ResyncState {
    /// Bumped on every entry; readings from an older entry are discarded.
    epoch: u64,
    active: bool,
    /// Phone px sent since entry (worker-maintained).
    cum: (f32, f32),
    /// (epoch, actual x, actual y, cum.x at read start, cum.y at read start)
    pending: Option<(u64, f32, f32, f32, f32)>,
}

const RESYNC_EVERY: Duration = Duration::from_millis(200);

const STALL_LIMIT: Duration = Duration::from_secs(2);
const DEVICE_CHECK_EVERY: Duration = Duration::from_secs(2);

/// How the phone cursor is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorMode {
    /// Our own cursor drawn by the companion app; exact positions, rotation-aware.
    Overlay,
    /// Android's own mouse pointer via a virtual HID mouse (fallback; estimated position).
    AndroidPointer,
}

pub struct GlideEngine {
    pub control: Arc<CaptureControl>,
    session: Arc<GlideSession>,
    hooks: Option<HookRunner>,
    stop_flag: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    events: Arc<Mutex<Vec<String>>>,
    pub stats: Arc<GlideStats>,
    /// Phone pixels per HID count in use (from settings, calibration, or the default).
    pub px_per_count: f32,
    /// True if this start measured the phone (callers should cache `px_per_count`).
    pub calibrated_now: bool,
    pub cursor_mode: CursorMode,
    overlay: Option<Arc<OverlayClient>>,
}

impl GlideEngine {
    pub fn start(
        adb: &Path,
        serial: &str,
        server_jar: &Path,
        dry_run: bool,
        settings: GlideSettings,
    ) -> Result<Self, GlideError> {
        let session = Arc::new(GlideSession::start(adb, serial, server_jar)?);
        // Prefer our own cursor (companion app). Fall back to Android's pointer otherwise.
        let mut notes = Vec::new();
        let overlay = if OverlayClient::is_installed(adb, serial) {
            match OverlayClient::start(adb, serial) {
                Ok(o) if o.overlay_allowed() == Some(false) => {
                    notes.push("companion app lacks 'display over other apps'; using Android's pointer".to_string());
                    None
                }
                Ok(o) => Some(Arc::new(o)),
                Err(e) => {
                    notes.push(format!("companion cursor unavailable ({e}); using Android's pointer"));
                    None
                }
            }
        } else {
            notes.push("companion app not installed; using Android's pointer".to_string());
            None
        };
        let cursor_mode = if overlay.is_some() { CursorMode::Overlay } else { CursorMode::AndroidPointer };
        // Calibrate (Android-pointer mode only) before any hook exists, so the user's input is
        // never involved. The overlay cursor is exact and needs no calibration.
        let (px_per_count, calibrated_now) = match (cursor_mode, settings.px_per_count) {
            (CursorMode::Overlay, _) => (crate::calibrate::DEFAULT_PX_PER_COUNT, false),
            (_, Some(v)) => (v, false),
            (_, None) => match crate::calibrate::calibrate(&session, adb, serial) {
                Some(v) => (v, true),
                None => (crate::calibrate::DEFAULT_PX_PER_COUNT, false),
            },
        };
        let control = Arc::new(CaptureControl::new(dry_run));
        let (hooks, rx) = HookRunner::start(control.clone(), settings).map_err(GlideError::ProcessFailed)?;
        let stop_flag = Arc::new(AtomicBool::new(false));
        if cursor_mode == CursorMode::Overlay {
            notes.push("using the MirrorForge cursor (exact position, rotation-aware)".to_string());
        } else {
            notes.push(format!(
                "pointer scale {px_per_count:.2} px/count ({})",
                if calibrated_now { "measured now" } else if settings.px_per_count.is_some() { "remembered" } else { "default: phone could not be measured" }
            ));
        }
        let events = Arc::new(Mutex::new(notes));
        let stats = Arc::new(GlideStats::default());

        let phone = phone_size(adb, serial).unwrap_or((1080, 2400));
        let resync = Arc::new(Mutex::new(ResyncState::default()));
        let worker = {
            let (c, s, f, ev) = (control.clone(), session.clone(), stop_flag.clone(), events.clone());
            let st = stats.clone();
            let rs = resync.clone();
            let ov = overlay.clone();
            std::thread::Builder::new()
                .name("glide-worker".into())
                .spawn(move || match ov {
                    Some(ov) => overlay_worker_loop(c, s, ov, rx, f, ev, settings, st),
                    None => worker_loop(c, s, rx, f, ev, settings, phone, st, px_per_count, rs),
                })
                .map_err(|e| GlideError::ProcessFailed(e.to_string()))?
        };
        let watchdog = {
            let (c, s, f, ev) = (control.clone(), session.clone(), stop_flag.clone(), events.clone());
            let adb = Some(adb.to_path_buf());
            let serial = serial.to_string();
            let ov = overlay.clone();
            std::thread::Builder::new()
                .name("glide-watchdog".into())
                .spawn(move || watchdog_loop(c, s, ov, adb, serial, f, ev))
                .map_err(|e| GlideError::ProcessFailed(e.to_string()))?
        };

        Ok(Self {
            control,
            session,
            hooks: Some(hooks),
            stop_flag: stop_flag.clone(),
            threads: vec![worker, watchdog, {
                let (f, ev, rs) = (stop_flag.clone(), events.clone(), resync.clone());
                let (adb, serial) = (adb.to_path_buf(), serial.to_string());
                std::thread::Builder::new()
                    .name("glide-resync".into())
                    .spawn(move || resync_loop(adb, serial, rs, f, ev))
                    .map_err(|e| GlideError::ProcessFailed(e.to_string()))?
            }],
            events: events.clone(),
            stats,
            px_per_count,
            calibrated_now,
            cursor_mode,
            overlay,
        })
    }

    pub fn capture(&self) {
        self.control.capture();
    }

    pub fn release(&self, reason: ReleaseReason) -> bool {
        self.control.release(reason)
    }

    /// The companion-app cursor, when `cursor_mode` is `Overlay`.
    pub fn overlay(&self) -> Option<&Arc<OverlayClient>> {
        self.overlay.as_ref()
    }

    pub fn session(&self) -> &Arc<GlideSession> {
        &self.session
    }

    /// Human-readable log of releases and safety events (for the UI / tests).
    pub fn drain_events(&self) -> Vec<String> {
        std::mem::take(&mut *self.events.lock().unwrap())
    }

    pub fn stop(&mut self) {
        self.control.release(ReleaseReason::Shutdown);
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(mut h) = self.hooks.take() {
            h.stop();
        }
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        self.session.release_all();
    }
}

impl Drop for GlideEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

fn log(events: &Mutex<Vec<String>>, msg: String) {
    events.lock().unwrap().push(msg);
}

/// Cursor entered the phone: send the PC clipboard along (worker thread; quick).
fn clipboard_on_enter(clip: &mut Option<ClipboardFollower>, session: &GlideSession, events: &Mutex<Vec<String>>) {
    if let Some(m) = clip.as_mut().and_then(|c| c.on_enter(session)) {
        log(events, m);
    }
}

/// Cursor came back: bring the phone clipboard along (worker thread; waits <= 300 ms).
fn clipboard_on_return(
    clip: &mut Option<ClipboardFollower>,
    control: &CaptureControl,
    session: &GlideSession,
    stop: &AtomicBool,
    events: &Mutex<Vec<String>>,
) {
    let Some(c) = clip.as_mut() else { return };
    if stop.load(Ordering::SeqCst) || !crate::clipboard::pull_on_release(control.last_release()) {
        return;
    }
    if let Some(m) = c.on_return(session) {
        log(events, m);
    }
}

fn worker_loop(
    control: Arc<CaptureControl>,
    session: Arc<GlideSession>,
    rx: Receiver<InputEvent>,
    stop: Arc<AtomicBool>,
    events: Arc<Mutex<Vec<String>>>,
    settings: GlideSettings,
    phone: (u32, u32),
    stats: Arc<GlideStats>,
    ppc: f32,
    resync: Arc<Mutex<ResyncState>>,
) {
    let mut was_captured = false;
    let mut pointer: Option<PhonePointer> = None;
    let (mut fx, mut fy) = (0.0f32, 0.0f32); // sub-count remainders
    let detector = EdgeDetector::from_settings(&settings, crate::hooks::virtual_screen());
    let mut clip = settings.sync_clipboard.then(ClipboardFollower::default);
    while !stop.load(Ordering::SeqCst) {
        control.beat();
        let captured = control.is_captured();
        if was_captured && !captured {
            // Any release path => make sure nothing stays pressed on the phone.
            session.release_all();
            log(&events, format!("released ({:?}); phone input cleared", control.last_release()));
            clipboard_on_return(&mut clip, &control, &session, &stop, &events);
        }
        was_captured = captured;
        if !captured {
            resync.lock().unwrap().active = false;
        }
        if let Some(p) = pointer.as_mut() {
            let mut st = resync.lock().unwrap();
            if let Some((ep, ax, ay, c0x, c0y)) = st.pending.take() {
                if ep == st.epoch {
                    // Actual position at read time + what we've sent since then.
                    let (ex, ey) = (ax + st.cum.0 - c0x, ay + st.cum.1 - c0y);
                    let (ox, oy) = p.position();
                    if std::env::var_os("GLIDE_DEBUG").is_some() || (ex - ox).abs() + (ey - oy).abs() > 30.0 {
                        log(&events, format!("re-sync: estimate ({ox:.0},{oy:.0}) -> real ({ex:.0},{ey:.0})"));
                    }
                    p.resync(ex, ey);
                }
            }
        }

        match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(InputEvent::Emergency) => {
                session.release_all();
                log(&events, "EMERGENCY hotkey: released".into());
            }
            Ok(_) if !control.is_captured() => {} // stale event after release: drop it
            Ok(InputEvent::Key { vk, down }) => {
                stats.keys.fetch_add(1, Ordering::Relaxed);
                let _ = session.key(vk, down);
            }
            Ok(InputEvent::Button { button, down }) => {
                stats.buttons.fetch_add(1, Ordering::Relaxed);
                let _ = session.mouse_button(button, down);
            }
            Ok(InputEvent::Wheel { v, h }) => {
                let _ = session.mouse_wheel(v, h);
            }
            Ok(InputEvent::Entered { along, edge }) => {
                // Slam to the top-left corner, then move to the intended entry point.
                let (w, h) = phone;
                let _ = session.mouse_move(-4000, -4000);
                // Let Android's pointer-velocity filter settle after the fast slam.
                std::thread::sleep(Duration::from_millis(250));
                let mut p = PhonePointer::enter(edge, along, w, h, settings.overshoot_px);
                p = p.with_exits_for(&settings);
                let (px, py) = p.position();
                let _ = session.mouse_move_paced((px / ppc) as i32, (py / ppc) as i32);
                log(&events, format!("entered phone at along={along:.2}, est=({px:.0},{py:.0})"));
                pointer = Some(p);
                fx = 0.0;
                fy = 0.0;
                let mut st = resync.lock().unwrap();
                st.epoch += 1;
                st.active = true;
                st.cum = (0.0, 0.0);
                st.pending = None;
                drop(st);
                clipboard_on_enter(&mut clip, &session, &events);
            }
            Ok(InputEvent::RawDelta { dx, dy }) => {
                stats.raw_deltas.fetch_add(1, Ordering::Relaxed);
                // speed = phone px per PC count; convert to HID counts.
                fx += dx as f32 * settings.speed / ppc;
                fy += dy as f32 * settings.speed / ppc;
                let (ix, iy) = (fx as i32, fy as i32);
                fx -= ix as f32;
                fy -= iy as f32;
                if ix != 0 || iy != 0 {
                    let _ = session.mouse_move_fine(ix, iy);
                    let mut st = resync.lock().unwrap();
                    st.cum.0 += ix as f32 * ppc;
                    st.cum.1 += iy as f32 * ppc;
                }
                if let Some(p) = pointer.as_mut() {
                    let before = p.position();
                    if p.apply(ix as f32 * ppc, iy as f32 * ppc) {
                        let along = p.along();
                        control.release(ReleaseReason::UserRequested);
                        let pc_edge = settings.return_edge_for(p.exit_edge());
                        let (x, y) = detector.return_position_on(pc_edge, along);
                        crate::hooks::set_cursor_pos(x, y);
                        log(&events, format!(
                            "pushed back past edge (est {:.0},{:.0}; raw delta {dx},{dy}): returned to PC at ({x},{y})",
                            before.0, before.1
                        ));
                        pointer = None;
                        resync.lock().unwrap().active = false;
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// Phone px per PC mouse count so the cursor feels about as fast on the phone as on the PC
/// (scaled by the two screens' pixel densities), times the user's speed setting.
fn overlay_gain(overlay: &OverlayClient, speed: f32) -> f32 {
    let phone_dpi = overlay.screen().map(|s| s.dpi).unwrap_or(420) as f32;
    let pc_dpi = crate::hooks::system_dpi() as f32;
    (phone_dpi / pc_dpi).clamp(1.0, 4.0) * speed
}

/// Worker for the overlay cursor: the PC owns the exact cursor position; the phone draws it and
/// scrcpy injects hover/clicks/scroll at that same position.
#[allow(clippy::too_many_arguments)]
fn overlay_worker_loop(
    control: Arc<CaptureControl>,
    session: Arc<GlideSession>,
    overlay: Arc<OverlayClient>,
    rx: Receiver<InputEvent>,
    stop: Arc<AtomicBool>,
    events: Arc<Mutex<Vec<String>>>,
    settings: GlideSettings,
    stats: Arc<GlideStats>,
) {
    let mut was_captured = false;
    let mut cursor: Option<PhonePointer> = None;
    let mut buttons: u32 = 0;
    let mut pending: Option<InputEvent> = None;
    let gain = overlay_gain(&overlay, settings.speed);
    let detector = EdgeDetector::from_settings(&settings, crate::hooks::virtual_screen());
    // While a button is held, small hand wobble must not move the cursor: Android cancels a
    // long-press once the finger moves more than ~8dp. Movement is buffered until it clearly
    // becomes a drag (DRAG_START PC counts), then applied all at once.
    const DRAG_START: i32 = 10;
    let mut held_move = (0i32, 0i32);
    let mut dragging = false;
    let mut clip = settings.sync_clipboard.then(ClipboardFollower::default);

    // Inject a mouse event at the cursor's exact position.
    let inject = |p: &PhonePointer, action: u8, action_button: u32, buttons: u32| {
        let (x, y) = p.position();
        let (w, h) = p.size();
        let pressure = if buttons != 0 { 1.0 } else { 0.0 };
        let _ = session.send_msg(&protocol::inject_touch(
            action, POINTER_ID_MOUSE, x as i32, y as i32, w as u16, h as u16, pressure, action_button, buttons,
        ));
    };

    while !stop.load(Ordering::SeqCst) {
        control.beat();
        let captured = control.is_captured();
        if was_captured && !captured {
            // Any release path: lift held buttons at the cursor, clear keys, hide the cursor.
            if let Some(p) = cursor.as_ref() {
                if buttons != 0 {
                    inject(p, protocol::ACTION_UP, buttons, 0);
                }
            }
            buttons = 0;
            session.release_all();
            let _ = overlay.hide();
            cursor = None;
            log(&events, format!("released ({:?}); phone input cleared", control.last_release()));
            clipboard_on_return(&mut clip, &control, &session, &stop, &events);
        }
        was_captured = captured;
        // Follow rotation / resizes live.
        if let (Some(p), Some(s)) = (cursor.as_mut(), overlay.screen()) {
            p.set_size(s.width, s.height);
        }

        let ev = match pending.take() {
            Some(ev) => Ok(ev),
            None => rx.recv_timeout(Duration::from_millis(150)),
        };
        match ev {
            Ok(InputEvent::Emergency) => {
                session.release_all();
                log(&events, "EMERGENCY hotkey: released".into());
            }
            Ok(_) if !control.is_captured() => {} // stale event after release: drop it
            Ok(InputEvent::Key { vk, down }) => {
                stats.keys.fetch_add(1, Ordering::Relaxed);
                let _ = session.key(vk, down);
            }
            Ok(InputEvent::Entered { along, edge }) => {
                let Some(s) = overlay.screen() else { continue };
                let mut p = PhonePointer::enter(edge, along, s.width, s.height, settings.overshoot_px);
                p = p.with_exits_for(&settings);
                let (x, y) = p.position();
                let _ = overlay.move_to(x as i32, y as i32);
                let _ = overlay.show();
                inject(&p, protocol::ACTION_HOVER_MOVE, 0, 0);
                log(&events, format!("entered phone at ({x:.0},{y:.0}) on a {}x{} screen", s.width, s.height));
                cursor = Some(p);
                clipboard_on_enter(&mut clip, &session, &events);
            }
            Ok(InputEvent::RawDelta { dx, dy }) => {
                stats.raw_deltas.fetch_add(1, Ordering::Relaxed);
                // Coalesce everything already queued: one cursor update per batch.
                let (mut tx, mut ty) = (dx, dy);
                loop {
                    match rx.try_recv() {
                        Ok(InputEvent::RawDelta { dx, dy }) => {
                            stats.raw_deltas.fetch_add(1, Ordering::Relaxed);
                            tx += dx;
                            ty += dy;
                        }
                        Ok(other) => {
                            pending = Some(other);
                            break;
                        }
                        Err(_) => break,
                    }
                }
                let Some(p) = cursor.as_mut() else { continue };
                if buttons != 0 {
                    // Holding a button: ignore wobble until it's clearly a drag, and never leave
                    // the phone mid-press (a long-press near the edge must not jump to the PC).
                    if !dragging {
                        held_move.0 += tx;
                        held_move.1 += ty;
                        if held_move.0.abs().max(held_move.1.abs()) < DRAG_START {
                            continue;
                        }
                        dragging = true;
                        (tx, ty) = held_move;
                    }
                    p.move_within(tx as f32 * gain, ty as f32 * gain);
                    let (x, y) = p.position();
                    let _ = overlay.move_to(x as i32, y as i32);
                    inject(p, protocol::ACTION_MOVE, 0, buttons);
                } else if p.apply(tx as f32 * gain, ty as f32 * gain) {
                    let along = p.along();
                    control.release(ReleaseReason::UserRequested);
                    // Come back at the PC edge facing the phone edge we left through.
                    let pc_edge = settings.return_edge_for(p.exit_edge());
                    let (x, y) = detector.return_position_on(pc_edge, along);
                    crate::hooks::set_cursor_pos(x, y);
                    log(&events, format!("left the phone at its {:?} edge: back to the PC at ({x},{y})", p.exit_edge()));
                } else {
                    let (x, y) = p.position();
                    let _ = overlay.move_to(x as i32, y as i32);
                    let action = if buttons != 0 { protocol::ACTION_MOVE } else { protocol::ACTION_HOVER_MOVE };
                    inject(p, action, 0, buttons);
                }
            }
            Ok(InputEvent::Button { button, down }) => {
                stats.buttons.fetch_add(1, Ordering::Relaxed);
                // HID button bits and Android button bits use the same layout.
                let b = button as u32;
                let Some(p) = cursor.as_ref() else { continue };
                if down {
                    if buttons == 0 {
                        held_move = (0, 0);
                        dragging = false;
                    }
                    buttons |= b;
                    inject(p, protocol::ACTION_DOWN, b, buttons);
                } else {
                    buttons &= !b;
                    inject(p, protocol::ACTION_UP, b, buttons);
                    if buttons == 0 {
                        // Wobble that was held back during a press is dropped, not replayed:
                        // the cursor stays where the click happened.
                        held_move = (0, 0);
                        dragging = false;
                    }
                }
            }
            Ok(InputEvent::Wheel { v, h }) => {
                stats.buttons.fetch_add(1, Ordering::Relaxed);
                let Some(p) = cursor.as_ref() else { continue };
                let (x, y) = p.position();
                let (w, hh) = p.size();
                let _ = session.send_msg(&protocol::inject_scroll(
                    x as i32, y as i32, w as u16, hh as u16, h as f32, v as f32, buttons,
                ));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    let _ = overlay.hide();
}

fn resync_loop(
    adb: std::path::PathBuf,
    serial: String,
    resync: Arc<Mutex<ResyncState>>,
    stop: Arc<AtomicBool>,
    events: Arc<Mutex<Vec<String>>>,
) {
    let mut failures = 0;
    while !stop.load(Ordering::SeqCst) {
        let (epoch, active, c0) = {
            let st = resync.lock().unwrap();
            (st.epoch, st.active, st.cum)
        };
        if !active {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        }
        match crate::calibrate::pointer_position(&adb, &serial) {
            Some((ax, ay)) => {
                failures = 0;
                let mut st = resync.lock().unwrap();
                if st.epoch == epoch && st.active {
                    st.pending = Some((epoch, ax, ay, c0.0, c0.1));
                }
            }
            None => {
                failures += 1;
                if failures == 5 {
                    log(&events, "live re-sync unavailable on this phone; using the estimate only".into());
                    return;
                }
            }
        }
        std::thread::sleep(RESYNC_EVERY);
    }
}

fn watchdog_loop(
    control: Arc<CaptureControl>,
    session: Arc<GlideSession>,
    overlay: Option<Arc<OverlayClient>>,
    adb: Option<std::path::PathBuf>,
    serial: String,
    stop: Arc<AtomicBool>,
    events: Arc<Mutex<Vec<String>>>,
) {
    let mut device_present = true;
    let mut last_check = Instant::now() - DEVICE_CHECK_EVERY;
    while !stop.load(Ordering::SeqCst) {
        if last_check.elapsed() >= DEVICE_CHECK_EVERY {
            last_check = Instant::now();
            if let Some(adb) = &adb {
                device_present = device_is_online(adb, &serial);
            }
        }
        let alive = session.is_alive() && overlay.as_ref().map_or(true, |o| o.is_alive());
        if let Some(r) = control.watchdog_tick(alive, device_present, STALL_LIMIT) {
            log(&events, format!("WATCHDOG released input: {r:?}"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn device_is_online(adb: &Path, serial: &str) -> bool {
    let mut c = std::process::Command::new(adb);
    c.args(["-s", serial, "get-state"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(crate::CREATE_NO_WINDOW);
    }
    match c.output() {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim() == "device",
        Err(_) => true, // can't tell: don't false-release because adb couldn't spawn
    }
}

/// Physical screen size from `adb shell wm size` ("Physical size: 1272x2800").
fn phone_size(adb: &Path, serial: &str) -> Option<(u32, u32)> {
    let mut c = std::process::Command::new(adb);
    c.args(["-s", serial, "shell", "wm", "size"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(crate::CREATE_NO_WINDOW);
    }
    let out = String::from_utf8_lossy(&c.output().ok()?.stdout).to_string();
    let line = out.lines().filter(|l| l.contains('x')).last()?;
    let dims = line.split(':').nth(1)?.trim();
    let (w, h) = dims.split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}
