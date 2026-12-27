//! Wolumin: odczyt surowych bajtów, pełna ścieżka, numer rekordu i numer seryjny.
use super::{ioctl, open, quiet, text, wide, Handle};
use crate::{u32_at, u64_at};
use px_core::{tr, trf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{
        Threading::CreateEventW,
        IO::{GetOverlappedResult, OVERLAPPED},
    },
};

/// Wolumin otwarty do czytania z pominięciem pamięci podręcznej; można czytać z wielu wątków naraz.
pub struct Volume {
    h: Handle,
    info: [u8; 96],
}
impl Volume {
    /// `drive`: "C:"
    pub fn open(drive: &str) -> Option<Self> {
        let path = format!("\\\\.\\{drive}");
        let mut info = [0; 96]; // NTFS_VOLUME_DATA_BUFFER z FSCTL_GET_NTFS_VOLUME_DATA
        ioctl(&open(&path, GENERIC_READ, 0)?, 0x90064, &[], &mut info).filter(|&n| n >= 72)?;
        Some(Volume { h: open(&path, GENERIC_READ, FILE_FLAG_OVERLAPPED | FILE_FLAG_NO_BUFFERING)?, info })
    }
    pub fn geometry(&self) -> crate::mft::Geometry {
        let (a, b) = (|o| u32_at(&self.info, o).unwrap_or(0), |o| u64_at(&self.info, o).unwrap_or(0));
        crate::mft::Geometry { cluster: a(44) as u64, record: a(48) as usize, mft_len: b(56), mft_lcn: b(64) }
    }
    pub fn read(&self, at: u64, buf: &mut [u8]) -> Result<(), String> {
        unsafe {
            let ev = CreateEventW(null(), 1, 0, null());
            if ev.is_null() {
                return Err(tr!("Błąd systemu przy czytaniu dysku", "System error while reading the drive").into());
            }
            let ev = Handle(ev);
            let mut o: OVERLAPPED = std::mem::zeroed();
            (o.hEvent, o.Anonymous.Anonymous.Offset, o.Anonymous.Anonymous.OffsetHigh) =
                (ev.0, at as u32, (at >> 32) as u32);
            let mut n = 0;
            let ok = ReadFile(self.h.0, buf.as_mut_ptr(), buf.len() as u32, null_mut(), &mut o) != 0
                || GetLastError() == ERROR_IO_PENDING;
            if ok && GetOverlappedResult(self.h.0, &o, &mut n, 1) != 0 && n as usize == buf.len() {
                return Ok(());
            }
            Err(trf!("Błąd odczytu dysku ({})", "Drive read error ({})", GetLastError()))
        }
    }
}

/// "c:" / "C:/x/" / "\\serwer\udział" -> pełna ścieżka bez końcowego '\' (poza "C:\")
pub fn full_path(p: &str) -> Result<String, String> {
    let mut s = p.trim().replace('/', "\\");
    if let Some(r) = s.strip_prefix("\\\\?\\UNC\\") {
        s = format!("\\\\{r}")
    } else if let Some(r) = s.strip_prefix("\\\\?\\") {
        s = r.into()
    }
    if s.ends_with(':') {
        s.push('\\')
    }
    let s =
        std::path::absolute(&s).map_err(|_| trf!("Zła ścieżka: {p}", "Bad path: {p}"))?.to_string_lossy().into_owned();
    let s = s.trim_end_matches('\\');
    Ok(if s.ends_with(':') { format!("{}\\", s.to_uppercase()) } else { s.into() })
}

/// Folder otwarty bez żadnych praw: nikomu nie przeszkadza i nie wymaga dostępu do środka.
pub fn open_dir(path: &str) -> Option<Handle> {
    open(path, 0, FILE_FLAG_BACKUP_SEMANTICS)
}
/// Czy wolumin, na którym otwarto `h`, jest nadal zamontowany. System plików bez tej funkcji daje zawsze false.
pub fn mounted(h: &Handle) -> bool {
    ioctl(h, 0x90028, &[], &mut []).is_some() // FSCTL_IS_VOLUME_MOUNTED
}
/// Numer rekordu NTFS folderu.
pub fn record(path: &str) -> Option<u32> {
    let h = open_dir(path)?;
    let mut i: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    (unsafe { GetFileInformationByHandle(h.0, &mut i) } != 0 && i.nFileIndexHigh & 0xFFFF == 0)
        .then_some(i.nFileIndexLow)
}
/// Korzeń woluminu, na którym leży ścieżka.
pub fn serial(path: &str) -> u32 {
    quiet();
    let mut n = 0;
    unsafe {
        GetVolumeInformationW(
            wide(&volume_of(path)).as_ptr(),
            null_mut(),
            0,
            &mut n,
            null_mut(),
            null_mut(),
            null_mut(),
            0,
        )
    };
    n
}
pub fn volume_of(path: &str) -> String {
    let mut b = vec![0u16; path.len() + 300];
    if unsafe { GetVolumePathNameW(wide(path).as_ptr(), b.as_mut_ptr(), b.len() as u32) } == 0 {
        return path.into();
    }
    text(&b)
}
