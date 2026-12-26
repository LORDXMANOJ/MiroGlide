//! Minimal Win32 window helpers for Desktop-mode windows (scrcpy's SDL windows):
//! find a process's window, read its size, move/resize it, bring it to the front.
//! Declared directly against user32 so no extra crate is needed.

#![allow(non_snake_case)]

pub type Hwnd = isize;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[cfg(windows)]
mod ffi {
    use super::Hwnd;

    #[repr(C)]
    #[derive(Default)]
    pub struct RECT {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    pub type EnumProc = extern "system" fn(Hwnd, isize) -> i32;

    #[link(name = "user32")]
    extern "system" {
        pub fn EnumWindows(cb: EnumProc, lparam: isize) -> i32;
        pub fn GetWindowThreadProcessId(h: Hwnd, pid: *mut u32) -> u32;
        pub fn IsWindowVisible(h: Hwnd) -> i32;
        pub fn IsWindow(h: Hwnd) -> i32;
        pub fn IsIconic(h: Hwnd) -> i32;
        pub fn IsZoomed(h: Hwnd) -> i32;
        pub fn GetWindow(h: Hwnd, cmd: u32) -> Hwnd;
        pub fn GetClientRect(h: Hwnd, r: *mut RECT) -> i32;
        pub fn GetWindowRect(h: Hwnd, r: *mut RECT) -> i32;
        pub fn SetWindowPos(h: Hwnd, after: Hwnd, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        pub fn ShowWindow(h: Hwnd, cmd: i32) -> i32;
        pub fn SetForegroundWindow(h: Hwnd) -> i32;
        pub fn SystemParametersInfoW(action: u32, param: u32, pv: *mut core::ffi::c_void, win_ini: u32) -> i32;
        pub fn GetDpiForSystem() -> u32;
        pub fn GetForegroundWindow() -> Hwnd;
        pub fn SetWindowLongPtrW(h: Hwnd, index: i32, value: isize) -> isize;
        pub fn SetWindowRgn(h: Hwnd, region: isize, redraw: i32) -> i32;
        pub fn ShowWindowAsync(h: Hwnd, cmd: i32) -> i32;
    }

    #[link(name = "dwmapi")]
    extern "system" {
        pub fn DwmSetWindowAttribute(h: Hwnd, attribute: u32, value: *const core::ffi::c_void, size: u32) -> i32;
        pub fn DwmRegisterThumbnail(on: Hwnd, of: Hwnd, id: *mut isize) -> i32;
        pub fn DwmUnregisterThumbnail(id: isize) -> i32;
        pub fn DwmQueryThumbnailSourceSize(id: isize, size: *mut SIZE) -> i32;
        pub fn DwmUpdateThumbnailProperties(id: isize, how: *const THUMBNAIL) -> i32;
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct SIZE {
        pub cx: i32,
        pub cy: i32,
    }

    /// DWM_THUMBNAIL_PROPERTIES, which Windows packs without gaps.
    #[repr(C, packed)]
    pub struct THUMBNAIL {
        pub flags: u32,
        pub to: RECT,
        pub from: RECT,
        pub opacity: u8,
        pub visible: i32,
        pub content_only: i32,
    }
    pub const DWM_TNP_RECTDESTINATION: u32 = 0x01;
    pub const DWM_TNP_VISIBLE: u32 = 0x08;
    pub const DWM_TNP_SOURCECLIENTAREAONLY: u32 = 0x10;

    pub const DWMWA_BORDER_COLOR: u32 = 34;
    pub const DWMWA_COLOR_NONE: u32 = 0xffff_fffe;

    #[link(name = "gdi32")]
    extern "system" {
        pub fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> isize;
        pub fn CombineRgn(to: isize, a: isize, b: isize, mode: i32) -> i32;
        pub fn DeleteObject(object: *mut core::ffi::c_void) -> i32;
    }

    pub const RGN_OR: i32 = 2;

    pub const GWLP_HWNDPARENT: i32 = -8;
    pub const HWND_TOPMOST: Hwnd = -1;
    pub const HWND_NOTOPMOST: Hwnd = -2;
    pub const SW_HIDE: i32 = 0;
    pub const SW_SHOWNOACTIVATE: i32 = 4;
    pub const SW_MINIMIZE: i32 = 6;
    pub const SW_SHOWNA: i32 = 8;
    pub const SWP_NOSIZE: u32 = 0x0001;
    pub const SWP_NOMOVE: u32 = 0x0002;
    pub const SWP_ASYNCWINDOWPOS: u32 = 0x4000;

    pub const GW_OWNER: u32 = 4;
    pub const SW_RESTORE: i32 = 9;
    pub const SPI_GETWORKAREA: u32 = 0x0030;
    pub const SWP_NOZORDER: u32 = 0x0004;
    pub const SWP_NOACTIVATE: u32 = 0x0010;
    pub const SWP_SHOWWINDOW: u32 = 0x0040;
}

#[cfg(windows)]
struct Search {
    pid: u32,
    found: Hwnd,
}

#[cfg(windows)]
extern "system" fn enum_cb(h: Hwnd, lparam: isize) -> i32 {
    // SAFETY: lparam is the &mut Search passed to EnumWindows below, alive for the call.
    let s = unsafe { &mut *(lparam as *mut Search) };
    let mut pid = 0u32;
    unsafe {
        ffi::GetWindowThreadProcessId(h, &mut pid);
        if pid == s.pid && ffi::IsWindowVisible(h) != 0 && ffi::GetWindow(h, ffi::GW_OWNER) == 0 {
            s.found = h;
            return 0; // stop
        }
    }
    1
}

/// The main visible top-level window of process `pid`, if it has one yet.
pub fn find_window(pid: u32) -> Option<Hwnd> {
    #[cfg(windows)]
    {
        let mut s = Search { pid, found: 0 };
        unsafe { ffi::EnumWindows(enum_cb, &mut s as *mut Search as isize) };
        (s.found != 0).then_some(s.found)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

pub fn is_window(h: Hwnd) -> bool {
    #[cfg(windows)]
    {
        unsafe { ffi::IsWindow(h) != 0 }
    }
    #[cfg(not(windows))]
    {
        let _ = h;
        false
    }
}

/// Maximised, which is not the same as full screen.
pub fn is_maximized(h: Hwnd) -> bool {
    #[cfg(windows)]
    {
        unsafe { ffi::IsZoomed(h) != 0 }
    }
    #[cfg(not(windows))]
    {
        let _ = h;
        false
    }
}

pub fn is_minimized(h: Hwnd) -> bool {
    #[cfg(windows)]
    {
        unsafe { ffi::IsIconic(h) != 0 }
    }
    #[cfg(not(windows))]
    {
        let _ = h;
        false
    }
}

/// Size of the window's content area, in physical pixels.
pub fn client_size(h: Hwnd) -> Option<(i32, i32)> {
    #[cfg(windows)]
    {
        let mut r = ffi::RECT::default();
        let ok = unsafe { ffi::GetClientRect(h, &mut r) } != 0;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        (ok && w > 0 && h > 0).then_some((w, h))
    }
    #[cfg(not(windows))]
    {
        let _ = h;
        None
    }
}

pub fn window_rect(h: Hwnd) -> Option<Rect> {
    #[cfg(windows)]
    {
        let mut r = ffi::RECT::default();
        (unsafe { ffi::GetWindowRect(h, &mut r) } != 0).then_some(Rect {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = h;
        None
    }
}

/// Where app windows may go, in physical pixels: the primary screen minus the Windows taskbar,
/// or the free part of MiroGlide's own desktop while that is open.
pub fn work_area() -> Rect {
    if let Some(area) = crate::desk::area() {
        return area;
    }
    #[cfg(windows)]
    {
        let mut r = ffi::RECT::default();
        let ok = unsafe {
            ffi::SystemParametersInfoW(ffi::SPI_GETWORKAREA, 0, &mut r as *mut ffi::RECT as *mut core::ffi::c_void, 0)
        } != 0;
        if ok && r.right > r.left {
            return Rect { left: r.left, top: r.top, right: r.right, bottom: r.bottom };
        }
    }
    Rect { left: 0, top: 0, right: 1920, bottom: 1040 }
}

/// Windows display scale (1.0 = 100 %).
pub fn system_scale() -> f64 {
    #[cfg(windows)]
    {
        let dpi = unsafe { ffi::GetDpiForSystem() };
        if dpi > 0 {
            return dpi as f64 / 96.0;
        }
    }
    1.0
}

/// Moves and resizes the window's outer frame (restoring it if minimised).
pub fn place(h: Hwnd, x: i32, y: i32, w: i32, hgt: i32) {
    #[cfg(windows)]
    unsafe {
        if ffi::IsIconic(h) != 0 {
            ffi::ShowWindow(h, ffi::SW_RESTORE);
        }
        ffi::SetWindowPos(h, 0, x, y, w, hgt, ffi::SWP_NOZORDER | ffi::SWP_NOACTIVATE | ffi::SWP_SHOWWINDOW);
    }
    #[cfg(not(windows))]
    let _ = (h, x, y, w, hgt);
}

/// Back to its normal size, if minimised or maximised.
pub fn restore(h: Hwnd) {
    #[cfg(windows)]
    unsafe {
        if ffi::IsIconic(h) != 0 || ffi::IsZoomed(h) != 0 {
            ffi::ShowWindow(h, ffi::SW_RESTORE);
        }
    }
    #[cfg(not(windows))]
    let _ = h;
}

/// Restores (if minimised) and brings the window to the front.
pub fn bring_to_front(h: Hwnd) {
    #[cfg(windows)]
    unsafe {
        if ffi::IsIconic(h) != 0 {
            ffi::ShowWindow(h, ffi::SW_RESTORE);
        }
        ffi::SetForegroundWindow(h);
    }
    #[cfg(not(windows))]
    let _ = h;
}

pub fn foreground() -> Hwnd {
    #[cfg(windows)]
    return unsafe { ffi::GetForegroundWindow() };
    #[cfg(not(windows))]
    0
}

/// An owned window always stays in front of its owner. 0 = no owner.
pub fn set_owner(h: Hwnd, owner: Hwnd) {
    #[cfg(windows)]
    unsafe {
        ffi::SetWindowLongPtrW(h, ffi::GWLP_HWNDPARENT, owner);
    }
    #[cfg(not(windows))]
    let _ = (h, owner);
}

pub fn minimize(h: Hwnd) {
    #[cfg(windows)]
    unsafe {
        ffi::ShowWindowAsync(h, ffi::SW_MINIMIZE);
    }
    #[cfg(not(windows))]
    let _ = h;
}

/// Shows a window again without giving it the keyboard.
pub fn show(h: Hwnd) {
    #[cfg(windows)]
    unsafe {
        ffi::ShowWindowAsync(h, ffi::SW_SHOWNA);
    }
    #[cfg(not(windows))]
    let _ = h;
}

/// Windows 11 draws a thin line around every window; a desktop has none.
pub fn no_border(h: Hwnd) {
    #[cfg(windows)]
    unsafe {
        let none = ffi::DWMWA_COLOR_NONE;
        ffi::DwmSetWindowAttribute(h, ffi::DWMWA_BORDER_COLOR, &none as *const u32 as *const core::ffi::c_void, 4);
    }
    #[cfg(not(windows))]
    let _ = h;
}

/// Only these parts of the window (in its own pixels) are there; clicks elsewhere go to what is behind.
pub fn set_visible_parts(h: Hwnd, part: Rect, also: Option<Rect>) {
    #[cfg(windows)]
    unsafe {
        let region = |r: Rect| ffi::CreateRectRgn(r.left, r.top, r.right, r.bottom);
        let all = region(part);
        if let Some(more) = also.map(region) {
            ffi::CombineRgn(all, all, more, ffi::RGN_OR);
            ffi::DeleteObject(more as *mut core::ffi::c_void);
        }
        // Windows owns the region after this call.
        ffi::SetWindowRgn(h, all, 1);
    }
    #[cfg(not(windows))]
    let _ = (h, part, also);
}

/// A live picture of one window inside another. It ends when this is dropped.
pub struct Thumbnail(#[cfg_attr(not(windows), allow(dead_code))] isize);

impl Thumbnail {
    /// `on` must be a window of this program.
    pub fn new(on: Hwnd, of: Hwnd) -> Option<Self> {
        #[cfg(windows)]
        unsafe {
            let mut id = 0;
            (ffi::DwmRegisterThumbnail(on, of, &mut id) == 0).then_some(Self(id))
        }
        #[cfg(not(windows))]
        {
            let _ = (on, of);
            None
        }
    }

    /// Size of what it shows: the window without its frame.
    pub fn size(&self) -> Option<(i32, i32)> {
        #[cfg(windows)]
        unsafe {
            self.update(ffi::DWM_TNP_SOURCECLIENTAREAONLY | ffi::DWM_TNP_VISIBLE, Rect { left: 0, top: 0, right: 0, bottom: 0 }, false);
            let mut s = ffi::SIZE::default();
            (ffi::DwmQueryThumbnailSourceSize(self.0, &mut s) == 0 && s.cx > 0 && s.cy > 0).then_some((s.cx, s.cy))
        }
        #[cfg(not(windows))]
        None
    }

    pub fn place(&self, to: Rect) {
        #[cfg(windows)]
        self.update(ffi::DWM_TNP_RECTDESTINATION | ffi::DWM_TNP_VISIBLE | ffi::DWM_TNP_SOURCECLIENTAREAONLY, to, true);
        #[cfg(not(windows))]
        let _ = to;
    }

    #[cfg(windows)]
    fn update(&self, flags: u32, to: Rect, visible: bool) {
        let how = ffi::THUMBNAIL {
            flags,
            to: ffi::RECT { left: to.left, top: to.top, right: to.right, bottom: to.bottom },
            from: ffi::RECT::default(),
            opacity: 255,
            visible: visible as i32,
            content_only: 1,
        };
        unsafe { ffi::DwmUpdateThumbnailProperties(self.0, &how) };
    }
}

impl Drop for Thumbnail {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            ffi::DwmUnregisterThumbnail(self.0);
        }
    }
}

/// The desktop's bar: in front of everything, hidden, or behind `front` (another program).
pub fn set_bar(bar: Hwnd, in_front: bool, hidden: bool, front: Hwnd) {
    #[cfg(windows)]
    unsafe {
        let keep = ffi::SWP_NOMOVE | ffi::SWP_NOSIZE | ffi::SWP_NOACTIVATE | ffi::SWP_ASYNCWINDOWPOS;
        ffi::ShowWindowAsync(bar, if hidden { ffi::SW_HIDE } else { ffi::SW_SHOWNOACTIVATE });
        if in_front {
            ffi::SetWindowPos(bar, ffi::HWND_TOPMOST, 0, 0, 0, 0, keep);
        } else if !hidden {
            ffi::SetWindowPos(bar, ffi::HWND_NOTOPMOST, 0, 0, 0, 0, keep);
            ffi::SetWindowPos(bar, front, 0, 0, 0, 0, keep);
        }
    }
    #[cfg(not(windows))]
    let _ = (bar, in_front, hidden, front);
}
