//! Windows: lista dysków, uprawnienia, ścieżki.
mod drives;
mod elevate;
#[cfg(test)]
mod tests;
mod volume;

pub use drives::{drives, probe};
pub use elevate::{is_admin, relaunch_as_admin};
pub use volume::{full_path, mounted, open_dir, record, serial, volume_of, Volume};

use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{
        Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX},
        IO::DeviceIoControl,
    },
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
}
/// Bez okienek "Włóż dysk do stacji" w tym wątku.
pub fn quiet() {
    unsafe {
        SetThreadErrorMode(SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX, null_mut());
    }
}

pub struct Handle(pub HANDLE);
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

/// Otwiera istniejący plik/wolumin (nigdy do zapisu).
pub fn open(path: &str, access: u32, opts: u32) -> Option<Handle> {
    debug_assert!(access == 0 || access == GENERIC_READ);
    let h = unsafe {
        CreateFileW(
            wide(path).as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            opts,
            null_mut(),
        )
    };
    (h != INVALID_HANDLE_VALUE).then_some(Handle(h))
}
pub fn ioctl(h: &Handle, code: u32, inp: &[u8], out: &mut [u8]) -> Option<usize> {
    let mut n = 0;
    let ok = unsafe {
        DeviceIoControl(
            h.0,
            code,
            inp.as_ptr() as *const c_void,
            inp.len() as u32,
            out.as_mut_ptr() as *mut c_void,
            out.len() as u32,
            &mut n,
            null_mut(),
        )
    };
    (ok != 0).then_some(n as usize)
}
