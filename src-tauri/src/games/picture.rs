//! A picture of the running game, for setting up its controls. Taken from its window on this PC:
//! that needs nothing from the phone, and shows exactly the display the touches go to.
//! Stays in memory; nothing is saved. Declared directly against Windows, like `desktop/win32.rs`.

use crate::desktop::win32::Hwnd;

/// Longest side of the picture: sharp enough to place controls, small enough for the phone link.
#[cfg(windows)]
const LONGEST: u32 = 1600;

/// The part of a window that shows a `display` of this size: (left, top, width, height).
/// scrcpy keeps the shape of the picture and puts it in the middle.
fn shown_part(window: (u32, u32), display: Option<(u32, u32)>) -> (u32, u32, u32, u32) {
    let (w, h) = (window.0 as f64, window.1 as f64);
    let Some((dw, dh)) = display.map(|(a, b)| (a as f64, b as f64)).filter(|(a, b)| *a > 0.0 && *b > 0.0) else {
        return (0, 0, window.0, window.1);
    };
    let f = (w / dw).min(h / dh);
    let (pw, ph) = ((dw * f).round().min(w), (dh * f).round().min(h));
    // Less than a rounding error of black bars.
    if w - pw <= 2.0 && h - ph <= 2.0 {
        return (0, 0, window.0, window.1);
    }
    (((w - pw) / 2.0) as u32, ((h - ph) / 2.0) as u32, pw as u32, ph as u32)
}

#[cfg(windows)]
fn scaled((w, h): (u32, u32)) -> (u32, u32) {
    let f = (LONGEST as f64 / w.max(h) as f64).min(1.0);
    (((w as f64 * f) as u32).max(1), ((h as f64 * f) as u32).max(1))
}

/// JPEG of what the window shows. `display`: size of the game's display, to leave out black bars.
#[cfg(windows)]
pub fn jpeg(window: Hwnd, display: Option<(u32, u32)>) -> Result<Vec<u8>, String> {
    use crate::desktop::win32;
    if !win32::is_window(window) || win32::is_minimized(window) {
        return Err("Open the game's window first; it must not be minimized.".into());
    }
    let (w, h) = win32::client_size(window).ok_or("The game's window has no picture yet.")?;
    let failed = || "Couldn't take a picture of the game.".to_string();
    let (x, y, pw, ph) = shown_part((w as u32, h as u32), display);
    let (sw, sh) = scaled((pw, ph));
    let whole = gdi::Canvas::new(w, h).ok_or_else(failed)?;
    if !whole.print(window) {
        return Err(failed());
    }
    let part = gdi::Canvas::new(sw as i32, sh as i32).ok_or_else(failed)?;
    part.draw(&whole, [x, y, pw, ph].map(|v| v as i32));
    part.jpeg().ok_or_else(failed)
}

#[cfg(not(windows))]
pub fn jpeg(_window: Hwnd, display: Option<(u32, u32)>) -> Result<Vec<u8>, String> {
    let _ = shown_part((1, 1), display);
    Err("This works on Windows only.".into())
}

#[cfg(windows)]
#[allow(non_snake_case)]
mod gdi {
    use super::Hwnd;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    type Handle = *mut c_void;

    #[repr(C)]
    struct StartupInput {
        version: u32,
        debug_callback: *const c_void,
        suppress_background_thread: i32,
        suppress_external_codecs: i32,
    }

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);

    /// `image/jpeg`: {557CF401-1A04-11D3-9A73-0000F81EF32E}
    const JPEG: Guid = Guid(0x557C_F401, 0x1A04, 0x11D3, [0x9A, 0x73, 0, 0, 0xF8, 0x1E, 0xF3, 0x2E]);

    #[link(name = "user32")]
    extern "system" {
        fn GetDC(h: Hwnd) -> Handle;
        fn ReleaseDC(h: Hwnd, dc: Handle) -> i32;
        fn PrintWindow(h: Hwnd, dc: Handle, flags: u32) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: Handle) -> Handle;
        fn CreateCompatibleBitmap(dc: Handle, w: i32, h: i32) -> Handle;
        fn SelectObject(dc: Handle, object: Handle) -> Handle;
        fn DeleteObject(object: Handle) -> i32;
        fn DeleteDC(dc: Handle) -> i32;
        fn SetStretchBltMode(dc: Handle, mode: i32) -> i32;
        fn SetBrushOrgEx(dc: Handle, x: i32, y: i32, old: Handle) -> i32;
        fn StretchBlt(to: Handle, x: i32, y: i32, w: i32, h: i32, from: Handle, fx: i32, fy: i32, fw: i32, fh: i32, how: u32) -> i32;
        #[cfg(test)]
        fn SetPixel(dc: Handle, x: i32, y: i32, color: u32) -> u32;
    }
    #[link(name = "gdiplus")]
    extern "system" {
        fn GdiplusStartup(token: *mut usize, input: *const StartupInput, output: *mut c_void) -> i32;
        fn GdiplusShutdown(token: usize);
        fn GdipCreateBitmapFromHBITMAP(bitmap: Handle, palette: Handle, out: *mut Handle) -> i32;
        fn GdipSaveImageToStream(image: Handle, stream: Handle, encoder: *const Guid, options: *const c_void) -> i32;
        fn GdipDisposeImage(image: Handle) -> i32;
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CreateStreamOnHGlobal(memory: Handle, delete_on_release: i32, out: *mut Handle) -> i32;
        fn GetHGlobalFromStream(stream: Handle, out: *mut Handle) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(memory: Handle) -> *const u8;
        fn GlobalUnlock(memory: Handle) -> i32;
        fn GlobalSize(memory: Handle) -> usize;
    }

    const PW_CLIENTONLY: u32 = 1;
    /// Also what a program draws with the graphics card.
    const PW_RENDERFULLCONTENT: u32 = 2;
    const HALFTONE: i32 = 4;
    const SRCCOPY: u32 = 0x00CC_0020;

    /// A picture in memory that can be drawn on.
    pub struct Canvas {
        dc: Handle,
        bitmap: Handle,
        before: Handle,
        size: (i32, i32),
    }

    impl Canvas {
        pub fn new(w: i32, h: i32) -> Option<Self> {
            // SAFETY: plain GDI calls; every handle is checked and freed in `drop`.
            unsafe {
                let screen = GetDC(0);
                if screen.is_null() {
                    return None;
                }
                let dc = CreateCompatibleDC(screen);
                let bitmap = CreateCompatibleBitmap(screen, w, h);
                ReleaseDC(0, screen);
                if dc.is_null() || bitmap.is_null() {
                    DeleteObject(bitmap);
                    DeleteDC(dc);
                    return None;
                }
                Some(Self { dc, bitmap, before: SelectObject(dc, bitmap), size: (w, h) })
            }
        }

        pub fn print(&self, window: Hwnd) -> bool {
            // SAFETY: a window that is gone makes the call fail, nothing else.
            unsafe { PrintWindow(window, self.dc, PW_CLIENTONLY | PW_RENDERFULLCONTENT) != 0 }
        }

        /// Fills this canvas with a part (x, y, width, height) of another one.
        pub fn draw(&self, from: &Canvas, [x, y, w, h]: [i32; 4]) {
            // SAFETY: both canvases are alive.
            unsafe {
                SetStretchBltMode(self.dc, HALFTONE);
                SetBrushOrgEx(self.dc, 0, 0, null_mut());
                StretchBlt(self.dc, 0, 0, self.size.0, self.size.1, from.dc, x, y, w, h, SRCCOPY);
            }
        }

        #[cfg(test)]
        pub fn dot(&self, x: i32, y: i32, color: u32) {
            unsafe { SetPixel(self.dc, x, y, color) };
        }

        pub fn jpeg(self) -> Option<Vec<u8>> {
            // SAFETY: GDI+ is started for just this call; the bitmap must not be selected while it reads it.
            unsafe {
                SelectObject(self.dc, self.before);
                let input = StartupInput { version: 1, debug_callback: null(), suppress_background_thread: 0, suppress_external_codecs: 0 };
                let mut token = 0;
                if GdiplusStartup(&mut token, &input, null_mut()) != 0 {
                    return None;
                }
                let mut image = null_mut();
                let bytes = if GdipCreateBitmapFromHBITMAP(self.bitmap, null_mut(), &mut image) == 0 {
                    let bytes = save(image);
                    GdipDisposeImage(image);
                    bytes
                } else {
                    None
                };
                GdiplusShutdown(token);
                bytes
            }
        }
    }

    impl Drop for Canvas {
        fn drop(&mut self) {
            // SAFETY: made in `new`, freed once.
            unsafe {
                SelectObject(self.dc, self.before);
                DeleteObject(self.bitmap);
                DeleteDC(self.dc);
            }
        }
    }

    unsafe fn save(image: Handle) -> Option<Vec<u8>> {
        let mut stream = null_mut();
        if CreateStreamOnHGlobal(null_mut(), 1, &mut stream) != 0 {
            return None;
        }
        let mut memory = null_mut();
        let mut bytes = None;
        if GdipSaveImageToStream(image, stream, &JPEG, null()) == 0 && GetHGlobalFromStream(stream, &mut memory) == 0 {
            let start = GlobalLock(memory);
            if !start.is_null() {
                let all = std::slice::from_raw_parts(start, GlobalSize(memory));
                // The memory is larger than the file: it ends with the JPEG end mark.
                bytes = all.windows(2).rposition(|m| m == [0xFF, 0xD9]).map(|end| all[..end + 2].to_vec());
                GlobalUnlock(memory);
            }
        }
        // IUnknown::Release is the third function of every COM object; it frees the memory too.
        let functions = *(stream as *const *const unsafe extern "system" fn(Handle) -> u32);
        (*functions.add(2))(stream);
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_out_the_black_bars() {
        assert_eq!(shown_part((1000, 500), Some((2000, 1000))), (0, 0, 1000, 500));
        assert_eq!(shown_part((1001, 500), Some((2000, 1000))), (0, 0, 1001, 500));
        assert_eq!(shown_part((1200, 500), Some((2000, 1000))), (100, 0, 1000, 500));
        assert_eq!(shown_part((1000, 700), Some((2000, 1000))), (0, 100, 1000, 500));
        assert_eq!(shown_part((1000, 700), None), (0, 0, 1000, 700));
    }

    #[cfg(windows)]
    #[test]
    fn makes_a_small_jpeg() {
        assert_eq!(scaled((3200, 1000)), (1600, 500));
        assert_eq!(scaled((300, 100)), (300, 100));
        let big = gdi::Canvas::new(3200, 1000).unwrap();
        for i in 0..1000 {
            big.dot(i, i, 0x00FF_FFFF);
        }
        let small = gdi::Canvas::new(1600, 500).unwrap();
        small.draw(&big, [0, 0, 3200, 1000]);
        let jpeg = small.jpeg().unwrap();
        assert!(jpeg.starts_with(&[0xFF, 0xD8, 0xFF]) && jpeg.ends_with(&[0xFF, 0xD9]));
        assert!(jpeg.len() > 1000 && jpeg.len() < 400_000, "{}", jpeg.len());
        // Frame header: height and width.
        let sof = jpeg.windows(2).position(|m| m == [0xFF, 0xC0]).unwrap();
        assert_eq!(&jpeg[sof + 5..sof + 9], &[0x01, 0xF4, 0x06, 0x40]);
    }
}
