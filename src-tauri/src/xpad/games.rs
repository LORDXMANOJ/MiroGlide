//! Which program is a PC game, and which game is running. Pure logic; the facts come from
//! `libraries.rs` (installed games) and `win32.rs` (the program in front).

use std::time::{Duration, Instant};

/// Never a game, even inside a game folder: browsers, video players, MiroGlide's own windows
/// (scrcpy shows the phone's apps), shops and Windows itself.
const NEVER: &[&str] = &[
    // browsers
    "arc", "brave", "browser", "chrome", "chromium", "comet", "dia", "duckduckgo", "firefox", "floorp", "iexplore",
    "librewolf", "msedge", "msedgewebview2", "opera", "opera_gx", "thorium", "vivaldi", "waterfox", "zen",
    // video and music players
    "jellyfinmediaplayer", "kmplayer", "kodi", "microsoft.media.player", "mpc-be", "mpc-be64", "mpc-hc", "mpc-hc64",
    "mpv", "mpvnet", "netflix", "plex", "plex htpc", "potplayer", "potplayer64", "potplayermini", "potplayermini64",
    "smplayer", "spotify", "stremio", "video.ui", "vlc", "wmplayer",
    // MiroGlide
    "adb", "miroglide", "scrcpy",
    // shops and Windows
    "applicationframehost", "epicgameslauncher", "explorer", "galaxyclient", "steam", "steamwebhelper", "xboxpcapp",
];

/// Helpers that lie beside a game.
const HELPERS: &[&str] = &["crashhandler", "crashpad", "crashreport", "redist", "dxsetup"];

/// Steam folders that hold no game.
const NOT_A_GAME: &[&str] = &["steam controller configs", "steamvr", "steamworks shared", "wallpaper_engine"];

/// Programs in different folders of the same game follow each other (launcher, then game).
const GONE_AFTER: Duration = Duration::from_secs(10);

/// Something installed by a shop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installed {
    /// Each folder in it is one game (Steam's `common`, `XboxGames`).
    Shelf(String),
    Game { folder: String, title: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub title: String,
    /// Its folder, or the program the user added. Lower case.
    pub place: String,
}

impl Game {
    /// Stands where Android games have their package name.
    pub fn package(&self) -> String {
        let name: String = self.title.to_lowercase().chars().filter(char::is_ascii_alphanumeric).collect();
        // Two games may be called alike, and a name may have no such letter at all.
        let hash = self.place.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
        format!("{PACKAGE_PREFIX}{name}{hash:08x}")
    }
}

/// Tells PC games from Android games in the phone's messages.
pub const PACKAGE_PREFIX: &str = "pc.";

fn parts(path: &str) -> Vec<&str> {
    path.trim_start_matches(r"\\?\").split(['\\', '/']).filter(|p| !p.is_empty()).collect()
}

/// What is left of `path` below `folder`.
fn below<'a>(path: &'a str, folder: &str) -> Option<Vec<&'a str>> {
    let (path, folder) = (parts(path), parts(folder));
    let inside = !folder.is_empty()
        && path.len() > folder.len()
        && folder.iter().zip(&path).all(|(a, b)| a.to_lowercase() == b.to_lowercase());
    inside.then(|| path[folder.len()..].to_vec())
}

pub fn same_path(a: &str, b: &str) -> bool {
    let lower = |p| parts(p).iter().map(|x| x.to_lowercase()).collect::<Vec<_>>();
    lower(a) == lower(b)
}

/// The program's name without ".exe".
pub fn name_of(exe: &str) -> &str {
    let file = parts(exe).last().copied().unwrap_or_default();
    match file.len().checked_sub(4).and_then(|at| file.split_at_checked(at)) {
        Some((name, end)) if end.eq_ignore_ascii_case(".exe") => name,
        _ => file,
    }
}

/// Browsers, video players, MiroGlide itself, shops: whatever folder they are in.
pub fn is_never_a_game(exe: &str) -> bool {
    NEVER.contains(&name_of(exe).to_lowercase().as_str())
}

fn is_helper(exe: &str) -> bool {
    let name = name_of(exe).to_lowercase();
    name.starts_with("unins") || HELPERS.iter().any(|h| name.contains(h))
}

/// The game this program belongs to, if it is one.
pub fn find(exe: &str, installed: &[Installed], added: &[String]) -> Option<Game> {
    if is_never_a_game(exe) {
        return None;
    }
    if added.iter().any(|a| same_path(a, exe)) {
        return Some(Game { title: name_of(exe).to_string(), place: exe.to_lowercase() });
    }
    if is_helper(exe) {
        return None;
    }
    let named = installed.iter().find_map(|i| match i {
        Installed::Game { folder, title } => {
            below(exe, folder).map(|_| Game { title: title.clone(), place: folder.to_lowercase() })
        }
        Installed::Shelf(_) => None,
    });
    let found = named.or_else(|| {
        installed.iter().find_map(|i| match i {
            Installed::Shelf(shelf) => below(exe, shelf).filter(|rest| rest.len() > 1).map(|rest| Game {
                title: rest[0].to_string(),
                place: format!("{}\\{}", shelf.trim_end_matches('\\'), rest[0]).to_lowercase(),
            }),
            Installed::Game { .. } => None,
        })
    })?;
    let folder = parts(&found.place).last().copied().unwrap_or_default();
    (!NOT_A_GAME.contains(&folder)).then_some(found)
}

/// The program in front, when it is a game.
#[derive(Debug, Clone)]
pub struct InFront {
    pub pid: u32,
    pub path: String,
    pub game: Game,
}

/// Remembers the running game until its programs have ended: Alt+Tab changes nothing.
#[derive(Default)]
pub struct Watch {
    game: Option<Game>,
    /// Programs of the game that were in front.
    programs: Vec<(u32, String)>,
    gone_since: Option<Instant>,
}

impl Watch {
    pub fn game(&self) -> Option<&Game> {
        self.game.as_ref()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// `keep`: the phone is playing this game now, so another one in front doesn't replace it.
    /// `path_of`: a running program's path. Returns whether the game changed.
    pub fn tick(&mut self, front: Option<InFront>, keep: bool, path_of: impl Fn(u32) -> Option<String>, now: Instant) -> bool {
        let before = self.game.clone();
        // The path too: Windows gives a number again to another program.
        self.programs.retain(|(pid, path)| path_of(*pid).as_ref() == Some(path));
        if !self.programs.is_empty() {
            self.gone_since = None;
        }
        if let Some(front) = front {
            let same = self.game.as_ref().is_some_and(|g| g.place == front.game.place);
            if !same && !(keep && !self.programs.is_empty()) {
                self.clear();
                self.game = Some(front.game.clone());
            }
            if self.game.as_ref().is_some_and(|g| g.place == front.game.place) {
                self.gone_since = None;
                if !self.programs.iter().any(|(pid, _)| *pid == front.pid) {
                    self.programs.push((front.pid, front.path));
                }
            }
        }
        if self.game.is_some() && self.programs.is_empty() {
            let since = *self.gone_since.get_or_insert(now);
            if now.saturating_duration_since(since) >= GONE_AFTER {
                self.clear();
            }
        }
        self.game != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn installed() -> Vec<Installed> {
        vec![
            Installed::Shelf(r"D:\SteamLibrary\steamapps\common".into()),
            Installed::Game { folder: r"D:\SteamLibrary\steamapps\common\HL2".into(), title: "Half-Life 2".into() },
            Installed::Game { folder: r"C:\Program Files\Epic Games\Rocket\".into(), title: "Rocket".into() },
            Installed::Shelf(r"C:\XboxGames".into()),
        ]
    }

    fn title(exe: &str) -> Option<String> {
        find(exe, &installed(), &[]).map(|g| g.title)
    }

    #[test]
    fn a_program_in_a_library_folder_is_a_game() {
        assert_eq!(title(r"d:\steamlibrary\SteamApps\common\hl2\bin\hl2.exe").as_deref(), Some("Half-Life 2"));
        assert_eq!(title(r"D:\SteamLibrary\steamapps\common\Portal\portal.exe").as_deref(), Some("Portal"));
        assert_eq!(title(r"C:\Program Files\Epic Games\Rocket\Binaries\Win64\r.exe").as_deref(), Some("Rocket"));
        assert_eq!(title(r"C:\XboxGames\Forza\Content\forza.exe").as_deref(), Some("Forza"));
    }

    #[test]
    fn programs_elsewhere_are_not() {
        assert_eq!(title(r"C:\Windows\notepad.exe"), None);
        // same start of the name, another folder
        assert_eq!(title(r"C:\XboxGamesTools\x\y.exe"), None);
        // directly on the shelf, not in a game's folder
        assert_eq!(title(r"C:\XboxGames\tool.exe"), None);
        assert_eq!(title(r"D:\SteamLibrary\steamapps\common\SteamVR\bin\vr.exe"), None);
        assert_eq!(title(""), None);
    }

    #[test]
    fn browsers_players_and_our_own_windows_never_count() {
        for exe in ["chrome.exe", "msedge.exe", "Firefox.EXE", "vlc.exe", "mpc-hc64.exe", "miroglide.exe", "scrcpy.exe"] {
            let path = format!(r"C:\XboxGames\Any\{exe}");
            assert_eq!(find(&path, &installed(), &[path.clone()]), None, "{exe}");
        }
    }

    #[test]
    fn helpers_beside_a_game_do_not_count() {
        assert_eq!(title(r"C:\XboxGames\A\UnityCrashHandler64.exe"), None);
        assert_eq!(title(r"C:\XboxGames\A\unins000.exe"), None);
    }

    #[test]
    fn the_user_can_add_a_game() {
        let added = [r"E:\Old Games\Quake\quake.exe".to_string()];
        let game = find(r"e:\old games\quake\QUAKE.exe", &[], &added).unwrap();
        assert_eq!(game.title, "QUAKE");
        assert_eq!(find(r"E:\Old Games\Quake\other.exe", &[], &added), None);
    }

    #[test]
    fn package_names_are_stable_and_different() {
        let game = |title: &str, place: &str| Game { title: title.into(), place: place.into() }.package();
        assert_eq!(game("Half-Life 2", "a"), game("Half-Life 2", "a"));
        assert!(game("Half-Life 2", "a").starts_with("pc.halflife2"));
        assert_ne!(game("原神", "a"), game("原神", "b"));
    }

    fn front(pid: u32, name: &str) -> Option<InFront> {
        let game = Game { title: name.into(), place: name.into() };
        Some(InFront { pid, path: format!("{name}{pid}"), game })
    }

    #[test]
    fn alt_tab_keeps_the_game_and_its_end_takes_it_back() {
        let (mut w, t) = (Watch::default(), Instant::now());
        let after = |s| t + Duration::from_secs(s);
        let running = |pid| Some(format!("a{pid}"));
        assert!(w.tick(front(1, "a"), false, running, t));
        assert!(!w.tick(None, false, running, after(600))); // on the desktop for ten minutes
        assert_eq!(w.game().unwrap().title, "a");
        assert!(!w.tick(None, false, |_| None, after(601)));
        assert!(w.tick(None, false, |_| None, after(612)));
        assert!(w.game().is_none());
    }

    #[test]
    fn a_launcher_that_starts_the_game_and_ends_is_one_game() {
        let (mut w, t) = (Watch::default(), Instant::now());
        let after = |s| t + Duration::from_secs(s);
        w.tick(front(1, "a"), false, |_| Some("a1".into()), t);
        assert!(!w.tick(None, false, |_| None, after(1)));
        assert!(!w.tick(front(2, "a"), false, |_| None, after(8)));
        assert!(!w.tick(None, false, |p| (p == 2).then(|| "a2".into()), after(60)));
    }

    #[test]
    fn a_number_used_again_is_not_the_game() {
        let (mut w, t) = (Watch::default(), Instant::now());
        w.tick(front(1, "a"), false, |_| Some("a1".into()), t);
        w.tick(None, false, |_| Some("notepad".into()), t);
        assert!(w.tick(None, false, |_| Some("notepad".into()), t + GONE_AFTER));
    }

    #[test]
    fn another_game_in_front_takes_over_unless_the_phone_is_playing() {
        let (mut w, t) = (Watch::default(), Instant::now());
        let running = |pid| Some(format!("{}{pid}", if pid == 1 { "a" } else { "b" }));
        w.tick(front(1, "a"), false, running, t);
        assert!(!w.tick(front(2, "b"), true, running, t));
        assert_eq!(w.game().unwrap().title, "a");
        assert!(w.tick(front(2, "b"), false, running, t));
        assert_eq!(w.game().unwrap().title, "b");
    }
}
