//! The games the shops have installed, read from their own lists. Nothing is written.
//!
//! - Steam: `libraryfolders.vdf` (folders) and `appmanifest_*.acf` (names)
//! - Epic: `*.item` files of the launcher
//! - GOG: registry
//! - Xbox: `.GamingRoot` on each disk, which names the games folder

use super::games::Installed;
use super::win32::{self, HKCU, HKLM};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// Lists are small; anything bigger isn't one.
const MAX_FILE: u64 = 4 * 1024 * 1024;

pub fn read() -> Vec<Installed> {
    let mut all = steam();
    all.extend(epic());
    all.extend(gog());
    all.extend(xbox());
    all
}

fn read_file(path: &Path) -> Option<Vec<u8>> {
    let meta = fs::metadata(path).ok()?;
    (meta.is_file() && meta.len() <= MAX_FILE).then(|| fs::read(path).ok())?
}

fn read_text(path: &Path) -> Option<String> {
    read_file(path).map(|b| String::from_utf8_lossy(&b).into_owned())
}

fn files_in(folder: &Path, start: &str, end: &str) -> Vec<PathBuf> {
    let fits = |p: &PathBuf| {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        name.starts_with(start) && name.ends_with(end)
    };
    fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(fits).collect()
}

fn text(path: PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

// ----- Steam -----

fn steam() -> Vec<Installed> {
    let root = win32::registry_text(HKCU, r"Software\Valve\Steam", "SteamPath")
        .or_else(|| win32::registry_text(HKLM, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"));
    let Some(root) = root else { return Vec::new() };
    let list = read_text(&Path::new(&root).join("steamapps").join("libraryfolders.vdf")).unwrap_or_default();
    let mut folders = steam_folders(&list);
    folders.push(root); // older lists leave it out
    let mut all = Vec::new();
    for folder in folders {
        let apps = Path::new(&folder).join("steamapps");
        let common = apps.join("common");
        all.extend(files_in(&apps, "appmanifest_", ".acf").iter().filter_map(|f| {
            let (title, dir) = steam_game(&read_text(f)?)?;
            Some(Installed::Game { folder: text(common.join(dir)), title })
        }));
        all.push(Installed::Shelf(text(common)));
    }
    all
}

#[derive(Debug, PartialEq)]
enum Token {
    Text(String),
    Bracket,
}

/// Valve's text format: `"key" "value"` and `"key" { … }`.
fn tokens(vdf: &str) -> Vec<Token> {
    let mut all = Vec::new();
    let mut chars = vdf.chars();
    while let Some(c) = chars.next() {
        match c {
            '{' | '}' => all.push(Token::Bracket),
            '"' => {
                let mut word = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => word.extend(chars.next()),
                        c => word.push(c),
                    }
                }
                all.push(Token::Text(word));
            }
            _ => {}
        }
    }
    all
}

fn pairs(vdf: &str) -> Vec<(String, String)> {
    let mut all = Vec::new();
    let mut key: Option<String> = None;
    for token in tokens(vdf) {
        key = match (token, key) {
            (Token::Text(value), Some(k)) => {
                all.push((k, value));
                None
            }
            (Token::Text(k), None) => Some(k),
            (Token::Bracket, _) => None,
        };
    }
    all
}

/// `"path" "D:\\Games"`; before 2021 it was `"1" "D:\\Games"`.
fn steam_folders(vdf: &str) -> Vec<String> {
    let is_place = |v: &str| v.get(1..3).is_some_and(|x| x == r":\" || x == ":/");
    let is_key = |k: &str| k.eq_ignore_ascii_case("path") || k.parse::<u32>().is_ok();
    pairs(vdf).into_iter().filter(|(k, v)| is_key(k) && is_place(v)).map(|(_, v)| v).collect()
}

/// Name and folder name.
fn steam_game(acf: &str) -> Option<(String, String)> {
    let pairs = pairs(acf);
    let value = |key: &str| pairs.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.clone());
    let dir = value("installdir").filter(|d| is_one_folder(d))?;
    Some((value("name").filter(|n| !n.is_empty()).unwrap_or_else(|| dir.clone()), dir))
}

/// Guards against a list entry that would make a whole disk "a game".
fn is_one_folder(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['\\', '/', ':'])
}

// ----- Epic -----

fn epic() -> Vec<Installed> {
    let data = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| r"C:\ProgramData".into());
    let folder = data.join(r"Epic\EpicGamesLauncher\Data\Manifests");
    files_in(&folder, "", ".item").iter().filter_map(|f| epic_game(&read_text(f)?)).collect()
}

/// The launcher also installs engines and add-ons; only "games" count.
fn epic_game(item: &str) -> Option<Installed> {
    let item: Value = serde_json::from_str(item.trim_start_matches('\u{feff}')).ok()?;
    let is_game = item["AppCategories"].as_array().is_none_or(|all| all.iter().any(|c| c == "games"));
    game(item["InstallLocation"].as_str()?, item["DisplayName"].as_str()?).filter(|_| is_game)
}

/// `None` for a whole disk.
fn game(folder: &str, title: &str) -> Option<Installed> {
    let deep = folder.split(['\\', '/']).filter(|p| !p.is_empty()).count() > 1;
    (deep && !title.is_empty()).then(|| Installed::Game { folder: folder.into(), title: title.into() })
}

// ----- GOG -----

fn gog() -> Vec<Installed> {
    const GAMES: &str = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    win32::registry_keys(HKLM, GAMES)
        .iter()
        .filter_map(|id| {
            let value = |name: &str| win32::registry_text(HKLM, &format!(r"{GAMES}\{id}"), name);
            game(&value("path")?, &value("gameName")?)
        })
        .collect()
}

// ----- Xbox -----

fn xbox() -> Vec<Installed> {
    let on = |root: String| {
        let folders = read_file(&Path::new(&root).join(".GamingRoot")).map(|b| xbox_folders(&b)).unwrap_or_default();
        folders.into_iter().map(move |f| Installed::Shelf(format!("{root}{f}")))
    };
    win32::fixed_drives().into_iter().flat_map(on).collect()
}

/// "RGBX", a count, then that many zero-terminated UTF-16 folder names.
fn xbox_folders(file: &[u8]) -> Vec<String> {
    if file.len() < 8 || &file[..4] != b"RGBX" {
        return Vec::new();
    }
    let count = u32::from_le_bytes([file[4], file[5], file[6], file[7]]) as usize;
    let letters: Vec<u16> = file[8..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    letters
        .split(|c| *c == 0)
        .take(count)
        .map(|name| String::from_utf16_lossy(name).trim_matches('\\').to_string())
        .filter(|name| !name.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_steams_folders() {
        let new = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"228980"		"302841771"
		}
	}
	"1"
	{
		"path"		"D:\\Steam \"Big\""
	}
}"#;
        assert_eq!(steam_folders(new), [r"C:\Program Files (x86)\Steam", r#"D:\Steam "Big""#]);
        let old = r#""LibraryFolders" { "TimeNextStatsReport" "1561832478" "1" "D:\\Games" }"#;
        assert_eq!(steam_folders(old), [r"D:\Games"]);
        assert!(steam_folders("").is_empty());
        assert!(steam_folders(r#""path" "broken"#).is_empty());
    }

    #[test]
    fn reads_a_steam_games_name() {
        let acf = r#""AppState" { "appid" "220" "name" "Half-Life 2" "installdir" "Half-Life 2" "UserConfig" { "name" "x" } }"#;
        assert_eq!(steam_game(acf), Some(("Half-Life 2".into(), "Half-Life 2".into())));
        assert_eq!(steam_game(r#""AppState" { "name" "x" "installdir" "..\\.." }"#), None);
        assert_eq!(steam_game(r#""AppState" { "name" "x" }"#), None);
    }

    #[test]
    fn epic_engines_are_not_games() {
        let item = |kind: &str| {
            format!(r#"{{"DisplayName":"Rocket","InstallLocation":"D:\\Epic\\Rocket","AppCategories":["public","{kind}"]}}"#)
        };
        let expected = Installed::Game { folder: r"D:\Epic\Rocket".into(), title: "Rocket".into() };
        assert_eq!(epic_game(&item("games")), Some(expected));
        assert_eq!(epic_game(&item("engines")), None);
        assert_eq!(epic_game("not json"), None);
    }

    #[test]
    fn a_whole_disk_is_never_a_game() {
        assert_eq!(game(r"D:\", "Odd"), None);
        assert!(game(r"D:\Odd", "Odd").is_some());
    }

    #[test]
    fn reads_the_xbox_folder() {
        let mut file = b"RGBX\x01\x00\x00\x00".to_vec();
        file.extend("XboxGames\0".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(xbox_folders(&file), ["XboxGames"]);
        assert!(xbox_folders(b"RGBX").is_empty());
        assert!(xbox_folders(b"nonsense, not a list").is_empty());
    }
}
