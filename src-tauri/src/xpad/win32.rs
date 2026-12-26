//! The little that is needed from Windows: the program in front, and reading the registry.

#![allow(non_snake_case)]

pub type Key = isize;
pub const HKCU: Key = 0x8000_0001u32 as i32 as isize;
pub const HKLM: Key = 0x8000_0002u32 as i32 as isize;

#[cfg(windows)]
mod ffi {
    use core::ffi::c_void;

    #[link(name = "user32")]
    extern "system" {
        pub fn GetForegroundWindow() -> isize;
        pub fn GetWindowThreadProcessId(h: isize, pid: *mut u32) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
        pub fn CloseHandle(h: isize) -> i32;
        pub fn GetExitCodeProcess(h: isize, code: *mut u32) -> i32;
        pub fn QueryFullProcessImageNameW(h: isize, flags: u32, name: *mut u16, len: *mut u32) -> i32;
        pub fn GetLogicalDrives() -> u32;
        pub fn GetDriveTypeW(root: *const u16) -> u32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        pub fn RegOpenKeyExW(key: isize, sub: *const u16, options: u32, access: u32, out: *mut isize) -> i32;
        pub fn RegCloseKey(key: isize) -> i32;
        pub fn RegEnumKeyExW(
            key: isize,
            index: u32,
            name: *mut u16,
            len: *mut u32,
            reserved: *mut u32,
            class: *mut u16,
            class_len: *mut u32,
            time: *mut c_void,
        ) -> i32;
        pub fn RegGetValueW(
            key: isize,
            sub: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut c_void,
            len: *mut u32,
        ) -> i32;
    }

    /// Enough for the path; anti-cheat protected games allow it too.
    pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    pub const STILL_ACTIVE: u32 = 259;
    pub const KEY_READ: u32 = 0x2_0019;
    pub const RRF_RT_REG_SZ: u32 = 2;
    pub const DRIVE_FIXED: u32 = 3;
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Process id and full path of the program in front.
pub fn front_program() -> Option<(u32, String)> {
    #[cfg(windows)]
    {
        let mut pid = 0u32;
        // SAFETY: plain calls; a window that is gone gives 0.
        unsafe { ffi::GetWindowThreadProcessId(ffi::GetForegroundWindow(), &mut pid) };
        (pid != 0).then(|| program_path(pid).map(|path| (pid, path)))?
    }
    #[cfg(not(windows))]
    None
}

/// Full path of a running program. `None` when it has ended.
pub fn program_path(pid: u32) -> Option<String> {
    #[cfg(windows)]
    // SAFETY: the handle is closed again; the buffer's length is passed along.
    unsafe {
        let h = ffi::OpenProcess(ffi::PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h == 0 {
            return None;
        }
        let mut name = vec![0u16; 1024];
        let (mut len, mut code) = (name.len() as u32, 0u32);
        let running = ffi::GetExitCodeProcess(h, &mut code) != 0 && code == ffi::STILL_ACTIVE;
        let ok = running && ffi::QueryFullProcessImageNameW(h, 0, name.as_mut_ptr(), &mut len) != 0;
        ffi::CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&name[..len as usize]))
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

/// Roots of the built-in disks ("C:\"). USB sticks and network drives are left alone.
pub fn fixed_drives() -> Vec<String> {
    #[cfg(windows)]
    {
        let present = unsafe { ffi::GetLogicalDrives() };
        (0u8..26)
            .filter(|i| present & (1 << i) != 0)
            .map(|i| format!("{}:\\", char::from(b'A' + i)))
            .filter(|root| unsafe { ffi::GetDriveTypeW(wide(root).as_ptr()) } == ffi::DRIVE_FIXED)
            .collect()
    }
    #[cfg(not(windows))]
    Vec::new()
}

pub fn registry_key_exists(root: Key, path: &str) -> bool {
    #[cfg(windows)]
    {
        open_key(root, path).is_some()
    }
    #[cfg(not(windows))]
    {
        let _ = (root, path);
        false
    }
}

pub fn registry_text(root: Key, path: &str, name: &str) -> Option<String> {
    #[cfg(windows)]
    {
        let mut data = vec![0u16; 2048];
        let mut len = (data.len() * 2) as u32;
        // SAFETY: `len` is the buffer's size in bytes; RegGetValueW always ends the text with a zero.
        let error = unsafe {
            ffi::RegGetValueW(
                root,
                wide(path).as_ptr(),
                wide(name).as_ptr(),
                ffi::RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                data.as_mut_ptr().cast(),
                &mut len,
            )
        };
        let end = data.iter().position(|c| *c == 0)?;
        (error == 0 && end > 0).then(|| String::from_utf16_lossy(&data[..end]))
    }
    #[cfg(not(windows))]
    {
        let _ = (root, path, name);
        None
    }
}

/// Names of the keys below this one.
pub fn registry_keys(root: Key, path: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        let Some(key) = open_key(root, path) else { return Vec::new() };
        let mut all = Vec::new();
        loop {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            let none = std::ptr::null_mut();
            // SAFETY: `len` is the buffer's size; the values that aren't wanted may be null.
            let error = unsafe {
                ffi::RegEnumKeyExW(key.0, all.len() as u32, name.as_mut_ptr(), &mut len, none, std::ptr::null_mut(), none, std::ptr::null_mut())
            };
            if error != 0 {
                return all;
            }
            all.push(String::from_utf16_lossy(&name[..len as usize]));
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (root, path);
        Vec::new()
    }
}

#[cfg(windows)]
struct OpenKey(isize);

#[cfg(windows)]
impl Drop for OpenKey {
    fn drop(&mut self) {
        unsafe { ffi::RegCloseKey(self.0) };
    }
}

#[cfg(windows)]
fn open_key(root: Key, path: &str) -> Option<OpenKey> {
    let mut key = 0isize;
    // SAFETY: the path is zero-terminated and `key` receives the handle.
    let error = unsafe { ffi::RegOpenKeyExW(root, wide(path).as_ptr(), 0, ffi::KEY_READ, &mut key) };
    (error == 0).then_some(OpenKey(key))
}
