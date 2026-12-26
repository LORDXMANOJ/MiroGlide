//! Keyboard and mouse for a game, only while its window is in front and the mapping is on.
//!
//! Own low-level hooks on an own thread, so that Glide's hooks (`glide-core/src/hooks.rs`) stay as
//! they are:
//! * Only keys and buttons of the game's map are kept from the window; everything else passes.
//! * While Glide has the mouse and keyboard on the phone, everything passes.
//! * Made-up input (from other programs) passes.
//! * Nothing here is written down anywhere: a key becomes a touch or is forgotten.
//!
//! Mouse look: the cursor is held by keeping mouse movements from Windows, and is invisible because
//! it is above a tiny see-through window of ours. Nothing global is changed, so when this program
//! ends for whatever reason (release builds end at a panic), Windows removes the hooks and the
//! window, and the cursor is back.
//!
//! Raw mouse movements can go to only one window per program, and Glide has it for its screen edge.
//! It is borrowed while the cursor is held (Glide needs a moving cursor anyway) and given back.

use super::keys::{self, Code};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

/// What the player hears. Never logged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyInput {
    Key { code: Code, down: bool },
    Wheel(Code),
    Look { dx: i32, dy: i32 },
    /// Keyboard and mouse don't belong to the game any more: let go of everything.
    Release,
    /// F8.
    Toggled,
}

/// Shared with the player.
#[derive(Default)]
pub struct Switches {
    /// The touches reach the phone.
    pub ready: AtomicBool,
    /// Switched off with F8.
    pub paused: AtomicBool,
    /// Glide has the mouse and keyboard on the phone.
    pub glide: AtomicBool,
}

impl Switches {
    fn on(&self) -> bool {
        self.ready.load(Ordering::SeqCst) && !self.paused.load(Ordering::SeqCst) && !self.glide.load(Ordering::SeqCst)
    }
}

/// Decides what happens with each key and button. Pure.
struct Decider {
    used: HashSet<Code>,
    /// Kept from the window, so their release is kept from it too.
    kept: HashSet<Code>,
    /// Went to the window before; it must see the release as well.
    passed: HashSet<Code>,
}

/// Where the event happens.
#[derive(Clone, Copy)]
struct Now {
    /// The game's window is in front and the mapping works.
    active: bool,
    /// The cursor is held.
    looking: bool,
    /// The cursor is over the game's picture.
    inside: bool,
}

/// Keep it from the window? And what to tell the player.
type Verdict = (bool, Option<KeyInput>);
const PASS: Verdict = (false, None);

impl Decider {
    fn new(used: HashSet<Code>) -> Self {
        Self { used, kept: HashSet::new(), passed: HashSet::new() }
    }

    fn key(&mut self, code: Code, down: bool, alt: bool, now: Now) -> Verdict {
        // Switching programs and Ctrl+Alt+Esc (gets the mouse back from the phone) always work.
        let system = alt && matches!(code, keys::TAB | keys::ESCAPE | keys::F4);
        // Alt itself also reaches Windows, or Alt+Tab wouldn't.
        let keep = !matches!(code, keys::ALT_LEFT | keys::ALT_RIGHT);
        let wanted = now.active && !system && self.used.contains(&code);
        self.press(code, down, wanted, keep)
    }

    fn button(&mut self, code: Option<Code>, down: bool, now: Now) -> Verdict {
        let Some(code) = code else {
            // Side buttons: "back" would leave the game.
            return (now.active && now.looking, None);
        };
        let used = self.used.contains(&code);
        // While the cursor is held there is nothing to click on.
        let wanted = now.active && (now.looking || now.inside && used);
        let (keep, tell) = self.press(code, down, wanted, true);
        (keep, tell.filter(|_| used))
    }

    fn wheel(&mut self, code: Code, now: Now) -> Verdict {
        let used = now.active && (now.looking || now.inside) && self.used.contains(&code);
        (used || now.active && now.looking, used.then_some(KeyInput::Wheel(code)))
    }

    fn press(&mut self, code: Code, down: bool, wanted: bool, keep: bool) -> Verdict {
        if !down {
            self.passed.remove(&code);
            return if self.kept.remove(&code) { (keep, Some(KeyInput::Key { code, down })) } else { PASS };
        }
        if self.kept.contains(&code) {
            return (keep, None); // repeats
        }
        if !wanted || self.passed.contains(&code) {
            self.passed.insert(code);
            return PASS;
        }
        self.kept.insert(code);
        (keep, Some(KeyInput::Key { code, down }))
    }

    /// The game lost the keyboard. What is still held belongs to the window in front from now on.
    fn let_go(&mut self) {
        self.passed.extend(self.kept.drain());
    }
}

/// The hooks for one game window. Dropping it removes them and gives the cursor back.
pub struct Hooks {
    #[cfg(windows)]
    thread: u32,
    #[cfg(windows)]
    join: Option<std::thread::JoinHandle<()>>,
}

impl Hooks {
    /// `window`: the game's. `look`: the map has a look area, so the mouse is held.
    #[cfg(windows)]
    pub fn start(
        window: crate::desktop::win32::Hwnd,
        used: HashSet<Code>,
        look: bool,
        switches: Arc<Switches>,
        tell: impl Fn(KeyInput) + Send + 'static,
    ) -> Result<Self, String> {
        let (ready, started) = std::sync::mpsc::channel();
        let join = std::thread::Builder::new()
            .name("games-input".into())
            .spawn(move || imp::run(imp::Setup { window, look, switches }, Decider::new(used), Box::new(tell), ready))
            .map_err(|e| e.to_string())?;
        let failed = || "Windows didn't let MiroGlide use the keyboard and mouse for this game.".to_string();
        let thread = started.recv().ok().flatten().ok_or_else(failed)?;
        Ok(Self { thread, join: Some(join) })
    }

    #[cfg(not(windows))]
    pub fn start(
        _window: crate::desktop::win32::Hwnd,
        used: HashSet<Code>,
        _look: bool,
        switches: Arc<Switches>,
        _tell: impl Fn(KeyInput) + Send + 'static,
    ) -> Result<Self, String> {
        let _ = (Decider::new(used), switches.on());
        Err("This works on Windows only.".into())
    }
}

#[cfg(windows)]
impl Drop for Hooks {
    fn drop(&mut self) {
        imp::end(self.thread);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// So that callers can pass a channel.
pub fn to<T: Send + 'static>(tx: Sender<T>, wrap: fn(KeyInput) -> T) -> impl Fn(KeyInput) + Send + 'static {
    move |k| drop(tx.send(wrap(k)))
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::desktop::win32::Hwnd;
    use std::cell::RefCell;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::Input::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// How often the state is looked at when nothing is pressed or moved.
    const CHECK_MS: u32 = 30;
    /// Side of the window that hides the cursor.
    const SHIELD: i32 = 64;
    const MOUSE_USAGE: (u16, u16) = (0x01, 0x02);
    const RAW_SIZE: u32 = std::mem::size_of::<RAWINPUTDEVICE>() as u32;

    pub struct Setup {
        pub window: Hwnd,
        pub look: bool,
        pub switches: Arc<Switches>,
    }

    struct State {
        setup: Setup,
        decider: Decider,
        tell: Box<dyn Fn(KeyInput) + Send>,
        /// Was the keyboard the game's at the last check?
        active: bool,
        /// Where the cursor was before it was held.
        held: Option<POINT>,
        /// Part of a wheel notch: fine wheels turn in small steps.
        turned: i32,
    }

    thread_local! {
        /// Hooks, timer and windows all run on this one thread.
        static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    }

    impl State {
        fn active(&self) -> bool {
            self.setup.switches.on() && self.in_front()
        }

        fn in_front(&self) -> bool {
            // SAFETY: only asks.
            unsafe { GetForegroundWindow() as Hwnd == self.setup.window }
        }

        /// The game's picture on the screen.
        fn picture(&self) -> Option<RECT> {
            let h = self.setup.window as HWND;
            // SAFETY: writes into the two locals; a window that is gone makes the calls fail.
            unsafe {
                let (mut r, mut p): (RECT, POINT) = (std::mem::zeroed(), std::mem::zeroed());
                if GetClientRect(h, &mut r) == 0 || ClientToScreen(h, &mut p) == 0 || r.right <= 0 || r.bottom <= 0 {
                    return None;
                }
                Some(RECT { left: p.x, top: p.y, right: p.x + r.right, bottom: p.y + r.bottom })
            }
        }

        fn over_picture(&self, p: POINT) -> bool {
            let inside = self.picture().is_some_and(|r| (r.left..r.right).contains(&p.x) && (r.top..r.bottom).contains(&p.y));
            // Another window may be on top of it there.
            // SAFETY: only asks.
            inside && unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) as Hwnd == self.setup.window }
        }

        fn now(&self, at: Option<POINT>) -> Now {
            let active = self.active();
            let looking = self.held.is_some();
            Now { active, looking, inside: active && !looking && at.is_some_and(|p| self.over_picture(p)) }
        }
    }

    pub fn end(thread: u32) {
        // SAFETY: a thread that has ended already makes the call fail.
        unsafe { PostThreadMessageW(thread, WM_QUIT, 0, 0) };
    }

    /// Removes everything again, also when the thread ends in an unusual way.
    #[derive(Default)]
    struct Cleanup {
        hooks: Vec<HHOOK>,
        windows: Vec<HWND>,
    }

    impl Drop for Cleanup {
        fn drop(&mut self) {
            // SAFETY: made on this thread, freed once.
            unsafe {
                for h in &self.hooks {
                    UnhookWindowsHookEx(*h);
                }
                if let Some(&[raw, shield]) = self.windows.first_chunk::<2>() {
                    stop_looking(raw, shield);
                }
                for w in &self.windows {
                    DestroyWindow(*w);
                }
            }
            let _ = STATE.try_with(|s| s.take());
        }
    }

    pub fn run(setup: Setup, decider: Decider, tell: Box<dyn Fn(KeyInput) + Send>, ready: Sender<Option<u32>>) {
        STATE.set(Some(State { setup, decider, tell, active: false, held: None, turned: 0 }));
        let mut cleanup = Cleanup::default();
        // SAFETY: standard message loop; the callbacks only use this thread's state.
        unsafe {
            let module = GetModuleHandleW(null());
            for (class, style) in [("MiroGlideGameInput", 0), ("MiroGlideGameCursor", SHIELD_STYLE)] {
                let w = window(module, class, style);
                if w.is_null() {
                    let _ = ready.send(None);
                    return;
                }
                cleanup.windows.push(w);
            }
            let (raw, shield) = (cleanup.windows[0], cleanup.windows[1]);
            SetLayeredWindowAttributes(shield, 0, 1, LWA_ALPHA);
            for (kind, callback) in [(WH_KEYBOARD_LL, on_key as unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT), (WH_MOUSE_LL, on_mouse)] {
                let h = SetWindowsHookExW(kind, Some(callback), module, 0);
                if h.is_null() {
                    let _ = ready.send(None);
                    return;
                }
                cleanup.hooks.push(h);
            }
            if SetTimer(raw, 1, CHECK_MS, None) == 0 {
                let _ = ready.send(None);
                return;
            }
            let _ = ready.send(Some(GetCurrentThreadId()));
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.message == WM_TIMER && msg.hwnd == raw {
                    check(raw, shield);
                } else {
                    DispatchMessageW(&msg);
                }
            }
        }
        with(|s| {
            (s.tell)(KeyInput::Release);
        });
    }

    /// `None` when a callback runs inside another one: then everything passes.
    fn with<T>(f: impl FnOnce(&mut State) -> T) -> Option<T> {
        STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
    }

    // ---------- hooks ----------

    /// Keys from programs don't count, except those of our own test script in a debug build.
    fn is_test(mark: usize) -> bool {
        cfg!(debug_assertions) && mark == 0x4D47
    }

    unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            let k = &*(lparam as *const KBDLLHOOKSTRUCT);
            let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let key = keys::from_hook(k.scanCode, k.flags & LLKHF_EXTENDED != 0);
            if let Some(key) = key.filter(|_| k.flags & LLKHF_INJECTED == 0 || is_test(k.dwExtraInfo)) {
                let alt = k.flags & LLKHF_ALTDOWN != 0;
                if with(|s| decide_key(s, key, down, alt)) == Some(true) {
                    return 1;
                }
            }
        }
        CallNextHookEx(null_mut(), code, wparam, lparam)
    }

    fn decide_key(s: &mut State, key: Code, down: bool, alt: bool) -> bool {
        let (keep, tell) = if key == keys::F8 {
            toggle(s, down, alt)
        } else {
            let now = s.now(None);
            s.decider.key(key, down, alt, now)
        };
        if let Some(t) = tell {
            (s.tell)(t);
        }
        keep
    }

    fn toggle(s: &mut State, down: bool, alt: bool) -> Verdict {
        let switches = &s.setup.switches;
        let ours = s.in_front() && !alt && !switches.glide.load(Ordering::SeqCst);
        let first = down && !s.decider.kept.contains(&keys::F8);
        let (keep, _) = s.decider.press(keys::F8, down, ours, true);
        if !(first && keep) {
            return (keep, None);
        }
        s.setup.switches.paused.fetch_xor(true, Ordering::SeqCst);
        (true, Some(KeyInput::Toggled))
    }

    unsafe extern "system" fn on_mouse(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            let m = &*(lparam as *const MSLLHOOKSTRUCT);
            if (m.flags & LLMHF_INJECTED == 0 || is_test(m.dwExtraInfo)) && with(|s| decide_mouse(s, wparam as u32, m)) == Some(true) {
                return 1;
            }
        }
        CallNextHookEx(null_mut(), code, wparam, lparam)
    }

    fn decide_mouse(s: &mut State, message: u32, m: &MSLLHOOKSTRUCT) -> bool {
        if message == WM_MOUSEMOVE {
            // Holds the cursor; the movement itself arrives as raw input.
            return s.held.is_some() && s.active();
        }
        let now = s.now(Some(m.pt));
        let (keep, tell) = match message {
            WM_LBUTTONDOWN | WM_LBUTTONUP => s.decider.button(Some(keys::MOUSE_LEFT), message == WM_LBUTTONDOWN, now),
            WM_RBUTTONDOWN | WM_RBUTTONUP => s.decider.button(Some(keys::MOUSE_RIGHT), message == WM_RBUTTONDOWN, now),
            WM_MBUTTONDOWN | WM_MBUTTONUP => s.decider.button(Some(keys::MOUSE_MIDDLE), message == WM_MBUTTONDOWN, now),
            WM_XBUTTONDOWN | WM_XBUTTONUP | WM_MOUSEHWHEEL => s.decider.button(None, true, now),
            WM_MOUSEWHEEL => {
                let by = (m.mouseData >> 16) as i16 as i32;
                if by.signum() != s.turned.signum() {
                    s.turned = 0;
                }
                s.turned += by;
                let whole = s.turned.abs() >= WHEEL_DELTA as i32;
                if whole {
                    s.turned = 0;
                }
                let (keep, tell) = s.decider.wheel(if by > 0 { keys::WHEEL_UP } else { keys::WHEEL_DOWN }, now);
                (keep, tell.filter(|_| whole))
            }
            _ => PASS,
        };
        if let Some(t) = tell {
            (s.tell)(t);
        }
        keep
    }

    // ---------- mouse look ----------

    /// Runs every [`CHECK_MS`]: notices when the game's window comes to the front or leaves it.
    unsafe fn check(raw: HWND, shield: HWND) {
        enum Do {
            Hold(RECT),
            Keep,
            Stop,
            Nothing,
        }
        let mut cursor = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cursor);
        let what = with(|s| {
            let active = s.active();
            if s.active && !active {
                s.decider.let_go();
                (s.tell)(KeyInput::Release);
            }
            s.active = active;
            match (active && s.setup.look, s.held.is_some()) {
                (true, true) => Do::Keep,
                (false, true) => Do::Stop,
                // Not while the title bar or an edge of the window is being dragged.
                (true, false) if !button_down() && s.over_picture(cursor) => s.picture().map_or(Do::Nothing, Do::Hold),
                _ => Do::Nothing,
            }
        });
        // The state isn't borrowed here: these calls come back to the hooks.
        match what {
            Some(Do::Hold(picture)) => hold(raw, shield, cursor, picture),
            // Glide was started meanwhile and asked for the movements.
            Some(Do::Keep) if mouse_target().is_none_or(|d| d.hwndTarget != raw) => {
                if !borrow_mouse(raw) {
                    stop_looking(raw, shield);
                }
            }
            Some(Do::Stop) => stop_looking(raw, shield),
            _ => {}
        }
    }

    fn button_down() -> bool {
        // SAFETY: only asks.
        [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|b| unsafe { GetAsyncKeyState(*b as i32) } < 0)
    }

    unsafe fn hold(raw: HWND, shield: HWND, cursor: POINT, picture: RECT) {
        if !borrow_mouse(raw) {
            return;
        }
        let (x, y) = ((picture.left + picture.right) / 2, (picture.top + picture.bottom) / 2);
        let place = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        SetWindowPos(shield, HWND_TOPMOST, x - SHIELD / 2, y - SHIELD / 2, SHIELD, SHIELD, place);
        SetCursorPos(x, y);
        with(|s| s.held = Some(cursor));
    }

    /// Gives the cursor back, where it was. Does nothing when it isn't held.
    unsafe fn stop_looking(raw: HWND, shield: HWND) {
        let Some(cursor) = with(|s| s.held.take()).flatten() else { return };
        return_mouse(raw);
        ShowWindow(shield, SW_HIDE);
        SetCursorPos(cursor.x, cursor.y);
    }

    thread_local! {
        /// Who got the raw mouse movements before.
        static LENDER: RefCell<Option<RAWINPUTDEVICE>> = const { RefCell::new(None) };
    }

    /// Who in this program gets raw mouse movements now.
    pub(super) unsafe fn mouse_target() -> Option<RAWINPUTDEVICE> {
        let mut count = 0;
        GetRegisteredRawInputDevices(null_mut(), &mut count, RAW_SIZE);
        let mut all: Vec<RAWINPUTDEVICE> = vec![std::mem::zeroed(); count as usize];
        let n = GetRegisteredRawInputDevices(all.as_mut_ptr(), &mut count, RAW_SIZE);
        if n == u32::MAX {
            return None;
        }
        all.truncate(n as usize);
        all.into_iter().find(|d| (d.usUsagePage, d.usUsage) == MOUSE_USAGE)
    }

    pub(super) unsafe fn borrow_mouse(raw: HWND) -> bool {
        LENDER.set(mouse_target().filter(|d| d.hwndTarget != raw));
        let ours = RAWINPUTDEVICE { usUsagePage: MOUSE_USAGE.0, usUsage: MOUSE_USAGE.1, dwFlags: RIDEV_INPUTSINK, hwndTarget: raw };
        RegisterRawInputDevices(&ours, 1, RAW_SIZE) != 0
    }

    pub(super) unsafe fn return_mouse(raw: HWND) {
        let lender = LENDER.take();
        // Someone else asked for them meanwhile: theirs.
        if mouse_target().is_some_and(|d| d.hwndTarget != raw) {
            return;
        }
        let alive = lender.filter(|d| d.hwndTarget.is_null() || IsWindow(d.hwndTarget) != 0);
        let nobody = RAWINPUTDEVICE { usUsagePage: MOUSE_USAGE.0, usUsage: MOUSE_USAGE.1, dwFlags: RIDEV_REMOVE, hwndTarget: null_mut() };
        if alive.is_none_or(|d| RegisterRawInputDevices(&d, 1, RAW_SIZE) == 0) {
            RegisterRawInputDevices(&nobody, 1, RAW_SIZE);
        }
    }

    // ---------- windows ----------

    /// In front, never active, not in the taskbar, and see-through (with one part in 255 left:
    /// a completely transparent window would not have the cursor).
    const SHIELD_STYLE: u32 = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;

    pub(super) unsafe fn window(module: windows_sys::Win32::Foundation::HINSTANCE, class: &str, style: u32) -> HWND {
        let class: Vec<u16> = class.encode_utf16().chain([0]).collect();
        let mut c: WNDCLASSW = std::mem::zeroed();
        c.lpfnWndProc = Some(on_message);
        c.hInstance = module;
        c.lpszClassName = class.as_ptr();
        RegisterClassW(&c); // fails when it is there from before: fine
        let parent = if style == 0 { HWND_MESSAGE } else { null_mut() };
        CreateWindowExW(style, class.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, parent, null_mut(), module, null())
    }

    unsafe extern "system" fn on_message(h: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match message {
            WM_SETCURSOR => {
                SetCursor(null_mut());
                return 1;
            }
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
            WM_INPUT => {
                if let Some((dx, dy)) = moved(lparam as HRAWINPUT) {
                    with(|s| {
                        if s.held.is_some() && s.active() {
                            (s.tell)(KeyInput::Look { dx, dy });
                        }
                    });
                }
            }
            _ => {}
        }
        DefWindowProcW(h, message, wparam, lparam)
    }

    unsafe fn moved(input: HRAWINPUT) -> Option<(i32, i32)> {
        let mut raw: RAWINPUT = std::mem::zeroed();
        let mut size = std::mem::size_of::<RAWINPUT>() as u32;
        let header = std::mem::size_of::<RAWINPUTHEADER>() as u32;
        let n = GetRawInputData(input, RID_INPUT, &mut raw as *mut RAWINPUT as *mut _, &mut size, header);
        if n == u32::MAX || raw.header.dwType != RIM_TYPEMOUSE {
            return None;
        }
        let m = raw.data.mouse;
        // Remote screens and drawing tablets send places instead of movements.
        let moves = m.usFlags & MOUSE_MOVE_ABSOLUTE == 0 && (m.lLastX, m.lLastY) != (0, 0);
        moves.then_some((m.lLastX, m.lLastY))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: Code = 0x11;
    const Q: Code = 0x10;
    const GAME: Now = Now { active: true, looking: false, inside: true };
    const AWAY: Now = Now { active: false, looking: false, inside: false };
    const LOOK: Now = Now { active: true, looking: true, inside: false };

    fn decider() -> Decider {
        Decider::new(HashSet::from([W, keys::TAB, keys::ESCAPE, keys::ALT_LEFT, keys::MOUSE_LEFT, keys::WHEEL_UP]))
    }

    fn key(code: Code, down: bool) -> Option<KeyInput> {
        Some(KeyInput::Key { code, down })
    }

    #[test]
    fn only_keys_of_the_map_are_kept_from_the_window() {
        let mut d = decider();
        assert_eq!(d.key(W, true, false, GAME), (true, key(W, true)));
        assert_eq!(d.key(W, true, false, GAME), (true, None), "repeats");
        assert_eq!(d.key(W, false, false, GAME), (true, key(W, false)));
        assert_eq!(d.key(Q, true, false, GAME), PASS);
        assert_eq!(d.key(Q, false, false, GAME), PASS);
        assert_eq!(d.key(W, true, false, AWAY), PASS);
        assert_eq!(d.key(W, false, false, AWAY), PASS);
    }

    #[test]
    fn the_window_sees_the_release_of_every_key_it_saw_pressed() {
        let mut d = decider();
        // Held while the mapping is switched on.
        assert_eq!(d.key(W, true, false, AWAY), PASS);
        assert_eq!(d.key(W, true, false, GAME), PASS, "repeats go on to the window");
        assert_eq!(d.key(W, false, false, GAME), PASS);
        assert_eq!(d.key(W, true, false, GAME).0, true);
        // Held while another window comes to the front.
        d.let_go();
        assert_eq!(d.key(W, true, false, AWAY), PASS);
        assert_eq!(d.key(W, false, false, AWAY), PASS);
        assert_eq!(d.key(W, true, false, GAME).0, true);
    }

    #[test]
    fn switching_programs_always_works() {
        let mut d = decider();
        assert_eq!(d.key(keys::ALT_LEFT, true, true, GAME), (false, key(keys::ALT_LEFT, true)));
        assert_eq!(d.key(keys::TAB, true, true, GAME), PASS);
        assert_eq!(d.key(keys::TAB, false, true, GAME), PASS);
        assert_eq!(d.key(keys::ESCAPE, true, true, GAME), PASS);
        assert_eq!(d.key(keys::ESCAPE, false, true, GAME), PASS);
        assert_eq!(d.key(keys::ALT_LEFT, false, false, GAME), (false, key(keys::ALT_LEFT, false)));
        assert_eq!(d.key(keys::TAB, true, false, GAME), (true, key(keys::TAB, true)));
    }

    #[test]
    fn the_mouse_is_only_taken_over_the_picture_or_while_looking() {
        let mut d = decider();
        let title_bar = Now { inside: false, ..GAME };
        assert_eq!(d.button(Some(keys::MOUSE_LEFT), true, title_bar), PASS);
        assert_eq!(d.button(Some(keys::MOUSE_LEFT), false, title_bar), PASS);
        assert_eq!(d.button(Some(keys::MOUSE_LEFT), true, GAME), (true, key(keys::MOUSE_LEFT, true)));
        assert_eq!(d.button(Some(keys::MOUSE_LEFT), false, title_bar), (true, key(keys::MOUSE_LEFT, false)));
        assert_eq!(d.button(Some(keys::MOUSE_RIGHT), true, GAME), PASS);
        assert_eq!(d.button(Some(keys::MOUSE_RIGHT), false, GAME), PASS);
        // Held cursor: a right click would be "back" in the game's window.
        assert_eq!(d.button(Some(keys::MOUSE_RIGHT), true, LOOK), (true, None));
        assert_eq!(d.button(Some(keys::MOUSE_RIGHT), false, LOOK), (true, None));
        assert_eq!(d.button(None, true, LOOK), (true, None));
        assert_eq!(d.button(None, true, GAME), PASS);
        assert_eq!(d.wheel(keys::WHEEL_UP, GAME), (true, Some(KeyInput::Wheel(keys::WHEEL_UP))));
        assert_eq!(d.wheel(keys::WHEEL_UP, title_bar), PASS);
        assert_eq!(d.wheel(keys::WHEEL_DOWN, GAME), PASS);
        assert_eq!(d.wheel(keys::WHEEL_DOWN, LOOK), (true, None));
    }

    /// Puts real hooks into Windows for a moment (they pass everything on), so only on request.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn hooks_start_and_end() {
        let (tx, rx) = std::sync::mpsc::channel();
        // No window has this number, so nothing is ever kept.
        let hooks = Hooks::start(1, HashSet::from([W]), true, Arc::default(), to(tx, |k| k)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        drop(hooks);
        assert_eq!(rx.iter().collect::<Vec<_>>(), [KeyInput::Release]);
    }

    /// Glide's window gets its raw mouse movements back, also from another thread. Only
    /// registrations of this test program change; no hook, no cursor.
    #[cfg(windows)]
    #[test]
    fn raw_mouse_movements_are_borrowed_and_given_back() {
        use std::ptr::null;
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::Input::*;
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
        let target = || unsafe { imp::mouse_target() }.map(|d| (d.hwndTarget as isize, d.dwFlags));
        let make = |class: &str| unsafe { imp::window(GetModuleHandleW(null()), class, 0) };

        let glide = make("MiroGlideTestGlide");
        assert!(!glide.is_null());
        assert!(unsafe { imp::borrow_mouse(glide) });
        let before = target();
        assert_eq!(before, Some((glide as isize, RIDEV_INPUTSINK)));

        let glide_number = glide as isize;
        std::thread::spawn(move || unsafe {
            let ours = imp::window(GetModuleHandleW(null()), "MiroGlideTestGames", 0);
            assert!(imp::borrow_mouse(ours));
            assert_eq!(imp::mouse_target().unwrap().hwndTarget, ours);
            // Glide started again meanwhile: the next one to give back to is still Glide.
            let again = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: RIDEV_INPUTSINK, hwndTarget: glide_number as _ };
            assert_ne!(RegisterRawInputDevices(&again, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32), 0);
            assert!(imp::borrow_mouse(ours));
            imp::return_mouse(ours);
            DestroyWindow(ours);
        })
        .join()
        .unwrap();
        assert_eq!(target(), before);

        // Nobody left to give it back to.
        let ours = make("MiroGlideTestGames");
        assert!(unsafe { imp::borrow_mouse(ours) });
        unsafe { DestroyWindow(glide) };
        unsafe { imp::return_mouse(ours) };
        assert_eq!(target(), None);
        unsafe { DestroyWindow(ours) };
    }
}
