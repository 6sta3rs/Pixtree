//! Woluminy i dyski.
use super::{files::h, pw, until0, wide};
use std::fs::OpenOptions;
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use windows::core::HSTRING;
use windows::Win32::{
    Storage::FileSystem::*,
    System::{Ioctl::*, IO::DeviceIoControl},
};

/// (czy NTFS, czy przechowuje dodatkowe strumienie)
pub fn fs_kind(root: &str) -> Option<(bool, bool)> {
    let (mut flags, mut n) = (0, [0u16; 32]);
    unsafe { GetVolumeInformationW(&HSTRING::from(root), None, None, None, Some(&mut flags), Some(&mut n)) }.ok()?;
    Some((until0(&n) == "NTFS", flags & 0x4_0000 != 0)) // FILE_NAMED_STREAMS
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vol {
    /// "D:\" albo folder montowania
    pub root: String,
    /// stała nazwa woluminu `\\?\Volume{...}\`, dla dysków sieciowych to samo co root
    pub id: String,
}
/// Wolumin istniejącej ścieżki.
pub fn volume(p: &Path) -> Option<Vol> {
    let mut b = [0u16; 1024];
    unsafe { GetVolumePathNameW(pw(&wide(p)), &mut b) }.ok()?;
    let raw = until0(&b);
    let root = raw.trim_start_matches(r"\\?\").to_string();
    let mut g = [0u16; 64];
    let id = match unsafe { GetVolumeNameForVolumeMountPointW(&HSTRING::from(&root), &mut g) } {
        Ok(_) => until0(&g),
        _ => root.to_lowercase(),
    };
    Some(Vol { root, id })
}
pub fn free_space(p: &Path) -> Option<u64> {
    let mut n = 0;
    unsafe { GetDiskFreeSpaceExW(pw(&wide(p)), Some(&mut n), None, None) }.ok()?;
    Some(n)
}
/// Stały dysk (także USB widziany jako stały); tylko takie mają Kosz.
pub fn fixed(root: &str) -> bool {
    unsafe { GetDriveTypeW(&HSTRING::from(root)) == 3 }
}
pub fn drive_exists(letter: char) -> bool {
    let l = letter.to_ascii_uppercase();
    l.is_ascii_uppercase() && unsafe { GetLogicalDrives() } >> (l as u32 - 65) & 1 == 1
}
/// Fizyczny dysk, na którym leży wolumin: ten sam napis dla C: i E: na jednym dysku. Gdy Windows go nie poda, sam wolumin.
pub fn disk_id(v: &Vol) -> String {
    let ask = || {
        let f = OpenOptions::new().access_mode(0).open(format!(r"\\.\{}", v.root.trim_end_matches('\\'))).ok()?;
        let (mut d, mut n) = (STORAGE_DEVICE_NUMBER::default(), 0);
        let (out, size) = (Some(&mut d as *mut _ as _), size_of::<STORAGE_DEVICE_NUMBER>() as u32);
        unsafe { DeviceIoControl(h(&f), IOCTL_STORAGE_GET_DEVICE_NUMBER, None, 0, out, size, Some(&mut n), None) }
            .ok()?;
        // numer jest niepowtarzalny tylko w obrębie rodzaju urządzenia
        Some(format!("{}:{}", d.DeviceType, d.DeviceNumber))
    };
    ask().unwrap_or(v.id.clone())
}
/// (USB lub wymienny, talerzowy); dysk, o którym Windows nic nie powie, uchodzi za szybki
pub fn disk_kind(root: &str) -> (bool, bool) {
    let removable = unsafe { GetDriveTypeW(&HSTRING::from(root)) == 2 };
    let dev = format!(r"\\.\{}", root.trim_end_matches('\\'));
    let Ok(f) = OpenOptions::new().access_mode(0).open(dev) else { return (removable, false) };
    let ask = |id: i32, out: &mut [u8]| {
        let q = STORAGE_PROPERTY_QUERY { PropertyId: STORAGE_PROPERTY_ID(id), ..Default::default() };
        let mut n = 0;
        unsafe {
            DeviceIoControl(
                h(&f),
                IOCTL_STORAGE_QUERY_PROPERTY,
                Some(&q as *const _ as _),
                size_of_val(&q) as u32,
                Some(out.as_mut_ptr() as _),
                out.len() as u32,
                Some(&mut n),
                None,
            )
        }
        .is_ok()
    };
    let mut d = [0u8; 1024];
    let usb = ask(0, &mut d) && d[28] == 7; // STORAGE_DEVICE_DESCRIPTOR.BusType == BusTypeUsb
    let mut s = [0u8; 12];
    (removable || usb, ask(7, &mut s) && s[8] != 0) // DEVICE_SEEK_PENALTY_DESCRIPTOR
}
