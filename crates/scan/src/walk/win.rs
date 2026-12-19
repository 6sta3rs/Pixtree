//! Wywołania Windows potrzebne do czytania folderów.
use crate::sys;
use std::{ffi::c_void, ptr::null_mut};
use windows_sys::Win32::Foundation::{HANDLE, NTSTATUS, UNICODE_STRING};
use windows_sys::Win32::Storage::FileSystem::GetCompressedFileSizeW;

#[repr(C)]
pub(super) struct ObjAttr {
    len: u32,
    root: HANDLE,
    name: *const UNICODE_STRING,
    attrs: u32,
    sd: *const c_void,
    qos: *const c_void,
}
#[link(name = "ntdll")]
extern "system" {
    fn NtOpenFile(
        h: *mut HANDLE,
        access: u32,
        oa: *const ObjAttr,
        iosb: *mut [usize; 2],
        share: u32,
        opts: u32,
    ) -> NTSTATUS;
    pub(super) fn NtQueryDirectoryFile(
        h: HANDLE,
        ev: HANDLE,
        apc: *const c_void,
        ctx: *const c_void,
        iosb: *mut [usize; 2],
        buf: *mut c_void,
        len: u32,
        class: i32,
        single: u8,
        mask: *const UNICODE_STRING,
        restart: u8,
    ) -> NTSTATUS;
    pub(super) fn RtlSetThreadPlaceholderCompatibilityMode(mode: i8) -> i8;
}

/// Otwiera folder do wylistowania; `path` w postaci \??\C:\...
pub(super) fn open_dir(path: &[u16]) -> Result<sys::Handle, NTSTATUS> {
    let n = (path.len() * 2).min(65534) as u16;
    let us = UNICODE_STRING { Length: n, MaximumLength: n, Buffer: path.as_ptr() as *mut _ };
    let oa = ObjAttr {
        len: size_of::<ObjAttr>() as u32,
        root: null_mut(),
        name: &us,
        attrs: 0x40,
        sd: null_mut(),
        qos: null_mut(),
    };
    let (mut h, mut io) = (null_mut(), [0; 2]);
    // FILE_LIST_DIRECTORY | SYNCHRONIZE; pełne współdzielenie; DIRECTORY_FILE | SYNCHRONOUS_IO_NONALERT | OPEN_FOR_BACKUP_INTENT
    let st = unsafe { NtOpenFile(&mut h, 0x10_0001, &oa, &mut io, 7, 0x1 | 0x20 | 0x4000) };
    if st < 0 {
        Err(st)
    } else {
        Ok(sys::Handle(h))
    }
}
/// Miejsce na dysku według Windows (bez czytania treści); `parent` w postaci \??\C:\...
pub(super) fn packed_size(parent: &[u16], name: &[u8]) -> u64 {
    let mut p = parent.to_vec();
    p[1] = 92; // \??\ -> \\?\
    if p.last() != Some(&92) {
        p.push(92)
    }
    p.extend(name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])));
    p.push(0);
    let mut hi = 0;
    let lo = unsafe { GetCompressedFileSizeW(p.as_ptr(), &mut hi) };
    if lo == u32::MAX {
        0
    } else {
        (hi as u64) << 32 | lo as u64
    }
}
pub(super) fn show(path: &[u16]) -> String {
    let s = String::from_utf16_lossy(path.get(4..).unwrap_or(&[]));
    match s.strip_prefix("UNC\\") {
        Some(r) => format!("\\\\{r}"),
        None => s,
    }
}
