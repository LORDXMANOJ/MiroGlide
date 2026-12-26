//! Apps on the phone: listing (real names via scrcpy), uninstall, force stop, app info,
//! export APK and installing dropped .apk / .apks / .xapk files.

pub mod icons;
pub mod install;
pub mod list;

pub use install::{install_file, InstallResult};
pub use list::{list_apps, LauncherApp};

use crate::adb;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// `com.example.app`: letters/digits/underscore segments, at least two.
pub fn is_package_name(s: &str) -> bool {
    if s.is_empty() || s.len() > 255 {
        return false;
    }
    let mut parts = 0;
    for seg in s.split('.') {
        let mut chars = seg.chars();
        match chars.next() {
            Some(c) if c.is_ascii_alphabetic() => {}
            _ => return false,
        }
        if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return false;
        }
        parts += 1;
    }
    parts >= 2
}

/// Phone ids from `adb devices`: USB serials or `host:port`.
pub fn is_serial(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.chars().all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c))
}

pub fn check(serial: &str, package: &str) -> Result<(), String> {
    if !is_serial(serial) {
        return Err("That phone isn't connected any more.".into());
    }
    if !is_package_name(package) {
        return Err("That doesn't look like an app on your phone.".into());
    }
    Ok(())
}

pub async fn uninstall(serial: &str, package: &str) -> Result<(), String> {
    check(serial, package)?;
    let out = adb::adb_with_timeout(
        &["-s", serial, "shell", "pm", "uninstall", "--user", "0", package],
        Duration::from_secs(30),
    )
    .await
    .map_err(|e| format!("Couldn't remove the app: {e}"))?;
    if out.contains("Success") {
        Ok(())
    } else if out.contains("DELETE_FAILED_DEVICE_POLICY_MANAGER") {
        Err("Your phone protects this app, so it can't be removed.".into())
    } else {
        Err("Your phone didn't remove the app. It may be a built-in app that can't be removed.".into())
    }
}

pub async fn force_stop(serial: &str, package: &str) -> Result<(), String> {
    check(serial, package)?;
    adb::shell(serial, &["am", "force-stop", package])
        .await
        .map(|_| ())
        .map_err(|e| format!("Couldn't stop the app: {e}"))
}

pub async fn open_app_info(serial: &str, package: &str) -> Result<(), String> {
    check(serial, package)?;
    let uri = format!("package:{package}");
    adb::shell(
        serial,
        &[
            "am",
            "start",
            "--display",
            "0",
            "-a",
            "android.settings.APPLICATION_DETAILS_SETTINGS",
            "-d",
            &uri,
        ],
    )
    .await
    .map(|_| ())
    .map_err(|e| format!("Couldn't open the app's settings on your phone: {e}"))
}

/// The user's Downloads folder (falls back to the temp folder).
pub fn downloads_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(|p| PathBuf::from(p).join("Downloads"))
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

/// `name.ext`, or `name (2).ext` … when the file already exists.
pub fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..1000)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// File-name-safe version of an app name.
pub fn safe_file_stem(label: &str) -> String {
    let s: String = label
        .chars()
        .map(|c| if c.is_alphanumeric() || " -_.()".contains(c) { c } else { ' ' })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = s.trim_matches('.').to_string();
    if s.is_empty() {
        "App".into()
    } else {
        s.chars().take(80).collect()
    }
}

/// Copies the app's APK(s) to Downloads. Split apps become one `.apks` bundle.
/// Returns the saved file path.
pub async fn export_apk(serial: &str, package: &str, label: &str) -> Result<String, String> {
    check(serial, package)?;
    let out = adb::shell(serial, &["pm", "path", package])
        .await
        .map_err(|e| format!("Couldn't find the app's files: {e}"))?;
    let remote: Vec<String> = out
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .map(|s| s.trim().to_string())
        .filter(|s| s.starts_with('/') && s.ends_with(".apk"))
        .collect();
    if remote.is_empty() {
        return Err("Couldn't find the app's files on your phone.".into());
    }
    let stem = safe_file_stem(label);
    let dir = downloads_dir();
    let pull_timeout = Duration::from_secs(300);

    if remote.len() == 1 {
        let dest = unique_path(&dir, &stem, "apk");
        let dest_s = dest.to_string_lossy().to_string();
        adb::adb_with_timeout(&["-s", serial, "pull", &remote[0], &dest_s], pull_timeout)
            .await
            .map_err(|e| format!("Couldn't copy the app to your PC: {e}"))?;
        return Ok(dest_s);
    }

    // Split app: pull every part, then zip them into an .apks bundle.
    let work = std::env::temp_dir().join(format!("miroglide-export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(&work).map_err(|e| format!("Couldn't make a temporary folder: {e}"))?;
    let mut names = Vec::new();
    for (i, r) in remote.iter().enumerate() {
        let name = Path::new(r)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("part{i}.apk"));
        let name = if names.contains(&name) { format!("{i}-{name}") } else { name };
        let dest = work.join(&name).to_string_lossy().to_string();
        adb::adb_with_timeout(&["-s", serial, "pull", r, &dest], pull_timeout)
            .await
            .map_err(|e| format!("Couldn't copy the app to your PC: {e}"))?;
        names.push(name);
    }
    let zip = work.join("bundle.zip");
    let mut args: Vec<String> = vec!["-a".into(), "-cf".into(), zip.to_string_lossy().to_string(), "-C".into(), work.to_string_lossy().to_string()];
    args.extend(names.iter().cloned());
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    crate::system::run(&install::tar_path(), &arg_refs, Duration::from_secs(120))
        .await
        .map_err(|e| format!("Couldn't pack the app files: {e}"))?;
    let dest = unique_path(&dir, &stem, "apks");
    std::fs::rename(&zip, &dest)
        .or_else(|_| std::fs::copy(&zip, &dest).map(|_| ()))
        .map_err(|e| format!("Couldn't save the file: {e}"))?;
    let _ = std::fs::remove_dir_all(&work);
    Ok(dest.to_string_lossy().to_string())
}

/// Opens Explorer with the file selected.
pub fn show_in_folder(path: &str) -> Result<(), String> {
    let p = Path::new(path);
    if !p.is_file() {
        return Err("That file isn't there any more.".into());
    }
    let mut cmd = std::process::Command::new("explorer.exe");
    cmd.arg(format!("/select,{}", p.display()));
    cmd.spawn().map(|_| ()).map_err(|e| format!("Couldn't open the folder: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_names() {
        assert!(is_package_name("com.instagram.android"));
        assert!(!is_package_name("com"));
        assert!(!is_package_name("com.x; rm -rf"));
        assert!(is_serial("0A1B2C3D4E5F6789"));
        assert!(is_serial("10.0.0.5:5555"));
        assert!(!is_serial("a b"));
        assert_eq!(safe_file_stem("Booking.com: Hotels & Travel"), "Booking.com Hotels Travel");
        assert_eq!(safe_file_stem("???"), "App");
    }
}
