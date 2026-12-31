//! Cienka warstwa nad Win32. Ścieżki wchodzą już z przedrostkiem `\\?\` (patrz `path::vp`), chyba że napisano inaczej.
mod bin_room;
mod files;
mod locks;
mod shell;
mod to_bin;
mod volume;
mod wsl;

pub use bin_room::*;
pub use files::*;
pub use locks::*;
pub use shell::*;
pub use to_bin::*;
pub use volume::*;
pub use wsl::*;

use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::System::SystemInformation::GetLocalTime;

pub fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}
fn pw(v: &[u16]) -> PCWSTR {
    PCWSTR(v.as_ptr())
}
pub(crate) fn until0(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}
/// HRESULT_FROM_WIN32 -> zwykły kod błędu
fn io_err(e: windows::core::Error) -> io::Error {
    let c = e.code().0 as u32;
    io::Error::from_raw_os_error(if c >> 16 == 0x8007 { (c & 0xffff) as i32 } else { c as i32 })
}

pub fn clock() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
}
