//! Keeps app windows alive while the phone lies locked in another room.
//!
//! Android stops every app window as soon as the phone sleeps, and a locked phone sleeps after
//! about 10 seconds, so the PC window went blank. While windows are open and the phone sleeps,
//! a scrcpy without a window keeps it awake with its screen dark. The phone stays locked.
//!
//! The person holding the phone always wins: unlocking it ends this, and after a press on the
//! power button nothing happens for `PAUSE`.

use super::{scrcpy_path, sessions, CREATE_NO_WINDOW};
use std::collections::HashSet;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_secs(2);
const PAUSE: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Phone {
    awake: bool,
    locked: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Nothing,
    Start,
    Stop,
    /// Someone pressed the power button: stop, and leave the phone alone for a while.
    StopAndPause,
}

/// `running`: the helper is on. `saw_lock`: the lock screen was there since it started
/// (some phones have none, so "not locked" alone doesn't mean someone unlocked it).
fn step(phone: Phone, running: bool, saw_lock: bool, paused: bool) -> Step {
    match (running, phone.awake) {
        (true, false) => Step::StopAndPause,
        (true, true) if saw_lock && !phone.locked => Step::Stop,
        (false, false) if !paused => Step::Start,
        _ => Step::Nothing,
    }
}

fn parse(text: &str) -> Option<Phone> {
    let state = text.split("mWakefulness=").nth(1)?.split_whitespace().next()?;
    Some(Phone { awake: state == "Awake", locked: text.contains("showing=true") })
}

async fn look(serial: &str) -> Option<Phone> {
    let cmd = "dumpsys power | grep -m1 mWakefulness=; dumpsys window policy | grep -m1 showing=";
    parse(&crate::adb::shell(serial, &[cmd]).await.ok()?)
}

/// The scrcpy that keeps the phone awake. Ends when dropped.
struct Helper(Child);

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn start_helper(serial: &str) -> Option<Helper> {
    let turn = crate::scrcpy_gate::turn().await;
    if !has_windows(serial) {
        return None; // closed while waiting
    }
    crate::adb::shell(serial, &["input keyevent KEYCODE_WAKEUP"]).await.ok()?;
    let scrcpy = scrcpy_path()?;
    let mut cmd = Command::new(&scrcpy);
    cmd.arg(format!("--serial={serial}"))
        .args(["--no-window", "--no-video", "--no-audio", "--keep-active", "--turn-screen-off"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(dir) = scrcpy.parent() {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let helper = Helper(cmd.spawn().ok()?);
    // It has no window to close, so it must never outlive the app.
    #[cfg(windows)]
    if !job::add(&helper.0) {
        return None;
    }
    turn.started_in(Duration::from_secs(2));
    Some(helper)
}

fn has_windows(serial: &str) -> bool {
    sessions().lock().unwrap().values().any(|e| e.info.serial == serial)
}

/// Watches the phone for as long as it has app windows. Call after a window was added.
pub fn watch(serial: &str) {
    static WATCHED: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    let watched = WATCHED.get_or_init(|| Mutex::new(HashSet::new()));
    if !watched.lock().unwrap().insert(serial.to_string()) {
        return;
    }
    let serial = serial.to_string();
    tauri::async_runtime::spawn(async move {
        loop {
            keep(&serial).await;
            // A window opened at the last moment must not be left without a watcher.
            let mut set = watched.lock().unwrap();
            if !has_windows(&serial) {
                set.remove(&serial);
                break;
            }
        }
    });
}

async fn keep(serial: &str) {
    let mut helper: Option<Helper> = None;
    let mut saw_lock = false;
    let mut pause_until: Option<Instant> = None;
    while has_windows(serial) {
        if helper.as_mut().is_some_and(|h| !matches!(h.0.try_wait(), Ok(None))) {
            helper = None; // the connection dropped
        }
        if let Some(phone) = look(serial).await {
            saw_lock |= phone.locked;
            let paused = pause_until.is_some_and(|t| Instant::now() < t);
            match step(phone, helper.is_some(), saw_lock, paused) {
                Step::Nothing => {}
                Step::Start => {
                    saw_lock = phone.locked;
                    helper = start_helper(serial).await;
                    if helper.is_none() {
                        pause_until = Some(Instant::now() + PAUSE);
                    }
                }
                Step::Stop => helper = None,
                Step::StopAndPause => {
                    helper = None;
                    pause_until = Some(Instant::now() + PAUSE);
                }
            }
        }
        tokio::time::sleep(POLL).await;
    }
}

/// Programs in this job end together with the app, even if it crashes.
#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// The handle stays open on purpose: Windows closes it when the app ends.
    fn handle() -> Option<isize> {
        static JOB: OnceLock<Option<isize>> = OnceLock::new();
        *JOB.get_or_init(|| unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return None;
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of_val(&info) as u32,
            );
            (ok != 0).then_some(job as isize)
        })
    }

    pub fn add(child: &Child) -> bool {
        handle().is_some_and(|job| unsafe { AssignProcessToJobObject(job as _, child.as_raw_handle() as _) != 0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASLEEP: Phone = Phone { awake: false, locked: true };
    const LOCKED: Phone = Phone { awake: true, locked: true };
    const IN_USE: Phone = Phone { awake: true, locked: false };

    #[test]
    fn reads_phone_state() {
        assert_eq!(parse("  mWakefulness=Dozing\n      showing=true\n"), Some(ASLEEP));
        assert_eq!(parse("  mWakefulness=Awake\n      showing=false\n"), Some(IN_USE));
        assert_eq!(parse("  mWakefulness=Awake\n"), Some(IN_USE));
        assert_eq!(parse(""), None);
    }

    #[test]
    fn starts_only_when_the_phone_sleeps() {
        assert_eq!(step(ASLEEP, false, true, false), Step::Start);
        assert_eq!(step(LOCKED, false, true, false), Step::Nothing);
        assert_eq!(step(IN_USE, false, false, false), Step::Nothing);
    }

    #[test]
    fn the_person_with_the_phone_wins() {
        assert_eq!(step(LOCKED, true, true, false), Step::Nothing);
        assert_eq!(step(IN_USE, true, true, false), Step::Stop);
        assert_eq!(step(ASLEEP, true, true, false), Step::StopAndPause);
        assert_eq!(step(ASLEEP, false, true, true), Step::Nothing);
    }

    #[test]
    fn a_phone_without_lock_screen_is_kept_awake() {
        assert_eq!(step(IN_USE, true, false, false), Step::Nothing);
    }
}
