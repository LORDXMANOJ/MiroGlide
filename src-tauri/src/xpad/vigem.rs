//! The virtual Xbox 360 controller: ViGEmBus (nefarius/ViGEmBus, BSD-3-Clause, last release 1.22.0).
//!
//! MiroGlide talks to the driver directly, with the requests of the official client
//! (nefarius/ViGEmClient, MIT: `km/BusShared.h`, `ViGEmClient.cpp`). No network port, no
//! administrator rights. The driver removes our controller when MiroGlide ends, even in a crash.
//! MiroGlide never installs the driver.

#![allow(non_snake_case)]

use super::pad::{OnRumble, Pad, PadError, PadState, Rumble};
use super::win32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

/// The project's own page. The user downloads and installs it there.
pub const DOWNLOAD_PAGE: &str = "https://github.com/nefarius/ViGEmBus/releases/tag/v1.22.0";

const VERSION: u32 = 1;
const XBOX_360_WIRED: u32 = 0;
/// Microsoft, Xbox 360 controller.
const VENDOR: u16 = 0x045E;
const PRODUCT: u16 = 0x028E;
/// Controllers the driver has room for.
const PLACES: u32 = 16;

const fn request(number: u32, access: u32) -> u32 {
    const FILE_DEVICE_BUS_EXTENDER: u32 = 0x2A;
    (FILE_DEVICE_BUS_EXTENDER << 16) | (access << 14) | (number << 2)
}
const READ: u32 = 1;
const WRITE: u32 = 2;
const PLUG_IN: u32 = request(0x801, WRITE);
const UNPLUG: u32 = request(0x802, WRITE);
const CHECK_VERSION: u32 = request(0x803, WRITE);
const WAIT_READY: u32 = request(0x804, WRITE);
const NEXT_RUMBLE: u32 = request(0xA01, READ | WRITE);
const SUBMIT: u32 = request(0xA02, WRITE);

const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_TIMEOUT: u32 = 1460;

/// For requests the driver answers at once.
const SHORT: u32 = 2_000;
/// Windows sets the new controller up; the very first time takes longest.
const PLUG_IN_TIME: u32 = 15_000;
const FOREVER: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Driver {
    #[default]
    Missing,
    /// Installed, but Windows hasn't started it.
    Stopped,
    Ready,
}

pub fn driver() -> Driver {
    if !sys::bus_paths().is_empty() {
        Driver::Ready
    } else if win32::registry_key_exists(win32::HKLM, r"SYSTEM\CurrentControlSet\Services\ViGEmBus") {
        Driver::Stopped
    } else {
        Driver::Missing
    }
}

// Every request is a C struct that starts with its own size and the controller's number.

fn numbers(second: u32) -> [u8; 8] {
    let mut b = [0; 8];
    b[..4].copy_from_slice(&8u32.to_le_bytes());
    b[4..].copy_from_slice(&second.to_le_bytes());
    b
}

fn plug_in_request(place: u32) -> [u8; 16] {
    let mut b = [0; 16];
    b[..4].copy_from_slice(&16u32.to_le_bytes());
    b[4..8].copy_from_slice(&place.to_le_bytes());
    b[8..12].copy_from_slice(&XBOX_360_WIRED.to_le_bytes());
    b[12..14].copy_from_slice(&VENDOR.to_le_bytes());
    b[14..].copy_from_slice(&PRODUCT.to_le_bytes());
    b
}

fn submit_request(place: u32, s: &PadState) -> [u8; 20] {
    let mut b = [0; 20];
    b[..4].copy_from_slice(&20u32.to_le_bytes());
    b[4..8].copy_from_slice(&place.to_le_bytes());
    b[8..10].copy_from_slice(&s.buttons.to_le_bytes());
    b[10] = s.left_trigger;
    b[11] = s.right_trigger;
    for (at, axis) in [(12, s.left.0), (14, s.left.1), (16, s.right.0), (18, s.right.1)] {
        b[at..at + 2].copy_from_slice(&axis.to_le_bytes());
    }
    b
}

fn rumble_request(place: u32) -> [u8; 12] {
    let mut b = [0; 12];
    b[..4].copy_from_slice(&12u32.to_le_bytes());
    b[4..8].copy_from_slice(&place.to_le_bytes());
    b
}

/// After the size and the number: large motor, small motor, light.
fn rumble_answer(b: &[u8; 12]) -> Rumble {
    Rumble { strong: b[8], weak: b[9] }
}

#[derive(Default)]
pub struct Vigem {
    plugged: Option<Plugged>,
}

struct Plugged {
    bus: Arc<sys::Bus>,
    place: u32,
    stop: Arc<AtomicBool>,
    rumble: Option<JoinHandle<()>>,
}

fn open_bus() -> Result<sys::Bus, PadError> {
    let mut problem = PadError::NoDriver;
    for path in sys::bus_paths() {
        match sys::Bus::open(&path) {
            Ok(bus) => match bus.call(CHECK_VERSION, &mut numbers(VERSION), SHORT) {
                Ok(()) => return Ok(bus),
                Err(_) => problem = PadError::WrongVersion,
            },
            Err(ERROR_ACCESS_DENIED) => problem = PadError::NoAccess,
            Err(code) => problem = PadError::Failed(code),
        }
    }
    Err(problem)
}

/// Takes the first free place. Other programs (DS4Windows, Sunshine) may have controllers too.
fn plug_in(bus: &sys::Bus) -> Result<u32, PadError> {
    let place = (1..=PLACES)
        .find(|place| bus.call(PLUG_IN, &mut plug_in_request(*place), SHORT).is_ok())
        .ok_or(PadError::Full)?;
    match bus.call(WAIT_READY, &mut numbers(place), PLUG_IN_TIME) {
        // Drivers before 1.17 don't know this request; the controller works all the same.
        Ok(()) | Err(ERROR_INVALID_PARAMETER) => Ok(place),
        Err(code) => {
            let _ = bus.call(UNPLUG, &mut numbers(place), SHORT);
            Err(PadError::Failed(code))
        }
    }
}

impl Pad for Vigem {
    fn connect(&mut self, on_rumble: OnRumble) -> Result<(), PadError> {
        self.disconnect();
        let bus = Arc::new(open_bus()?);
        let place = plug_in(&bus)?;
        let stop = Arc::new(AtomicBool::new(false));
        let rumble = {
            let (bus, stop) = (bus.clone(), stop.clone());
            std::thread::Builder::new().name("xpad-rumble".into()).spawn(move || listen(&bus, place, &stop, on_rumble)).ok()
        };
        self.plugged = Some(Plugged { bus, place, stop, rumble });
        Ok(())
    }

    fn update(&mut self, state: &PadState) -> Result<(), PadError> {
        let p = self.plugged.as_ref().ok_or(PadError::NoDriver)?;
        p.bus.call(SUBMIT, &mut submit_request(p.place, state), SHORT).map_err(PadError::Failed)
    }

    fn disconnect(&mut self) {
        let Some(p) = self.plugged.take() else { return };
        p.stop.store(true, Ordering::SeqCst);
        let _ = p.bus.call(UNPLUG, &mut numbers(p.place), SHORT);
        if let Some(thread) = p.rumble {
            // It may be just about to wait again, so once isn't enough.
            while !thread.is_finished() {
                p.bus.cancel();
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = thread.join();
        }
    }
}

impl Drop for Vigem {
    fn drop(&mut self) {
        self.disconnect();
    }
}

/// Waits for the game to set the motors, again and again.
fn listen(bus: &sys::Bus, place: u32, stop: &AtomicBool, on_rumble: OnRumble) {
    let mut failed = 0;
    while !stop.load(Ordering::SeqCst) && failed < 20 {
        let mut answer = rumble_request(place);
        if bus.call(NEXT_RUMBLE, &mut answer, FOREVER).is_ok() {
            failed = 0;
            on_rumble(rumble_answer(&answer));
        } else {
            failed += 1;
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(windows)]
mod sys {
    use super::{ERROR_TIMEOUT, FOREVER};
    use core::ffi::c_void;
    use std::ptr::{null, null_mut};

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);

    /// Under this id the driver can be found.
    const BUS: Guid = Guid(0x96E4_2B22, 0xF5E9, 0x42F8, [0xB0, 0x43, 0xED, 0x0F, 0x93, 0x2F, 0x01, 0x4F]);

    #[repr(C)]
    #[derive(Default)]
    struct Overlapped {
        internal: usize,
        internal_high: usize,
        offset: u32,
        offset_high: u32,
        event: isize,
    }

    #[link(name = "cfgmgr32")]
    extern "system" {
        fn CM_Get_Device_Interface_List_SizeW(len: *mut u32, class: *const Guid, device: *const u16, flags: u32) -> u32;
        fn CM_Get_Device_Interface_ListW(class: *const Guid, device: *const u16, buffer: *mut u16, len: u32, flags: u32) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const c_void, how: u32, flags: u32, template: isize) -> isize;
        fn CreateEventW(security: *const c_void, manual: i32, set: i32, name: *const u16) -> isize;
        fn CloseHandle(h: isize) -> i32;
        fn DeviceIoControl(
            h: isize,
            code: u32,
            input: *const c_void,
            input_len: u32,
            output: *mut c_void,
            output_len: u32,
            done: *mut u32,
            overlapped: *mut Overlapped,
        ) -> i32;
        fn GetOverlappedResult(h: isize, overlapped: *mut Overlapped, done: *mut u32, wait: i32) -> i32;
        fn CancelIoEx(h: isize, overlapped: *mut Overlapped) -> i32;
        fn WaitForSingleObject(h: isize, ms: u32) -> u32;
        fn GetLastError() -> u32;
    }

    const INVALID: isize = -1;
    const READ_WRITE: u32 = 0xC000_0000;
    const SHARE_READ_WRITE: u32 = 3;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
    const ERROR_IO_PENDING: u32 = 997;
    const WAIT_OBJECT_0: u32 = 0;

    /// Where the running driver can be opened. Empty when there is none.
    pub fn bus_paths() -> Vec<Vec<u16>> {
        let mut len = 0u32;
        // SAFETY: the list is written into a buffer of the size Windows asked for. Flag 0: only what is there now.
        let list = unsafe {
            if CM_Get_Device_Interface_List_SizeW(&mut len, &BUS, null(), 0) != 0 || len < 2 {
                return Vec::new();
            }
            let mut list = vec![0u16; len as usize];
            if CM_Get_Device_Interface_ListW(&BUS, null(), list.as_mut_ptr(), len, 0) != 0 {
                return Vec::new();
            }
            list
        };
        list.split(|c| *c == 0).filter(|p| !p.is_empty()).map(|p| p.iter().copied().chain([0]).collect()).collect()
    }

    /// An open connection to the driver. Windows allows its use from several threads.
    pub struct Bus(isize);

    impl Bus {
        /// `path` ends with a zero. The error is Windows' own code.
        pub fn open(path: &[u16]) -> Result<Self, u32> {
            debug_assert_eq!(path.last(), Some(&0));
            // SAFETY: `path` is zero-terminated and lives through the call.
            let h = unsafe {
                CreateFileW(path.as_ptr(), READ_WRITE, SHARE_READ_WRITE, null(), OPEN_EXISTING, FILE_FLAG_OVERLAPPED, 0)
            };
            if h == INVALID { Err(unsafe { GetLastError() }) } else { Ok(Self(h)) }
        }

        /// Sends `data` and waits up to `ms` for the driver to finish. Its answer, if any, is in `data`.
        pub fn call(&self, code: u32, data: &mut [u8], ms: u32) -> Result<(), u32> {
            // SAFETY: `data` and `o` outlive the request: this doesn't return before Windows is
            // done with both (GetOverlappedResult waits, also after a cancel).
            unsafe {
                let event = CreateEventW(null(), 1, 0, null());
                if event == 0 {
                    return Err(GetLastError());
                }
                let mut o = Overlapped { event, ..Default::default() };
                let (len, mut done) = (data.len() as u32, 0u32);
                let buffer: *mut c_void = data.as_mut_ptr().cast();
                let mut result = Ok(());
                if DeviceIoControl(self.0, code, buffer, len, buffer, len, &mut done, &mut o) == 0 {
                    result = match GetLastError() {
                        ERROR_IO_PENDING => {
                            let late = ms != FOREVER && WaitForSingleObject(event, ms) != WAIT_OBJECT_0;
                            if late {
                                CancelIoEx(self.0, &mut o);
                            }
                            match GetOverlappedResult(self.0, &mut o, &mut done, 1) {
                                0 if late => Err(ERROR_TIMEOUT),
                                0 => Err(GetLastError()),
                                _ => Ok(()),
                            }
                        }
                        error => Err(error),
                    };
                }
                CloseHandle(event);
                result
            }
        }

        /// Ends every request that still waits.
        pub fn cancel(&self) {
            unsafe { CancelIoEx(self.0, null_mut()) };
        }
    }

    impl Drop for Bus {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(not(windows))]
mod sys {
    pub fn bus_paths() -> Vec<Vec<u16>> {
        Vec::new()
    }

    pub struct Bus;

    impl Bus {
        pub fn open(_: &[u16]) -> Result<Self, u32> {
            Err(super::ERROR_TIMEOUT)
        }
        pub fn call(&self, _: u32, _: &mut [u8], _: u32) -> Result<(), u32> {
            Err(super::ERROR_TIMEOUT)
        }
        pub fn cancel(&self) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers the official client's header (`BusShared.h`) works out to.
    #[test]
    fn requests_have_the_drivers_numbers() {
        assert_eq!(
            [PLUG_IN, UNPLUG, CHECK_VERSION, WAIT_READY, NEXT_RUMBLE, SUBMIT],
            [0x2AA004, 0x2AA008, 0x2AA00C, 0x2AA010, 0x2AE804, 0x2AA808]
        );
    }

    #[test]
    fn a_state_becomes_the_drivers_report() {
        let s = PadState { buttons: 0x1001, left_trigger: 7, right_trigger: 255, left: (1, -2), right: (i16::MIN, i16::MAX) };
        assert_eq!(
            submit_request(3, &s),
            [20, 0, 0, 0, 3, 0, 0, 0, 0x01, 0x10, 7, 255, 1, 0, 0xFE, 0xFF, 0x00, 0x80, 0xFF, 0x7F]
        );
    }

    #[test]
    fn plugs_in_a_wired_xbox_360_controller() {
        assert_eq!(plug_in_request(2), [16, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0x5E, 0x04, 0x8E, 0x02]);
        assert_eq!(numbers(2), [8, 0, 0, 0, 2, 0, 0, 0]);
    }

    #[test]
    fn reads_the_motors() {
        let mut b = rumble_request(1);
        assert_eq!(b, [12, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
        b[8] = 200;
        b[9] = 30;
        b[10] = 1;
        assert_eq!(rumble_answer(&b), Rumble { strong: 200, weak: 30 });
    }

    #[test]
    fn without_the_driver_connecting_says_so() {
        // Only looks; on a PC with the driver there is nothing to check.
        if driver() != Driver::Ready {
            assert_eq!(Vigem::default().connect(Box::new(|_| {})), Err(PadError::NoDriver));
        }
    }
}
