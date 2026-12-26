//! The small live picture of an app window above its button in the bar.
//!
//! Windows draws it itself, the same way as in its own taskbar, so nothing is copied. A minimised
//! window shows how it looked last.

use super::{current, cut_bar};
use crate::desktop::win32::{self, Rect};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

/// A place in the bar's window, in its real pixels.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub struct Place {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

impl From<Place> for Rect {
    fn from(p: Place) -> Rect {
        Rect { left: p.left, top: p.top, right: p.left + p.width, bottom: p.top + p.height }
    }
}

struct Shown {
    window: String,
    picture: win32::Thumbnail,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);

fn shown() -> std::sync::MutexGuard<'static, Option<Shown>> {
    SHOWN.lock().unwrap_or_else(|p| p.into_inner())
}

/// Starts a preview, still unseen. Returns how big the window's content is.
pub fn prepare(window: &str) -> Result<Size, String> {
    let d = current().ok_or("The desktop isn't open.")?;
    let h = crate::desktop::hwnd_of(window).ok_or("That window is still opening.")?;
    let mut now = shown();
    if now.as_ref().is_none_or(|s| s.window != window) {
        *now = None;
        let picture = win32::Thumbnail::new(d.bar, h).ok_or("Windows can't show a preview of this window.")?;
        *now = Some(Shown { window: window.into(), picture });
    }
    let size = now.as_ref().and_then(|s| s.picture.size());
    let (width, height) = size.ok_or("Windows can't show a preview of this window.")?;
    Ok(Size { width, height })
}

/// Shows it. `card` is what the bar draws around the picture, it gets the mouse.
pub fn show(window: &str, card: Place, picture: Place) {
    let Some(d) = current() else { return };
    let now = shown();
    let Some(s) = now.as_ref().filter(|s| s.window == window) else { return };
    // Down to the bar, so that the way from the button to the card isn't a gap.
    cut_bar(d, false, Some(Rect { bottom: d.screen.height(), ..card.into() }));
    s.picture.place(picture.into());
}

/// `whole`: the bar shows something else now, so its window stays as it is.
pub fn hide(whole: bool) {
    if shown().take().is_some() && !whole {
        if let Some(d) = current() {
            cut_bar(d, false, None);
        }
    }
}
