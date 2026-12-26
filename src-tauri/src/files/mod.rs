//! Files & Media: browsing the phone's shared storage, copying files both ways, and the
//! phone's photo library. Everything is limited to the phone's main storage
//! (`/storage/emulated/0`, what Android calls "Internal storage").

pub mod photos;
pub mod transfers;

use crate::adb::{adb_path, discovery::MISSING_MESSAGE, shell};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

/// The phone's main storage. `/sdcard` is a link to it.
pub const ROOT: &str = "/storage/emulated/0";

/// Windows `CREATE_NO_WINDOW`.
#[cfg(windows)]
pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    /// Unix seconds.
    pub modified: i64,
    pub hidden: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderSize {
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub is_dir: bool,
}

const DIRS_MARK: &str = "__MG_DIRS__";

// ---------- validation helpers ----------

pub fn valid_serial(serial: &str) -> bool {
    !serial.is_empty()
        && serial.len() <= 128
        && serial
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | ':' | '-' | '_'))
}

pub fn check_serial(serial: &str) -> Result<(), String> {
    if valid_serial(serial) {
        Ok(())
    } else {
        Err("Unknown phone".into())
    }
}

/// Cleans a phone path and makes sure it stays inside the phone's main storage.
pub fn normalize_remote(path: &str) -> Result<String, String> {
    let p = path.trim();
    if p.is_empty() {
        return Ok(ROOT.to_string());
    }
    if p.chars().any(|c| c.is_control()) || p.len() > 1024 {
        return Err("That location can't be opened".into());
    }
    let p = if let Some(rest) = p.strip_prefix("/sdcard") {
        format!("{ROOT}{rest}")
    } else {
        p.to_string()
    };
    if !(p == ROOT || p.starts_with(&format!("{ROOT}/"))) {
        return Err("Only the phone's main storage can be opened".into());
    }
    let mut parts: Vec<&str> = Vec::new();
    for seg in p[ROOT.len()..].split('/') {
        match seg {
            "" | "." => {}
            ".." => return Err("That location can't be opened".into()),
            s => parts.push(s),
        }
    }
    Ok(if parts.is_empty() {
        ROOT.to_string()
    } else {
        format!("{ROOT}/{}", parts.join("/"))
    })
}

/// A single file or folder name typed by the user.
pub fn valid_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("Type a name first".into());
    }
    if n == "." || n == ".." || n.len() > 255 {
        return Err("That name can't be used".into());
    }
    if n.chars().any(|c| c.is_control() || matches!(c, '/' | '\\')) {
        return Err("Names can't contain / or \\".into());
    }
    Ok(n.to_string())
}

/// Quotes one argument for the phone's shell.
pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

fn parent_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) | None => "/",
        Some(i) => &path[..i],
    }
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

// ---------- running adb ----------

/// `adb -s <serial> exec-out <command>` returning raw bytes (images, screenshots).
pub async fn exec_out(serial: &str, command: &str, timeout: Duration) -> Result<Vec<u8>, String> {
    let adb = adb_path().ok_or_else(|| MISSING_MESSAGE.to_string())?;
    let mut cmd = tokio::process::Command::new(adb);
    cmd.args(["-s", serial, "exec-out", command])
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| "The phone took too long to answer".to_string())?
        .map_err(|e| format!("Could not talk to the phone: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "The phone didn't answer. Check it's still connected.".into()
        } else {
            err
        });
    }
    Ok(out.stdout)
}

/// Runs a shell command line on the phone with a time limit.
async fn sh(serial: &str, line: &str, timeout: Duration) -> Result<String, String> {
    let adb = adb_path().ok_or_else(|| MISSING_MESSAGE.to_string())?;
    crate::system::run(&adb, &["-s", serial, "shell", line], timeout).await
}

/// True when the first bytes look like a picture the window can show.
pub fn looks_like_image(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"\x89PNG")
        || bytes.starts_with(b"GIF8")
        || (bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

// ---------- browsing ----------

const MISSING_MARK: &str = "__MG_MISSING__";

pub async fn list(serial: &str, dir: &str) -> Result<Vec<RemoteEntry>, String> {
    let dir = normalize_remote(dir)?;
    let q = sh_quote(&dir);
    let line = format!(
        "[ -d {q} ] || {{ echo {MISSING_MARK}; exit 0; }}; find {q}/ -mindepth 1 -maxdepth 1 -exec stat -c '%F|%s|%Y|%n' {{}} + 2>/dev/null; true"
    );
    let out = sh(serial, &line, Duration::from_secs(20)).await?;
    if out.trim() == MISSING_MARK {
        return Err("This folder isn't there any more".into());
    }
    let mut entries = parse_stat_lines(&out, &dir);
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(entries)
}

pub fn parse_stat_lines(out: &str, dir: &str) -> Vec<RemoteEntry> {
    out.lines()
        .filter_map(|line| {
            let mut it = line.trim_end_matches('\r').splitn(4, '|');
            let kind = it.next()?;
            let size = it.next()?.parse::<u64>().unwrap_or(0);
            let modified = it.next()?.parse::<i64>().unwrap_or(0);
            let full = it.next()?;
            let name = name_of(full.trim_end_matches('/')).to_string();
            if name.is_empty() || name == "." || name == ".." {
                return None;
            }
            let is_dir = kind == "directory";
            Some(RemoteEntry {
                path: format!("{dir}/{name}"),
                hidden: name.starts_with('.'),
                size: if is_dir { 0 } else { size },
                name,
                is_dir,
                modified,
            })
        })
        .collect()
}

pub async fn exists(serial: &str, path: &str) -> Result<bool, String> {
    let out = sh(
        serial,
        &format!("[ -e {} ] && echo yes || echo no", sh_quote(path)),
        Duration::from_secs(6),
    )
    .await?;
    Ok(out.trim() == "yes")
}

pub async fn make_folder(serial: &str, parent: &str, name: &str) -> Result<String, String> {
    let parent = normalize_remote(parent)?;
    let name = valid_name(name)?;
    let target = format!("{parent}/{name}");
    if exists(serial, &target).await? {
        return Err(format!("There's already something called \"{name}\" here"));
    }
    let out = shell(serial, &[&format!("mkdir {} 2>&1", sh_quote(&target))]).await?;
    if !out.trim().is_empty() {
        return Err(friendly_shell_error(&out, "make the folder"));
    }
    Ok(target)
}

pub async fn rename(serial: &str, path: &str, new_name: &str) -> Result<String, String> {
    let path = normalize_remote(path)?;
    if path == ROOT {
        return Err("The main storage can't be renamed".into());
    }
    let name = valid_name(new_name)?;
    let target = format!("{}/{name}", parent_of(&path));
    if target == path {
        return Ok(target);
    }
    if exists(serial, &target).await? {
        return Err(format!("There's already something called \"{name}\" here"));
    }
    let out = shell(
        serial,
        &[&format!("mv {} {} 2>&1", sh_quote(&path), sh_quote(&target))],
    )
    .await?;
    if !out.trim().is_empty() {
        return Err(friendly_shell_error(&out, "rename it"));
    }
    Ok(target)
}

/// Folders at the top of the storage that must never be deleted from here.
const PROTECTED: &[&str] = &["Android"];

pub async fn delete(serial: &str, path: &str) -> Result<(), String> {
    let path = normalize_remote(path)?;
    if path == ROOT || PROTECTED.iter().any(|p| path == format!("{ROOT}/{p}")) {
        return Err("This folder is needed by your phone and can't be deleted".into());
    }
    let out = sh(
        serial,
        &format!("rm -rf {} 2>&1", sh_quote(&path)),
        Duration::from_secs(60),
    )
    .await?;
    if !out.trim().is_empty() {
        return Err(friendly_shell_error(&out, "delete it"));
    }
    Ok(())
}

/// Sizes of everything inside `dir`, biggest first ("What's using space").
pub async fn folder_sizes(serial: &str, dir: &str) -> Result<Vec<FolderSize>, String> {
    let dir = normalize_remote(dir)?;
    let line = format!(
        "cd {} 2>/dev/null && {{ du -sk -- * .[!.]* 2>/dev/null; echo {DIRS_MARK}; for f in * .[!.]*; do [ -d \"$f\" ] && echo \"$f\"; done; }}; true",
        sh_quote(&dir)
    );
    let out = sh(serial, &line, Duration::from_secs(90)).await?;
    let (du, dirs) = out.split_once(DIRS_MARK).unwrap_or((&out, ""));
    let dirs: std::collections::HashSet<&str> =
        dirs.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.is_empty()).collect();
    let mut sizes: Vec<FolderSize> = du
        .lines()
        .filter_map(|l| {
            let (kb, name) = l.trim_end_matches('\r').split_once('\t')?;
            let kb: u64 = kb.trim().parse().ok()?;
            let name = name.trim_start_matches("./").to_string();
            if name.is_empty() || name == "*" || name == ".[!.]*" {
                return None;
            }
            Some(FolderSize {
                path: format!("{dir}/{name}"),
                is_dir: dirs.contains(name.as_str()),
                name,
                bytes: kb * 1024,
            })
        })
        .collect();
    sizes.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    Ok(sizes)
}

fn friendly_shell_error(out: &str, action: &str) -> String {
    let lower = out.to_lowercase();
    if lower.contains("permission denied") || lower.contains("read-only") {
        format!("Your phone didn't allow us to {action}. Some folders are protected.")
    } else if lower.contains("no such file") {
        "It isn't there any more. Refresh the list.".into()
    } else if lower.contains("no space") {
        "Your phone is out of space.".into()
    } else {
        format!("Couldn't {action}: {}", out.lines().last().unwrap_or("").trim())
    }
}

// ---------- PC side ----------

/// `dir/name`, or `dir/name (1)` etc. when that already exists on the PC.
pub fn unique_local(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 1..1000 {
        let p = dir.join(format!("{stem} ({n}){ext}"));
        if !p.exists() {
            return p;
        }
    }
    first
}

/// Opens a file or folder with its normal Windows app.
pub fn open_on_pc(path: &Path) -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Couldn't open it: {e}"))
}

/// Opens File Explorer with `path` selected.
pub fn reveal_on_pc(path: &Path) -> Result<(), String> {
    let mut cmd = std::process::Command::new("explorer.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg(format!("/select,\"{}\"", path.display()));
    }
    #[cfg(not(windows))]
    cmd.arg(path);
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Couldn't open File Explorer: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_paths() {
        assert_eq!(normalize_remote("").unwrap(), ROOT);
        assert_eq!(normalize_remote("/sdcard").unwrap(), ROOT);
        assert_eq!(normalize_remote("/sdcard/Download/").unwrap(), format!("{ROOT}/Download"));
        assert_eq!(
            normalize_remote("/storage/emulated/0//DCIM/./Camera").unwrap(),
            format!("{ROOT}/DCIM/Camera")
        );
        assert!(normalize_remote("/system").is_err());
        assert!(normalize_remote("/storage/emulated/0/../1").is_err());
        assert!(normalize_remote("/storage/emulated/01").is_err());
    }

    #[test]
    fn quotes_for_shell() {
        assert_eq!(sh_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn parses_stat_output() {
        let out = "directory|3452|1735707630|/storage/emulated/0//Android\nregular file|63211|1791000000|/storage/emulated/0//My  file|x.pdf\n";
        let e = parse_stat_lines(out, ROOT);
        assert_eq!(e.len(), 2);
        assert!(e[0].is_dir);
        assert_eq!(e[0].size, 0);
        assert_eq!(e[1].name, "My  file|x.pdf");
        assert_eq!(e[1].path, format!("{ROOT}/My  file|x.pdf"));
        assert_eq!(e[1].size, 63211);
    }

    #[test]
    fn rejects_bad_names() {
        assert!(valid_name("a/b").is_err());
        assert!(valid_name("  ").is_err());
        assert!(valid_name("..").is_err());
        assert_eq!(valid_name(" Holiday ").unwrap(), "Holiday");
    }
}
