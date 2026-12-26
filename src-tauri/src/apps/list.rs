//! Lists the phone apps a person can open (everything with a launcher icon), named the way
//! the phone names them. Ported from the old app's `launcher/apps.rs`.

use super::is_package_name;
use crate::adb;
use serde::Serialize;
use std::collections::HashSet;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

/// `scrcpy --list-apps` resolves every app's name on the phone; give it time.
const LIST_TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherApp {
    pub package_name: String,
    /// Name shown under the icon on the phone (a best guess if the phone could not be asked).
    pub label: String,
    /// Came with the phone.
    pub is_system: bool,
}

/// Every app with a launcher entry, sorted by name. Real names via scrcpy; falls back to
/// adb queries (names guessed from the package) if scrcpy fails.
pub async fn list_apps(serial: &str) -> Result<Vec<LauncherApp>, String> {
    if !super::is_serial(serial) {
        return Err("That phone isn't connected any more.".into());
    }
    let mut apps = match list_with_scrcpy(serial).await {
        Ok(apps) if !apps.is_empty() => apps,
        _ => list_with_adb(serial).await?,
    };
    apps.sort_by_key(|a| a.label.to_lowercase());
    Ok(apps)
}

async fn list_with_scrcpy(serial: &str) -> Result<Vec<LauncherApp>, String> {
    let scrcpy = crate::desktop::scrcpy_path().ok_or("scrcpy not found")?;
    let mut cmd = Command::new(&scrcpy);
    cmd.arg(format!("--serial={serial}")).arg("--list-apps");
    if let Some(dir) = scrcpy.parent() {
        cmd.current_dir(dir);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(crate::desktop::CREATE_NO_WINDOW);

    let _turn = crate::scrcpy_gate::turn().await;
    let output = tokio::time::timeout(LIST_TIMEOUT, cmd.output())
        .await
        .map_err(|_| "timed out".to_string())?
        .map_err(|e| e.to_string())?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok(parse_scrcpy_app_list(&text))
}

async fn list_with_adb(serial: &str) -> Result<Vec<LauncherApp>, String> {
    let launchable = adb::shell(
        serial,
        &[
            "cmd", "package", "query-activities", "--components", "-a",
            "android.intent.action.MAIN", "-c", "android.intent.category.LAUNCHER",
        ],
    )
    .await
    .map_err(|e| format!("Couldn't read the apps on your phone: {e}"))?;
    let user = adb::shell(serial, &["pm", "list", "packages", "-3"])
        .await
        .unwrap_or_default();
    Ok(build_from_adb(&launchable, &user))
}

/// Parses the table printed by `scrcpy --list-apps`:
/// ```text
/// [server] INFO: List of apps:
///  * Chrome                         com.android.chrome
///  - A name too long for the column of thirty
///                                   com.example.longname
/// ```
/// `*` marks preinstalled apps, `-` apps the user installed.
pub fn parse_scrcpy_app_list(text: &str) -> Vec<LauncherApp> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines
        .iter()
        .position(|l| l.contains("List of apps:"))
        .map(|i| i + 1)
        .unwrap_or(0);

    let mut apps = Vec::new();
    let mut seen = HashSet::new();
    let mut i = start;
    while i < lines.len() {
        let body = lines[i].trim();
        i += 1;
        let is_system = if body.starts_with("* ") {
            true
        } else if body.starts_with("- ") {
            false
        } else {
            continue;
        };
        let rest = body[2..].trim();
        let (label, package) = match lines.get(i).map(|l| l.trim()) {
            Some(next) if is_package_name(next) => {
                i += 1;
                (rest.to_string(), next.to_string())
            }
            _ => match rest.rsplit_once(char::is_whitespace) {
                Some((name, pkg)) if is_package_name(pkg) => (name.trim().to_string(), pkg.to_string()),
                _ => continue,
            },
        };
        if seen.insert(package.clone()) {
            let label = if label.is_empty() { guess_label(&package) } else { label };
            apps.push(LauncherApp { package_name: package, label, is_system });
        }
    }
    apps
}

/// Builds the list from `cmd package query-activities --components` and `pm list packages -3`.
pub fn build_from_adb(launchable: &str, user_packages: &str) -> Vec<LauncherApp> {
    let user: HashSet<&str> = user_packages
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .collect();
    let mut seen = HashSet::new();
    launchable
        .lines()
        .filter_map(|l| l.trim().split('/').next())
        .filter(|p| is_package_name(p) && seen.insert(p.to_string()))
        .map(|p| LauncherApp {
            package_name: p.to_string(),
            label: guess_label(p),
            is_system: !user.contains(p),
        })
        .collect()
}

/// "com.spotify.music" -> "Spotify", "com.android.chrome" -> "Chrome".
pub fn guess_label(package: &str) -> String {
    const GENERIC: &[&str] = &[
        "android", "app", "apps", "mobile", "client", "lite", "free", "pro", "music", "messenger",
        "launcher", "main", "user", "global", "international", "release", "prod",
    ];
    let segs: Vec<&str> = package.split('.').collect();
    let last = segs[segs.len() - 1];
    let pick = segs[1..]
        .iter()
        .rev()
        .find(|s| !GENERIC.contains(&s.to_ascii_lowercase().as_str()))
        .copied()
        .unwrap_or(last);

    let mut words = String::new();
    let mut prev_lower = false;
    for c in pick.chars() {
        if c == '_' || c == '-' {
            words.push(' ');
            prev_lower = false;
            continue;
        }
        if c.is_ascii_uppercase() && prev_lower {
            words.push(' ');
        }
        prev_lower = c.is_ascii_lowercase();
        words.push(c);
    }
    words
        .split_whitespace()
        .map(|w| {
            let mut cs = w.chars();
            match cs.next() {
                Some(f) => f.to_uppercase().chain(cs).collect::<String>(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_scrcpy_table() {
        let out = "scrcpy 4.1 <https://github.com/Genymobile/scrcpy>\r\n\
[server] INFO: List of apps:\r\n \
* Chrome                         com.android.chrome\r\n \
- Booking.com: Hotels & Travel   com.booking\r\n \
- A name too long for the column of thirty\r\n                                   \
com.example.longname\r\n";
        let apps = parse_scrcpy_app_list(out);
        assert_eq!(apps.len(), 3);
        assert_eq!(apps[0].label, "Chrome");
        assert!(apps[0].is_system);
        assert_eq!(apps[1].package_name, "com.booking");
        assert!(!apps[1].is_system);
        assert_eq!(apps[2].package_name, "com.example.longname");
    }

    #[test]
    fn builds_from_adb() {
        let apps = build_from_adb(
            "com.android.chrome/com.google.Main\r\ncom.spotify.music/.Main\r\ncom.spotify.music/.Other\r\n",
            "package:com.spotify.music\r\n",
        );
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[1].label, "Spotify");
        assert!(!apps[1].is_system);
        assert_eq!(guess_label("com.example.myCoolApp"), "My Cool App");
    }
}
