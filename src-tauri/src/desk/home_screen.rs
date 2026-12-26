//! Reads the phone's own home screen: which app is where on which page, the widgets, and the
//! apps at the bottom.
//!
//! Android has no way to ask for this, but the launcher writes all of it into its debug report
//! (`dumpsys activity`), also while the phone is locked. The report is made for its developers:
//! this knows the one of OnePlus, Oppo and Realme phones and gives up politely on others.

use crate::adb;
use crate::files::exec_out;
use glide_core::overlay::COMPANION_PACKAGE;
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Kind {
    App { app: String },
    /// `provider` is Android's name for one kind of widget: package/class.
    Widget { app: String, provider: String },
    /// The launcher's own clock and weather card. It isn't a real widget, so nobody else can show it.
    Clock,
}

/// Position and size in places of the phone's grid.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Item {
    #[serde(flatten)]
    pub kind: Kind,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeScreen {
    pub pages: Vec<Vec<Item>>,
    /// Package names at the bottom, left to right.
    pub pinned: Vec<String>,
    /// Folders and cards that can't be copied.
    pub skipped: usize,
}

pub async fn read(serial: &str) -> Result<HomeScreen, String> {
    let home = adb::shell(serial, &["cmd", "package", "resolve-activity", "--brief", "-a", "android.intent.action.MAIN", "-c", "android.intent.category.HOME"]).await?;
    let launcher = home.lines().rev().find_map(|l| l.trim().split_once('/')).map(|(package, _)| package.to_string());
    let launcher = launcher.filter(|p| p.chars().all(|c| c.is_ascii_alphanumeric() || "._".contains(c))).ok_or("Couldn't find your phone's home screen.")?;
    let report = adb::shell(serial, &["dumpsys", "activity", &launcher]).await?;
    if !report.contains("View Hierarchy") && !report.contains("CellLayout{") {
        return Err("Your phone's home screen isn't running. Press the home button on your phone once, then try again.".into());
    }
    let found = parse(&report);
    if found.pages.is_empty() && found.pinned.is_empty() {
        return Err("MiroGlide can't read the home screen of this phone. You can arrange the icons here yourself.".into());
    }
    Ok(found)
}

/// The home screen's picture. Only adb may read it, so the companion app's helper runs with adb's rights.
pub async fn wallpaper(serial: &str) -> Result<Vec<u8>, String> {
    let script = format!(
        "CLASSPATH=$(pm path {COMPANION_PACKAGE} | head -n 1 | cut -d: -f2) app_process / com.mirrorforge.companion.desk.WallpaperReader 2>/dev/null"
    );
    exec_out(serial, &script, Duration::from_secs(20)).await
}

/// The text after `start`, up to the first of `ends`.
fn after<'a>(line: &'a str, start: &str, ends: &[char]) -> Option<&'a str> {
    let rest = &line[line.find(start)? + start.len()..];
    Some(rest[..rest.find(ends).unwrap_or(rest.len())].trim())
}

fn pair(line: &str, start: &str) -> Option<(u32, u32)> {
    let (a, b) = after(line, start, &[')'])?.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// A view's bounds: the ` 0,318-1160,954 ` behind its flags.
fn bounds(line: &str) -> Option<[i32; 4]> {
    after(line, "{", &['}'])?.split_whitespace().find_map(|word| {
        // Views left of the page start with a minus.
        let cut = word.get(1..)?.find('-')? + 1;
        let point = |s: &str| s.split_once(',').and_then(|(x, y)| Some((x.parse::<i32>().ok()?, y.parse::<i32>().ok()?)));
        let ((l, t), (r, b)) = (point(&word[..cut])?, point(&word[cut + 1..])?);
        Some([l, t, r, b])
    })
}

fn component(line: &str, start: &str) -> Option<(String, String)> {
    let full = after(line, start, &['}'])?;
    let (package, _) = full.split_once('/')?;
    Some((package.to_string(), full.to_string()))
}

/// A widget or card: the report tells only where it is drawn.
struct Drawn {
    page: u32,
    kind: Option<Kind>,
    at: [i32; 4],
}

fn parse(report: &str) -> HomeScreen {
    let mut order: Vec<u32> = Vec::new();
    let mut pages: BTreeMap<u32, Vec<Item>> = BTreeMap::new();
    let mut pinned: Vec<(u32, String)> = Vec::new();
    let mut drawn: Vec<Drawn> = Vec::new();
    let mut cell: Option<(f32, f32)> = None;
    let mut page = None;
    let mut seen = HashSet::new();
    let mut skipped = 0;

    for line in report.lines() {
        if line.contains("CellLayout{") {
            page = after(line, "screenId=", &[',', ' ']).and_then(|n| n.parse().ok());
            if let Some(p) = page.filter(|p| !order.contains(p)) {
                order.push(p);
            }
        } else if line.contains("Hotseat{") {
            page = None;
        } else if let Some(info) = line.find("Info(id=").map(|i| &line[i..]) {
            let Some(id) = after(info, "id=", &[' ']) else { continue };
            let place = after(info, "container=", &[' ']);
            if !matches!(place, Some("desktop" | "hotseat")) || !seen.insert(id.to_string()) {
                continue;
            }
            // Only the phone owner's apps: the others can't be opened from here.
            let own = after(info, "UserHandle{", &['}']).is_none_or(|u| u == "0");
            let app = component(info, "targetComponent=ComponentInfo{").filter(|_| own);
            let usable = matches!(after(info, "type=", &[' ']), Some("APP" | "VIEW_CONTAINER"));
            let (Some((app, _)), true, Some((x, y))) = (app, usable, pair(info, " cell(")) else {
                skipped += 1;
                continue;
            };
            if place == Some("hotseat") {
                pinned.push((x, app));
                continue;
            }
            let (w, h) = pair(info, " span(").unwrap_or((1, 1));
            if let Some([l, t, r, b]) = bounds(line).filter(|_| w > 0 && h > 0) {
                cell.get_or_insert(((r - l) as f32 / w as f32, (b - t) as f32 / h as f32));
            }
            if let Some(p) = after(info, " screen=", &[' ']).and_then(|n| n.parse().ok()) {
                pages.entry(p).or_default().push(Item { kind: Kind::App { app }, x, y, w, h });
            }
        } else if let Some(page) = page {
            let widget = line.contains("AppWidgetHostView{").then(|| component(line, "componentName=ComponentInfo{")).flatten();
            let card = line.contains(".card.TitleCardView{");
            if widget.is_none() && !card {
                continue;
            }
            let title = after(line, "title=", &[',']).unwrap_or_default().to_lowercase();
            let kind = match widget {
                Some((app, provider)) => Some(Kind::Widget { app, provider }),
                None => (title.contains("clock") || title.contains("weather")).then_some(Kind::Clock),
            };
            if let Some(at) = bounds(line) {
                drawn.push(Drawn { page, kind, at });
            }
        }
    }

    // OnePlus: 4 x 6 on a page about 1160 x 1908.
    let (cw, ch) = cell.filter(|(w, h)| *w > 1.0 && *h > 1.0).unwrap_or((290.0, 318.0));
    for d in drawn {
        let Some(kind) = d.kind else {
            skipped += 1;
            continue;
        };
        let part = |a: i32, size: f32| (a.max(0) as f32 / size).round() as u32;
        let [l, t, r, b] = d.at;
        pages.entry(d.page).or_default().push(Item { kind, x: part(l, cw), y: part(t, ch), w: part(r - l, cw).max(1), h: part(b - t, ch).max(1) });
    }
    pinned.sort_by_key(|(x, _)| *x);
    HomeScreen {
        pages: order.iter().filter_map(|p| pages.remove(p)).collect(),
        pinned: pinned.into_iter().map(|(_, app)| app).collect(),
        skipped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "
  com.android.launcher3.OplusCellLayout{9302cb5 V.ED..... ........ 0,247-1272,2155 alpha=1.0 viewInfo = }, screenId=4, alpha=1.0
    com.android.launcher3.OplusBubbleTextView{868d79f VFED..CL. ........ 0,0-580,636 #154 alpha=1.0 viewInfo = }, textAlpha =1.0,Tag={WorkspaceItemInfo(id=340 type=APP container=desktop targetComponent=ComponentInfo{com.game/com.game.Main} screen=4 isVertical=true cell(0,0) anotherCell(-1,-1) hCell(-1,-1) span(2,2) minSpan(1,1) user=UserHandle{0} title=Game hash=1
    com.android.launcher3.OplusBubbleTextView{205f4a VFED..CL. ........ 580,318-870,954 #134 alpha=1.0 viewInfo = }, Tag={WorkspaceItemInfo(id=308 type=APP container=desktop targetComponent=ComponentInfo{com.chat/com.chat.Main} screen=4 isVertical=true cell(2,1) anotherCell(-1,-1) span(1,2) user=UserHandle{0} title=Chat hash=1
    com.android.launcher3.folder.FolderIcon{205f4b VFED..CL. ........ 870,0-1160,318 #135 }, Tag={FolderInfo(id=309 type=FOLDER container=desktop screen=4 cell(3,0) span(1,1) user=UserHandle{0} title=Stuff
    com.android.launcher3.OplusBubbleTextView{205f4c VFED..CL. ........ 870,318-1160,636 #136 }, Tag={WorkspaceItemInfo(id=310 type=APP container=desktop targetComponent=ComponentInfo{com.chat/com.chat.Main} screen=4 cell(3,1) span(1,1) user=UserHandle{999} title=Chat twin
  com.android.launcher3.OplusCellLayout{e0878f8 V.ED..... ........ 1273,247-2545,2155 alpha=0.0 viewInfo = }, screenId=5, alpha=0.0
    com.android.launcher3.viewcontainer.ShortcutContainer{95b885e VFE...CL. ........ 0,1590-580,1908 #14e }, info = [ShortcutContainerInfo(id=334 type=VIEW_CONTAINER container=desktop targetComponent=ComponentInfo{com.pay/com.pay.Main} screen=5 cell(0,5) span(2,1) title=Pay
      com.android.launcher3.OplusBubbleTextView{bee1bba VFED..C.. ........ 0,0-164,164 }, Tag={WorkspaceItemInfo(id=333 type=APP container=334 targetComponent=ComponentInfo{com.pay/com.pay.Main} screen=5 cell(-1,-1) span(1,1) title=Pay
    com.android.launcher3.widget.CustomLauncherAppWidgetHostView{2b75540 VFE....L. R....... 0,318-1160,954 #15e }, componentName=ComponentInfo{com.music/com.music.widget.Pocket}, spanX=4, spanY=2, widgetId=153
  com.android.launcher3.OplusCellLayout{b0ae436 V.ED..... ........ 2546,247-3818,2155 }, screenId=6, alpha=0.0
    com.android.launcher3.card.TitleCardView{d3a5b2f VFED...L. ........ 0,0-1160,636 #14b }, mCardBounds=Rect(26, 27 - 1134, 555), title=Weather clock, mCategory=1
    com.android.launcher3.card.TitleCardView{d3a5b30 VFED...L. ........ 0,636-1160,1272 #14c }, title=Steps, mCategory=1
  com.android.launcher3.OplusHotseat{ae8baa V.ED..... ........ 0,2436-1272,2709 app:id/hotseat }
    com.android.launcher3.OplusBubbleTextView{e4a8dc5 VFED..CL. ........ 290,0-580,273 #37 }, Tag={WorkspaceItemInfo(id=55 type=APP container=hotseat targetComponent=ComponentInfo{com.sms/com.sms.Main} screen=1 cell(1,0) span(1,1) user=UserHandle{0}
    com.android.launcher3.OplusBubbleTextView{9036e2f VFED..CL. ........ 0,0-290,273 #36 }, Tag={WorkspaceItemInfo(id=54 type=APP container=hotseat targetComponent=ComponentInfo{com.dial/com.dial.Main} screen=0 cell(0,0) span(1,1) user=UserHandle{0}
  Later in the report: WorkspaceItemInfo(id=54 type=APP container=hotseat targetComponent=ComponentInfo{com.dial/com.dial.Main} screen=0 cell(0,0) span(1,1)
";

    fn item(kind: Kind, x: u32, y: u32, w: u32, h: u32) -> Item {
        Item { kind, x, y, w, h }
    }

    #[test]
    fn reads_pages_widgets_and_the_bottom_row() {
        let app = |a: &str| Kind::App { app: a.into() };
        assert_eq!(
            parse(REPORT),
            HomeScreen {
                pages: vec![
                    vec![item(app("com.game"), 0, 0, 2, 2), item(app("com.chat"), 2, 1, 1, 2)],
                    vec![
                        item(app("com.pay"), 0, 5, 2, 1),
                        item(Kind::Widget { app: "com.music".into(), provider: "com.music/com.music.widget.Pocket".into() }, 0, 1, 4, 2),
                    ],
                    vec![item(Kind::Clock, 0, 0, 4, 2)],
                ],
                pinned: vec!["com.dial".into(), "com.sms".into()],
                skipped: 3, // the folder, the second user's app and the steps card
            }
        );
    }

    #[test]
    fn another_launcher_gives_nothing() {
        assert_eq!(parse("ACTIVITY some.launcher/.Home\n  View{12 V.E 0,0-10,10}\n"), HomeScreen::default());
    }

    #[test]
    fn bounds_may_be_negative() {
        assert_eq!(bounds("a.B{1f V.ED.. ... -1272,247-0,2155 #1 }"), Some([-1272, 247, 0, 2155]));
        assert_eq!(bounds("a.B{1f V.ED.. app:id/some-thing }"), None);
    }

    /// `HOME_REPORT=<file> cargo test real_report -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a saved report"]
    fn real_report() {
        let text = std::fs::read_to_string(std::env::var("HOME_REPORT").unwrap()).unwrap();
        println!("{:#?}", parse(&text));
    }
}
