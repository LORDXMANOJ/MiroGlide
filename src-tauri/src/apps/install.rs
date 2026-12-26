//! Installing an app file dropped on the Apps section: `.apk`, or a bundle (`.apks`,
//! `.xapk`) that is unpacked with Windows' built-in `tar` and installed in one go.

use crate::adb;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

const INSTALL_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallResult {
    pub ok: bool,
    /// One plain sentence for the person.
    pub message: String,
}

/// Windows ships bsdtar, which reads and writes zip files.
pub fn tar_path() -> PathBuf {
    let sys = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let p = sys.join("System32").join("tar.exe");
    if p.is_file() {
        p
    } else {
        PathBuf::from("tar")
    }
}

pub fn kind_of(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    match ext.as_str() {
        "apk" => Some("apk"),
        "apks" | "xapk" | "apkm" => Some("bundle"),
        _ => None,
    }
}

/// Installs the file. `stage` is called with short progress text ("Unpacking…").
pub async fn install_file(serial: &str, path: &str, stage: impl Fn(&str)) -> InstallResult {
    match install_inner(serial, path, &stage).await {
        Ok(()) => InstallResult { ok: true, message: "Installed. You'll find it in your apps.".into() },
        Err(message) => InstallResult { ok: false, message },
    }
}

async fn install_inner(serial: &str, path: &str, stage: &impl Fn(&str)) -> Result<(), String> {
    if !super::is_serial(serial) {
        return Err("Your phone isn't connected any more.".into());
    }
    let file = Path::new(path);
    if !file.is_file() {
        return Err("That file couldn't be found.".into());
    }
    let kind = kind_of(file).ok_or("That isn't an app file. Drop an .apk, .apks or .xapk file.")?;

    if kind == "apk" {
        stage("Installing on your phone…");
        return run_install(&["-s", serial, "install", "-r", path]).await;
    }

    stage("Unpacking…");
    let work = std::env::temp_dir().join(format!(
        "miroglide-install-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&work).map_err(|e| format!("Couldn't make a temporary folder: {e}"))?;
    let result = install_bundle(serial, file, &work, stage).await;
    let _ = std::fs::remove_dir_all(&work);
    result
}

async fn install_bundle(serial: &str, file: &Path, work: &Path, stage: &impl Fn(&str)) -> Result<(), String> {
    let file_s = file.to_string_lossy().to_string();
    let work_s = work.to_string_lossy().to_string();
    crate::system::run(&tar_path(), &["-xf", &file_s, "-C", &work_s], Duration::from_secs(180))
        .await
        .map_err(|_| "This file couldn't be opened. It may be damaged.".to_string())?;

    let mut apks = Vec::new();
    let mut obbs = Vec::new();
    collect(work, &mut apks, &mut obbs);
    if apks.is_empty() {
        return Err("There's no app inside this file.".into());
    }

    stage("Installing on your phone…");
    let apk_strs: Vec<String> = apks.iter().map(|p| p.to_string_lossy().to_string()).collect();
    let mut args: Vec<&str> = vec!["-s", serial];
    if apk_strs.len() == 1 {
        args.extend(["install", "-r"]);
    } else {
        args.extend(["install-multiple", "-r"]);
    }
    args.extend(apk_strs.iter().map(String::as_str));
    run_install(&args).await?;

    // XAPK game data: Android/obb/<package>/*.obb -> /sdcard/Android/obb/<package>/
    if !obbs.is_empty() {
        stage("Copying game data…");
        for obb in obbs {
            let Some(pkg) = obb.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()) else { continue };
            if !super::is_package_name(&pkg) {
                continue;
            }
            let name = obb.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let remote_dir = format!("/sdcard/Android/obb/{pkg}");
            let _ = adb::shell(serial, &["mkdir", "-p", &remote_dir]).await;
            let local = obb.to_string_lossy().to_string();
            adb::adb_with_timeout(&["-s", serial, "push", &local, &format!("{remote_dir}/{name}")], INSTALL_TIMEOUT)
                .await
                .map_err(|_| "The app installed, but its game data couldn't be copied.".to_string())?;
        }
    }
    Ok(())
}

/// Every .apk (skipping bundletool's `standalones/`) and every .obb under `dir`.
fn collect(dir: &Path, apks: &mut Vec<PathBuf>, obbs: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("standalones")) {
                continue;
            }
            collect(&p, apks, obbs);
        } else {
            match p.extension().map(|x| x.to_string_lossy().to_ascii_lowercase()).as_deref() {
                Some("apk") => apks.push(p),
                Some("obb") => obbs.push(p),
                _ => {}
            }
        }
    }
    apks.sort();
}

async fn run_install(args: &[&str]) -> Result<(), String> {
    match adb::adb_with_timeout(args, INSTALL_TIMEOUT).await {
        Ok(out) if !out.contains("Failure") => Ok(()),
        Ok(out) => Err(plain_install_error(&out)),
        Err(e) => Err(plain_install_error(&e)),
    }
}

/// Turns Android's install codes into one plain sentence.
pub fn plain_install_error(raw: &str) -> String {
    let r = raw.to_ascii_uppercase();
    let msg = if r.contains("UPDATE_INCOMPATIBLE") || r.contains("SIGNATURES_DO_NOT_MATCH") {
        "A different copy of this app is already on your phone. Uninstall it first, then try again."
    } else if r.contains("VERSION_DOWNGRADE") {
        "Your phone already has a newer version of this app."
    } else if r.contains("INSUFFICIENT_STORAGE") || r.contains("NOT ENOUGH SPACE") {
        "There isn't enough space on your phone."
    } else if r.contains("USER_RESTRICTED") || r.contains("CANCELED BY USER") || r.contains("ABORTED") {
        "Your phone blocked the install. Allow \"Install via USB\" in Developer options, or tap Allow on your phone, then try again."
    } else if r.contains("NO_MATCHING_ABIS") {
        "This app isn't made for your phone's processor."
    } else if r.contains("OLDER_SDK") || r.contains("DEPRECATED_SDK") {
        "This app doesn't work with your phone's version of Android."
    } else if r.contains("INVALID_APK") || r.contains("PARSE_FAILED") || r.contains("MISSING_SPLIT") {
        "This file isn't a complete, working app."
    } else if r.contains("TOOK TOO LONG") {
        "Installing took too long. Check your phone and try again."
    } else if r.contains("NO DEVICES") || r.contains("NOT FOUND") || r.contains("OFFLINE") {
        "Your phone isn't connected. Reconnect it and try again."
    } else {
        "Your phone couldn't install this app."
    };
    msg.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_errors() {
        assert!(plain_install_error("adb: failed to install a.apk: Failure [INSTALL_FAILED_VERSION_DOWNGRADE]").contains("newer"));
        assert!(plain_install_error("Failure [INSTALL_FAILED_NO_MATCHING_ABIS: x]").contains("processor"));
        assert_eq!(kind_of(Path::new("C:/x/Game.XAPK")), Some("bundle"));
        assert_eq!(kind_of(Path::new("C:/x/a.zip")), None);
    }
}
