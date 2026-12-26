//! What the phone knows about games: which apps are games, and how big the display of a game is.

use crate::adb;
use crate::apps::{is_package_name, is_serial};
use std::collections::HashSet;
use std::time::Duration;

/// `ApplicationInfo.CATEGORY_GAME`, and the older flag `FLAG_IS_GAME`.
const CATEGORY_GAME: &str = "category=0";
const FLAG_IS_GAME: u32 = 1 << 25;

/// Every app that can be opened, with all Android knows about it; only the needed lines are sent.
const LIST_APPS: &str = "cmd package query-activities -a android.intent.action.MAIN \
    -c android.intent.category.LAUNCHER | grep -E 'ApplicationInfo:|packageName=|category=|flags=0x'";

/// The apps that call themselves games.
pub async fn games(serial: &str) -> Result<HashSet<String>, String> {
    if !is_serial(serial) {
        return Err("That phone isn't connected any more.".into());
    }
    let args = ["-s", serial, "shell", LIST_APPS];
    Ok(parse_games(&adb::adb_with_timeout(&args, Duration::from_secs(20)).await?))
}

/// Each app is described twice: its activity first, then "ApplicationInfo:" with the category.
fn parse_games(text: &str) -> HashSet<String> {
    let mut games = HashSet::new();
    let mut app: Option<&str> = None;
    let mut in_app = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with("ApplicationInfo:") {
            (in_app, app) = (true, None);
        } else if let Some(name) = line.strip_prefix("packageName=") {
            // A second name is the activity of the next app.
            in_app = in_app && app.is_none();
            app = in_app.then_some(name).filter(|n| is_package_name(n));
        } else if let Some(name) = app.filter(|_| in_app) {
            let flags = line.split("flags=0x").nth(1).and_then(|f| f.split(' ').next());
            let old_flag = flags.and_then(|f| u32::from_str_radix(f, 16).ok()).is_some_and(|f| f & FLAG_IS_GAME != 0);
            // "privateFlags=0x" has a capital F; an activity's own flags come before its app.
            if line == CATEGORY_GAME || old_flag {
                games.insert(name.to_string());
            }
        }
    }
    games
}

/// Size in pixels of the display `id` as it is turned now. `tall`: the game's window on the PC is
/// higher than wide; only used when the phone tells no more than the size it was made with.
pub async fn display_size(serial: &str, id: i32, tall: bool) -> Option<(u32, u32)> {
    let command = format!("dumpsys window displays | grep -E 'Display: mDisplayId=| cur='; wm size -d {id}");
    parse_size(&adb::shell(serial, &[&command]).await.ok()?, id, tall)
}

fn parse_size(text: &str, id: i32, tall: bool) -> Option<(u32, u32)> {
    let size = |s: &str| -> Option<(u32, u32)> {
        let (w, h) = s.split_whitespace().next()?.split_once('x')?;
        let size = (w.parse().ok()?, h.parse().ok()?);
        (size.0 > 0 && size.1 > 0).then_some(size)
    };
    let mut here = false;
    for line in text.lines() {
        if let Some(n) = line.split("Display: mDisplayId=").nth(1) {
            here = n.split(|c: char| !c.is_ascii_digit()).next()?.parse() == Ok(id);
        } else if here {
            if let Some(found) = line.split(" cur=").nth(1).and_then(size) {
                return Some(found);
            }
        }
    }
    let (w, h) = text.lines().rev().find_map(|l| size(l.split(" size:").nth(1)?))?;
    Some(if tall { (w.min(h), w.max(h)) } else { (w.max(h), w.min(h)) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_games_by_category_and_by_the_old_flag() {
        let text = "\
      packageName=com.king.candy
      ApplicationInfo:
        packageName=com.king.candy
        uid=10311 flags=0x3088be44 privateFlags=0x8c001100 theme=0x7f130006
        category=0
      packageName=com.whatsapp
      ApplicationInfo:
        packageName=com.whatsapp
        uid=10290 flags=0x30c8be44 privateFlags=0xc001000 theme=0x7f1402a9
        category=4
      packageName=com.old.game
      ApplicationInfo:
        packageName=com.old.game
        uid=10312 flags=0x3288be44 privateFlags=0x8c001100 theme=0x0
      packageName=com.no.category
      ApplicationInfo:
        packageName=com.no.category
        uid=10313 flags=0x3088be44 privateFlags=0xff000000 theme=0x0\r
";
        assert_eq!(parse_games(text), HashSet::from(["com.king.candy".to_string(), "com.old.game".to_string()]));
        assert!(parse_games("").is_empty());
        assert!(parse_games("cmd: Can't find service: package").is_empty());
    }

    #[test]
    fn reads_the_size_of_the_right_display() {
        let text = "  Display: mDisplayId=2 (organized)\n    init=1x2 160dpi cur=1x2 app=1x2\n\
                    \x20 Display: mDisplayId=24 (organized)\n\
                    \x20   init=1272x2800 476dpi mMinSizeOfResizeableTaskDp=220 cur=2800x1272 app=2800x1272 rng=1272x1272-2800x2800\n\
                    \x20 Display: mDisplayId=0 (organized)\n    init=1272x2800 560dpi cur=1272x2800 app=1272x2800\n\
                    Physical size: 1272x2800\n";
        assert_eq!(parse_size(text, 24, true), Some((2800, 1272)));
        assert_eq!(parse_size(text, 0, true), Some((1272, 2800)));
    }

    #[test]
    fn falls_back_to_the_size_the_display_was_made_with() {
        assert_eq!(parse_size("Physical size: 1272x2800\r\n", 24, false), Some((2800, 1272)));
        assert_eq!(parse_size("Physical size: 1272x2800\n", 24, true), Some((1272, 2800)));
        assert_eq!(parse_size("", 24, true), None);
    }
}
