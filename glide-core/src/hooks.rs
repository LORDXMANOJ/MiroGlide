//! Windows low-level keyboard + mouse hooks (WH_KEYBOARD_LL / WH_MOUSE_LL).
//!
//! Safety rules enforced here:
//!  * The emergency hotkey is evaluated FIRST in the keyboard hook, before any swallow decision.
//!  * Callbacks do no I/O: they push to a bounded channel with `try_send` and return.
//!  * Injected events (e.g. our own SendInput/SetCursorPos) are never swallowed.
//!  * Dropping `HookRunner` unhooks and joins the thread. (Release builds use panic=abort, so a
//!    panic ends the process, and Windows removes the hooks with it.)

use crate::capture::{CaptureControl, HotkeyAction, HotkeyTracker, ReleaseReason};
use crate::edge::{EdgeDetector, GlideSettings, Rect};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum InputEvent {
    Key { vk: u32, down: bool },
    /// 1 left, 2 right, 4 middle, 8 back, 16 forward (HID mouse bit layout).
    Button { button: u8, down: bool },
    Wheel { v: i8, h: i8 },
    /// Raw relative mouse delta while captured.
    RawDelta { dx: i32, dy: i32 },
    /// The user pushed into PC edge `edge`: enter the phone at this fraction along it.
    Entered { along: f32, edge: crate::edge::Edge },
    /// The emergency hotkey fired (control has already been released).
    Emergency,
}

struct Shared {
    control: Arc<CaptureControl>,
    tx: SyncSender<InputEvent>,
    tracker: Mutex<HotkeyTracker>,
    detector: Mutex<Option<EdgeDetector>>,
    settings: GlideSettings,
    clock: std::time::Instant,
}

// Hook procs are plain `extern "system" fn`s, so shared state has to be global.
static SHARED: OnceLock<Mutex<Option<Arc<Shared>>>> = OnceLock::new();

fn shared() -> Option<Arc<Shared>> {
    SHARED.get()?.lock().ok()?.clone()
}

pub struct HookRunner {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl HookRunner {
    /// Install both hooks on a dedicated thread. Returns the runner and the event receiver.
    pub fn start(control: Arc<CaptureControl>, settings: GlideSettings) -> Result<(Self, Receiver<InputEvent>), String> {
        let slot = SHARED.get_or_init(|| Mutex::new(None));
        {
            let mut g = slot.lock().unwrap();
            if g.is_some() {
                return Err("glide hooks already running".into());
            }
            let (tx, rx) = sync_channel(1024);
            *g = Some(Arc::new(Shared {
                control,
                tx,
                tracker: Mutex::new(HotkeyTracker::new()),
                detector: Mutex::new(None),
                settings,
                clock: std::time::Instant::now(),
            }));
            drop(g);
            let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<u32, String>>();
            let join = std::thread::Builder::new()
                .name("glide-hooks".into())
                .spawn(move || hook_thread(ready_tx))
                .map_err(|e| e.to_string())?;
            return match ready_rx.recv_timeout(std::time::Duration::from_secs(3)) {
                Ok(Ok(thread_id)) => Ok((
                    HookRunner {
                        thread_id,
                        join: Some(join),
                    },
                    rx,
                )),
                Ok(Err(e)) => {
                    *slot.lock().unwrap() = None;
                    Err(e)
                }
                Err(_) => {
                    *slot.lock().unwrap() = None;
                    Err("hook thread did not start".into())
                }
            };
        }
    }

    pub fn stop(&mut self) {
        // Release first so nothing can be swallowed while we tear down.
        if let Some(s) = shared() {
            s.control.release(ReleaseReason::Shutdown);
        }
        if let Some(j) = self.join.take() {
            unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
            let _ = j.join();
        }
        if let Some(slot) = SHARED.get() {
            *slot.lock().unwrap() = None;
        }
    }
}

impl Drop for HookRunner {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Unhooks even if the message loop exits abnormally.
struct HookGuard(HHOOK, HHOOK);
impl Drop for HookGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                UnhookWindowsHookEx(self.0);
            }
            if !self.1.is_null() {
                UnhookWindowsHookEx(self.1);
            }
        }
    }
}

fn hook_thread(ready: std::sync::mpsc::Sender<Result<u32, String>>) {
    unsafe {
        let hmod = GetModuleHandleW(std::ptr::null());
        let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), hmod, 0);
        let ms = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hmod, 0);
        let guard = HookGuard(kb, ms);
        if kb.is_null() || ms.is_null() {
            let _ = ready.send(Err("SetWindowsHookExW failed".into()));
            return; // guard drops -> unhooks whichever succeeded
        }
        if let Err(e) = create_raw_window(hmod) {
            let _ = ready.send(Err(e));
            return;
        }
        if let Some(s) = shared() {
            let rect = virtual_screen();
            *s.detector.lock().unwrap() =
                Some(EdgeDetector::from_settings(&s.settings, rect));
        }
        let _ = ready.send(Ok(GetCurrentThreadId()));
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        drop(guard);
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        if let Some(s) = shared() {
            let kb = &*(lparam as *const KBDLLHOOKSTRUCT);
            let down = matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let up = matches!(wparam as u32, WM_KEYUP | WM_SYSKEYUP);
            if down || up {
                // 1) Emergency hotkey first, before any swallow decision.
                let action = s.tracker.lock().ok().and_then(|mut t| t.feed(kb.vkCode, down));
                if action == Some(HotkeyAction::Emergency) {
                    s.control.release(ReleaseReason::Emergency);
                    let _ = s.tx.try_send(InputEvent::Emergency);
                    return CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam); // let it through
                }
                // 2) Swallow + forward only when captured, live, and a real (non-injected) key.
                let injected = kb.flags & LLKHF_INJECTED != 0;
                if s.control.should_swallow() && (!injected || s.control.swallows_injected()) {
                    let _ = s.tx.try_send(InputEvent::Key { vk: kb.vkCode, down });
                    return 1;
                }
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        if let Some(s) = shared() {
            let ms = &*(lparam as *const MSLLHOOKSTRUCT);
            let injected = ms.flags & LLMHF_INJECTED != 0;
            if s.control.should_swallow() && (!injected || s.control.swallows_injected()) {
                let hi = (ms.mouseData >> 16) as i16;
                let ev = match wparam as u32 {
                    WM_LBUTTONDOWN => Some(InputEvent::Button { button: 1, down: true }),
                    WM_LBUTTONUP => Some(InputEvent::Button { button: 1, down: false }),
                    WM_RBUTTONDOWN => Some(InputEvent::Button { button: 2, down: true }),
                    WM_RBUTTONUP => Some(InputEvent::Button { button: 2, down: false }),
                    WM_MBUTTONDOWN => Some(InputEvent::Button { button: 4, down: true }),
                    WM_MBUTTONUP => Some(InputEvent::Button { button: 4, down: false }),
                    WM_XBUTTONDOWN | WM_XBUTTONUP => Some(InputEvent::Button {
                        button: if hi == 1 { 8 } else { 16 },
                        down: wparam as u32 == WM_XBUTTONDOWN,
                    }),
                    WM_MOUSEWHEEL => Some(InputEvent::Wheel {
                        v: (hi / 120).clamp(-127, 127) as i8,
                        h: 0,
                    }),
                    WM_MOUSEHWHEEL => Some(InputEvent::Wheel {
                        v: 0,
                        h: (hi / 120).clamp(-127, 127) as i8,
                    }),
                    _ => None,
                };
                if let Some(ev) = ev {
                    let _ = s.tx.try_send(ev);
                }
                return 1;
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Bounds of the whole virtual desktop (all monitors).
pub fn virtual_screen() -> Rect {
    unsafe {
        let l = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let t = GetSystemMetrics(SM_YVIRTUALSCREEN);
        Rect {
            left: l,
            top: t,
            right: l + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            bottom: t + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    }
}

pub fn cursor_pos() -> (i32, i32) {
    let mut p = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

pub fn set_cursor_pos(x: i32, y: i32) {
    unsafe { SetCursorPos(x, y) };
}

/// Hidden message-only window that receives WM_INPUT (relative mouse deltas, even when the
/// cursor is clamped at a screen edge).
unsafe fn create_raw_window(hmod: windows_sys::Win32::Foundation::HINSTANCE) -> Result<(), String> {
    let class = wide("MirrorForgeGlideRawInput");
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(raw_wndproc);
    wc.hInstance = hmod;
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc); // 0 if it already exists from an earlier run: fine
    let hwnd = CreateWindowExW(
        0,
        class.as_ptr(),
        std::ptr::null(),
        0,
        0,
        0,
        0,
        0,
        HWND_MESSAGE,
        std::ptr::null_mut(),
        hmod,
        std::ptr::null(),
    );
    if hwnd.is_null() {
        return Err("CreateWindowExW (raw input window) failed".into());
    }
    let rid = RAWINPUTDEVICE {
        usUsagePage: 0x01,
        usUsage: 0x02, // mouse
        dwFlags: RIDEV_INPUTSINK,
        hwndTarget: hwnd,
    };
    if RegisterRawInputDevices(&rid, 1, std::mem::size_of::<RAWINPUTDEVICE>() as u32) == 0 {
        return Err("RegisterRawInputDevices failed".into());
    }
    Ok(())
}

unsafe extern "system" fn raw_wndproc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_INPUT {
        handle_raw(lparam);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn handle_raw(lparam: LPARAM) {
    let mut buf = [0u64; 24]; // 8-byte aligned, 192 bytes >= sizeof(RAWINPUT)
    let mut size = std::mem::size_of_val(&buf) as u32;
    let n = GetRawInputData(
        lparam as HRAWINPUT,
        RID_INPUT,
        buf.as_mut_ptr() as *mut _,
        &mut size,
        std::mem::size_of::<RAWINPUTHEADER>() as u32,
    );
    if n == u32::MAX {
        return;
    }
    let raw = &*(buf.as_ptr() as *const RAWINPUT);
    if raw.header.dwType != RIM_TYPEMOUSE {
        return;
    }
    let m = &raw.data.mouse;
    if m.usFlags & MOUSE_MOVE_ABSOLUTE as u16 != 0 {
        return; // absolute devices (touch/remote) give no usable deltas
    }
    let (dx, dy) = (m.lLastX, m.lLastY);
    if dx == 0 && dy == 0 {
        return;
    }
    let Some(s) = shared() else { return };
    if s.control.is_captured() {
        let _ = s.tx.try_send(InputEvent::RawDelta { dx, dy });
    } else if let Ok(mut d) = s.detector.lock() {
        if let Some(det) = d.as_mut() {
            let now = s.clock.elapsed().as_millis() as u64;
            if let Some((edge, along)) = det.on_raw_edge(dx, dy, cursor_pos(), now) {
                s.control.capture();
                let _ = s.tx.try_send(InputEvent::Entered { along, edge });
            }
        }
    }
}

/// PC display DPI (96 = 100% scaling). Processes that aren't DPI-aware always get 96.
pub fn system_dpi() -> u32 {
    let d = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForSystem() };
    if d == 0 { 96 } else { d }
}
