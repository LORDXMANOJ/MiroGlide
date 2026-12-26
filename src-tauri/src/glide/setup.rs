//! Zero-setup Glide: put the companion app on the phone and let it draw Glide's cursor.
//!
//! The companion app ([`COMPANION_PACKAGE`]) draws the cursor and needs "Display over other
//! apps" (the `SYSTEM_ALERT_WINDOW` app-op). [`status`] is read-only; [`setup_phone`] installs
//! the app if missing, then allows the overlay over adb or, where the phone refuses that
//! (OxygenOS: SecurityException), opens the permission page so the user only taps Allow.
//!
//! Blocking: call from `spawn_blocking`.

use glide_core::overlay::{OverlayClient, COMPANION_PACKAGE};
use serde::Serialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const OVERLAY_OP: &str = "SYSTEM_ALERT_WINDOW";
const OVERLAY_PERMISSION: &str = "android.permission.SYSTEM_ALERT_WINDOW";
const OVERLAY_SETTINGS: &str = "android.settings.action.MANAGE_OVERLAY_PERMISSION";
/// `versionCode` of the companion app this build of MiroGlide works with. Raise it together
/// with `android-companion/app/build.gradle.kts`; phones with an older one are updated.
pub const COMPANION_VERSION: u32 = 7;
/// File name of the companion APK in `bin/` and in the app's bundled resources.
pub const COMPANION_APK: &str = "companion.apk";
/// Debug build of `android-companion/`, relative to the project root (dev builds).
const DEV_APK: &[&str] = &["android-companion", "app", "build", "outputs", "apk", "debug", "app-debug.apk"];

const QUERY_TIMEOUT: Duration = Duration::from_secs(15);
/// Generous: some phones ask the user to confirm installs over USB first.
const INSTALL_TIMEOUT: Duration = Duration::from_secs(180);

static SETUP_RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GlideSetupStatus {
    pub companion_installed: bool,
    /// May the companion app "display over other apps"? `None` = couldn't tell (or not installed).
    pub overlay_allowed: Option<bool>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum GlideSetupState {
    /// Companion app installed and allowed to draw Glide's cursor: nothing left to do.
    Ready,
    /// The phone shows the "Display over other apps" page: the user taps Allow.
    TapAllowOnPhone,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlideSetupResult {
    pub state: GlideSetupState,
    /// True if this call installed the companion app.
    pub installed: bool,
}

/// What the phone still needs for Glide's own cursor. Read-only.
pub fn status(serial: &str) -> Result<GlideSetupStatus, String> {
    let adb = find_adb()?;
    // Any version will do for Glide; `phone_link` keeps the app up to date.
    let companion_installed = OverlayClient::is_installed(&adb, serial);
    let overlay_allowed = if companion_installed { overlay_allowed(&adb, serial) } else { None };
    Ok(GlideSetupStatus { companion_installed, overlay_allowed })
}

/// Installs the companion app if it is missing or older than [`COMPANION_VERSION`].
/// Returns true if it did.
pub fn ensure_companion(serial: &str, resource_dir: Option<&Path>) -> Result<bool, String> {
    // Glide's setup and notifications both start when a phone appears: one at a time.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|p| p.into_inner());
    let adb = find_adb()?;
    if companion_version(serial).is_some_and(|v| v >= COMPANION_VERSION) {
        return Ok(false);
    }
    let apk = find_companion_apk(resource_dir).ok_or(
        "The phone app (companion.apk) isn't included with this copy of MiroGlide. \
         Put companion.apk in the bin folder, then try again.",
    )?;
    log(&format!("installing the companion app from {}", apk.display()));
    install(&adb, serial, &apk)?;
    if companion_version(serial).is_none_or(|v| v < COMPANION_VERSION) {
        return Err("The phone app that comes with this copy of MiroGlide is too old. Install MiroGlide again.".into());
    }
    Ok(true)
}

/// `versionCode` of the companion app on the phone; `None` if it isn't there.
pub fn companion_version(serial: &str) -> Option<u32> {
    let adb = find_adb().ok()?;
    let dump = run_adb(&adb, serial, &["shell", "dumpsys", "package", COMPANION_PACKAGE], QUERY_TIMEOUT).ok()?;
    parse_version_code(&dump.text, COMPANION_PACKAGE)
}

/// Install the companion app if it is missing, then make sure it may draw the cursor.
/// `resource_dir` is the app's bundled-resource folder (checked first for the APK).
pub fn setup_phone(serial: &str, resource_dir: Option<&Path>) -> Result<GlideSetupResult, String> {
    if SETUP_RUNNING.swap(true, Ordering::SeqCst) {
        return Err("Your phone is already being set up.".into());
    }
    struct Release;
    impl Drop for Release {
        fn drop(&mut self) {
            SETUP_RUNNING.store(false, Ordering::SeqCst);
        }
    }
    let _release = Release;

    let adb = find_adb()?;
    let installed = !OverlayClient::is_installed(&adb, serial) && ensure_companion(serial, resource_dir)?;
    let ready = Ok(GlideSetupResult { state: GlideSetupState::Ready, installed });
    if overlay_allowed(&adb, serial) == Some(true) {
        return ready;
    }

    // Works on many phones; others (e.g. OxygenOS) refuse it to adb with a SecurityException.
    let set = run_adb(&adb, serial, &["shell", "appops", "set", COMPANION_PACKAGE, OVERLAY_OP, "allow"], QUERY_TIMEOUT);
    if overlay_allowed(&adb, serial) == Some(true) {
        return ready;
    }
    let why = match set {
        Ok(out) => first_line(&out.text),
        Err(e) => e,
    };
    log(&format!("phone refused to allow the overlay over adb ({why}); opening its permission page"));
    open_overlay_settings(&adb, serial)?;
    Ok(GlideSetupResult { state: GlideSetupState::TapAllowOnPhone, installed })
}

/// The companion APK, best source first: bundled with the app, then `bin/companion.apk`
/// (next to the app or in a parent folder), then a debug build of `android-companion/` (dev).
pub fn find_companion_apk(resource_dir: Option<&Path>) -> Option<PathBuf> {
    apk_candidates(resource_dir).into_iter().find(|p| p.is_file())
}

fn apk_candidates(resource_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        roots.extend(dir.ancestors().map(Path::to_path_buf));
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.extend(cwd.ancestors().take(3).map(Path::to_path_buf));
    }
    #[cfg(debug_assertions)]
    if let Some(repo) = Path::new(env!("CARGO_MANIFEST_DIR")).parent() {
        roots.push(repo.to_path_buf());
    }

    let mut out = Vec::new();
    if let Some(res) = resource_dir {
        out.push(res.join(COMPANION_APK));
        out.push(res.join("bin").join(COMPANION_APK));
    }
    out.extend(roots.iter().map(|r| r.join("bin").join(COMPANION_APK)));
    out.extend(roots.iter().map(|r| DEV_APK.iter().fold(r.clone(), |p, part| p.join(part))));
    out
}

fn find_adb() -> Result<PathBuf, String> {
    crate::adb::adb_path().ok_or_else(|| crate::adb::discovery::MISSING_MESSAGE.to_string())
}

fn log(msg: &str) {
    eprintln!("[glide setup] {msg}");
}

fn first_line(text: &str) -> String {
    text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("no output").to_string()
}

/// `Some(true)` if the companion app may draw over other apps, `None` if the phone didn't say.
fn overlay_allowed(adb: &Path, serial: &str) -> Option<bool> {
    let out = run_adb(adb, serial, &["shell", "appops", "get", COMPANION_PACKAGE, OVERLAY_OP], QUERY_TIMEOUT).ok()?;
    if !out.ok {
        return None;
    }
    match parse_appops_mode(&out.text)? {
        OpMode::Allow | OpMode::Foreground => Some(true),
        OpMode::Ignore | OpMode::Deny => Some(false),
        // "default" defers to the permission itself (granted at install on some setups).
        OpMode::Default => {
            let dump = run_adb(adb, serial, &["shell", "dumpsys", "package", COMPANION_PACKAGE], QUERY_TIMEOUT).ok()?;
            parse_overlay_grant(&dump.text, COMPANION_PACKAGE)
        }
    }
}

fn install(adb: &Path, serial: &str, apk: &Path) -> Result<(), String> {
    let apk_arg = apk.to_string_lossy();
    let out = run_adb(adb, serial, &["install", "-r", apk_arg.as_ref()], INSTALL_TIMEOUT)
        .map_err(|e| {
            log(&format!("install failed: {e}"));
            "The phone app wasn't installed. Unlock your phone, allow the install there, then try again."
        })?;
    if out.ok && out.text.contains("Success") && OverlayClient::is_installed(adb, serial) {
        return Ok(());
    }
    log(&format!("install failed: {}", out.text.trim()));
    Err(install_error_message(&out.text))
}

fn open_overlay_settings(adb: &Path, serial: &str) -> Result<(), String> {
    let data = format!("package:{COMPANION_PACKAGE}");
    // The companion app's own toggle first; some phones only offer the list of all apps.
    let attempts: [&[&str]; 2] = [
        &["shell", "am", "start", "-a", OVERLAY_SETTINGS, "-d", data.as_str()],
        &["shell", "am", "start", "-a", OVERLAY_SETTINGS],
    ];
    for args in attempts {
        if let Ok(out) = run_adb(adb, serial, args, QUERY_TIMEOUT) {
            if out.ok && am_start_succeeded(&out.text) {
                return Ok(());
            }
        }
    }
    Err("Couldn't open the permission page on your phone. On the phone, open Settings > Apps > \
         MirrorForge Companion > Display over other apps, and turn it on."
        .into())
}

// ---------------------------------------------------------------------------------------------
// adb runner (with a timeout, so a stuck phone never hangs the UI)

struct AdbOutput {
    ok: bool,
    /// stdout followed by stderr.
    text: String,
}

fn run_adb(adb: &Path, serial: &str, args: &[&str], timeout: Duration) -> Result<AdbOutput, String> {
    let mut cmd = Command::new(adb);
    cmd.args(["-s", serial])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(glide_core::CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| format!("couldn't run adb: {e}"))?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            Err(e) => return Err(e.to_string()),
        }
    };
    let mut text = String::from_utf8_lossy(&stdout.join().unwrap_or_default()).into_owned();
    text.push_str(&String::from_utf8_lossy(&stderr.join().unwrap_or_default()));
    match status {
        Some(status) => Ok(AdbOutput { ok: status.success(), text }),
        None => Err("your phone didn't answer in time".into()),
    }
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut p) = pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    })
}

// ---------------------------------------------------------------------------------------------
// Parsers (pure, unit-tested against real phone output)

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpMode {
    Allow,
    Ignore,
    Deny,
    Default,
    Foreground,
}

fn op_mode(name: &str) -> Option<OpMode> {
    Some(match name.trim() {
        "allow" => OpMode::Allow,
        "ignore" => OpMode::Ignore,
        "deny" | "errored" => OpMode::Deny,
        "default" => OpMode::Default,
        "foreground" => OpMode::Foreground,
        _ => return None,
    })
}

/// Effective mode from `appops get <pkg> SYSTEM_ALERT_WINDOW`. Lines look like
/// `SYSTEM_ALERT_WINDOW: allow; time=+10m55s962ms ago`, optionally prefixed `Uid mode: `
/// (a non-default uid mode overrides the package mode), or `No operations.` followed by
/// `Default mode: default`. `None` for anything else (e.g. `Error: No UID for ...`).
fn parse_appops_mode(output: &str) -> Option<OpMode> {
    let (mut uid, mut package, mut fallback) = (None, None, None);
    for line in output.lines().map(str::trim) {
        if line == "No operations." {
            fallback = fallback.or(Some(OpMode::Default));
            continue;
        }
        if let Some(rest) = line.strip_prefix("Default mode:") {
            fallback = op_mode(rest).or(fallback);
            continue;
        }
        let (is_uid, rest) = match line.strip_prefix("Uid mode:") {
            Some(rest) => (true, rest.trim_start()),
            None => (false, line),
        };
        let Some(mode) = rest
            .strip_prefix(OVERLAY_OP)
            .and_then(|r| r.strip_prefix(':'))
            .and_then(|r| op_mode(r.split(';').next().unwrap_or_default()))
        else {
            continue;
        };
        if is_uid {
            uid = Some(mode);
        } else {
            package = Some(mode);
        }
    }
    match uid {
        Some(u) if u != OpMode::Default => Some(u),
        _ => package.or(uid).or(fallback),
    }
}

/// From `dumpsys package <pkg>`: is the SYSTEM_ALERT_WINDOW permission itself granted?
/// `None` if the output doesn't describe the package.
fn parse_overlay_grant(dump: &str, package: &str) -> Option<bool> {
    let header = format!("Package [{package}]");
    let mut lines = dump.lines().map(str::trim);
    lines.find(|l| l.starts_with(&header))?;
    Some(lines.any(|l| {
        l.strip_prefix(OVERLAY_PERMISSION)
            .and_then(|r| r.strip_prefix(':'))
            .is_some_and(|r| r.contains("granted=true"))
    }))
}

/// Installed `versionCode` from `dumpsys package <pkg>` (`versionCode=1 minSdk=26 ...`).
fn parse_version_code(dump: &str, package: &str) -> Option<u32> {
    let header = format!("Package [{package}]");
    let mut lines = dump.lines().map(str::trim);
    lines.find(|l| l.starts_with(&header))?;
    let version = lines.find_map(|l| l.strip_prefix("versionCode="))?;
    version.split_whitespace().next()?.parse().ok()
}

/// `am start` prints `Starting: Intent { ... }` and, on failure, an `Error: ...` line.
fn am_start_succeeded(output: &str) -> bool {
    output.contains("Starting:")
        && !output.lines().any(|l| l.trim_start().starts_with("Error") || l.contains("Exception"))
}

fn install_error_message(output: &str) -> String {
    let reason = output
        .lines()
        .map(str::trim)
        .find(|l| l.contains("Failure") || l.contains("failed"))
        .unwrap_or_else(|| output.trim());
    if reason.contains("INSTALL_FAILED_USER_RESTRICTED") || reason.contains("canceled by user") {
        "Your phone blocked the install. Tap Install if your phone asks, or turn on \
         \"Install via USB\" in Developer options, then try again."
            .into()
    } else if reason.contains("INSTALL_FAILED_UPDATE_INCOMPATIBLE") {
        "An older phone app from another copy of MiroGlide is in the way. On your phone, uninstall \
         \"MirrorForge Companion\". The new one is then installed by itself."
            .into()
    } else if reason.contains("INSUFFICIENT_STORAGE") {
        "Your phone is out of storage space. Free some space, then try again.".into()
    } else {
        format!("Couldn't install the phone app ({reason}).")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PKG: &str = "com.mirrorforge.companion";

    // The forms Android prints.
    #[test]
    fn appops_real_samples() {
        let allow = "SYSTEM_ALERT_WINDOW: allow; time=+10m55s962ms ago; duration=+3m5s588ms\n";
        assert_eq!(parse_appops_mode(allow), Some(OpMode::Allow));
        let allow_crlf = "SYSTEM_ALERT_WINDOW: allow; time=+8h6m21s378ms ago\r\n";
        assert_eq!(parse_appops_mode(allow_crlf), Some(OpMode::Allow));
        let deny = "SYSTEM_ALERT_WINDOW: deny; time=+43d9h34m33s770ms ago; rejectTime=+32m27s507ms ago; duration=+741ms\n";
        assert_eq!(parse_appops_mode(deny), Some(OpMode::Deny));
        let default = "SYSTEM_ALERT_WINDOW: default; rejectTime=+9m22s840ms ago\n";
        assert_eq!(parse_appops_mode(default), Some(OpMode::Default));
        let untouched = "No operations.\nDefault mode: default\n";
        assert_eq!(parse_appops_mode(untouched), Some(OpMode::Default));
        let unknown_pkg = "Error: No UID for com.example.doesnotexist in user 0\n";
        assert_eq!(parse_appops_mode(unknown_pkg), None);
        assert_eq!(parse_appops_mode(""), None);
    }

    #[test]
    fn appops_uid_mode_overrides_package_mode() {
        let uid_allow = "Uid mode: SYSTEM_ALERT_WINDOW: allow\nSYSTEM_ALERT_WINDOW: default; rejectTime=+1m ago\n";
        assert_eq!(parse_appops_mode(uid_allow), Some(OpMode::Allow));
        let uid_default = "Uid mode: SYSTEM_ALERT_WINDOW: default\nSYSTEM_ALERT_WINDOW: ignore\n";
        assert_eq!(parse_appops_mode(uid_default), Some(OpMode::Ignore));
        assert_eq!(parse_appops_mode("SYSTEM_ALERT_WINDOW: foreground\n"), Some(OpMode::Foreground));
        assert_eq!(parse_appops_mode("SYSTEM_ALERT_WINDOW_X: allow\n"), None);
    }

    const DUMP_NOT_GRANTED: &str = "\
Packages:
  Package [com.mirrorforge.companion] (c207445):
    requested permissions:
      android.permission.SYSTEM_ALERT_WINDOW
    install permissions:
      android.permission.FOREGROUND_SERVICE: granted=true
";

    const DUMP_GRANTED: &str = "\
Packages:
  Package [com.example.other] (b802bf5):
    install permissions:
      android.permission.SYSTEM_ALERT_WINDOW: granted=true
";

    #[test]
    fn dumpsys_real_samples() {
        assert_eq!(parse_overlay_grant(DUMP_NOT_GRANTED, PKG), Some(false));
        assert_eq!(parse_overlay_grant(&DUMP_NOT_GRANTED.replace('\n', "\r\n"), PKG), Some(false));
        assert_eq!(parse_overlay_grant(DUMP_GRANTED, "com.example.other"), Some(true));
        assert_eq!(parse_overlay_grant("Unable to find package: x\n", PKG), None);
        assert_eq!(parse_overlay_grant(DUMP_GRANTED, PKG), None);
    }

    #[test]
    fn version_code() {
        let dump = "Packages:\n  Package [com.mirrorforge.companion] (c207445):\n    versionCode=1 minSdk=26 targetSdk=35\n    versionName=1.0.0\n";
        assert_eq!(parse_version_code(dump, PKG), Some(1));
        assert_eq!(parse_version_code(dump, "com.other"), None);
        assert_eq!(parse_version_code("Unable to find package: x\n", PKG), None);
    }

    /// The phone app in this repository is the version this code asks for; otherwise every
    /// connection would install it again.
    #[test]
    fn version_matches_the_android_project() {
        let gradle = include_str!("../../../android-companion/app/build.gradle.kts");
        assert!(gradle.contains(&format!("versionCode = {COMPANION_VERSION} ")));
    }

    #[test]
    fn am_start_results() {
        assert!(am_start_succeeded("Starting: Intent { act=android.settings.action.MANAGE_OVERLAY_PERMISSION }\n"));
        assert!(!am_start_succeeded(
            "Starting: Intent { act=x }\nError: Activity not started, unable to resolve Intent\n"
        ));
        assert!(!am_start_succeeded(""));
    }

    #[test]
    fn install_errors_are_plain() {
        let blocked = "adb: failed to install companion.apk: Failure [INSTALL_FAILED_USER_RESTRICTED: Install canceled by user]\n";
        assert!(install_error_message(blocked).starts_with("Your phone blocked the install"));
    }

    #[test]
    fn apk_search_order() {
        let res = Path::new("C:/MiroGlide/resources-test");
        let c = apk_candidates(Some(res));
        assert_eq!(c[0], res.join(COMPANION_APK));
        let first_bin = c.iter().position(|p| p.ends_with(Path::new("bin").join(COMPANION_APK)) && !p.starts_with(res));
        let first_dev = c.iter().position(|p| p.ends_with("app-debug.apk"));
        assert!(first_bin.is_some() && first_dev.is_some() && first_bin < first_dev);
    }
}
