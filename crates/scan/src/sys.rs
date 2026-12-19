//! Windows: lista dysków, uprawnienia, ścieżki.
use crate::{u32_at, u64_at, Drive};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::mpsc,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{
        Diagnostics::Debug::{SetThreadErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX},
        Threading::CreateEventW,
        IO::{DeviceIoControl, GetOverlappedResult, OVERLAPPED},
    },
    UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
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
                return Err("Błąd systemu przy czytaniu dysku".into());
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
            Err(format!("Błąd odczytu dysku ({})", GetLastError()))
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
    let s = std::path::absolute(&s).map_err(|_| format!("Zła ścieżka: {p}"))?.to_string_lossy().into_owned();
    let s = s.trim_end_matches('\\');
    Ok(if s.ends_with(':') { format!("{}\\", s.to_uppercase()) } else { s.into() })
}
/// Numer rekordu NTFS folderu.
pub fn record(path: &str) -> Option<u32> {
    let h = open(path, 0, FILE_FLAG_BACKUP_SEMANTICS)?;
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

/// Dane jednego woluminu ("C:\\"); None, gdy nie ma nośnika.
pub fn probe(root: &str) -> Option<Drive> {
    quiet();
    let w = wide(root);
    let kind = unsafe { GetDriveTypeW(w.as_ptr()) };
    const REMOVABLE: u32 = 2;
    const FIXED: u32 = 3;
    const REMOTE: u32 = 4;
    const RAM: u32 = 6;
    if ![REMOVABLE, FIXED, REMOTE, RAM].contains(&kind) {
        return None;
    }
    let (mut label, mut fs) = ([0u16; 261], [0u16; 261]);
    let (mut total, mut free) = (0, 0);
    let (mut spc, mut bps, mut a, mut b, mut serial) = (0, 0, 0, 0, 0);
    unsafe {
        if GetVolumeInformationW(
            w.as_ptr(),
            label.as_mut_ptr(),
            261,
            &mut serial,
            null_mut(),
            null_mut(),
            fs.as_mut_ptr(),
            261,
        ) == 0
        {
            return None;
        }
        GetDiskFreeSpaceExW(w.as_ptr(), null_mut(), &mut total, &mut free);
        GetDiskFreeSpaceW(w.as_ptr(), &mut spc, &mut bps, &mut a, &mut b);
    }
    let mut d = Drive {
        root: root.into(),
        label: text(&label),
        fs: text(&fs),
        total,
        free,
        serial,
        cluster: spc * bps,
        removable: kind == REMOVABLE,
        network: kind == REMOTE,
        ..Default::default()
    };
    if d.network {
        return Some(d);
    }
    if let Some(h) = open(&format!("\\\\.\\{}", root.trim_end_matches('\\')), 0, 0) {
        const QUERY: u32 = 0x2D1400; // IOCTL_STORAGE_QUERY_PROPERTY
        let mut q = [0u8; 12]; // STORAGE_PROPERTY_QUERY: PropertyId, QueryType = 0
        let mut o = [0u8; 1024];
        if let Some(n) = ioctl(&h, QUERY, &q, &mut o) {
            let s = |at| {
                u32_at(&o[..n], at).filter(|&p| p > 0).and_then(|p| o[..n].get(p as usize..)).map_or(
                    String::new(),
                    |b| {
                        String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
                            .trim()
                            .to_string()
                    },
                )
            };
            d.model = format!("{} {}", s(12), s(16)).trim().into();
            let bus = u32_at(&o[..n], 28).unwrap_or(0);
            d.bus = match bus {
                1 => "SCSI",
                3 => "ATA",
                7 => "USB",
                8 => "RAID",
                9 => "iSCSI",
                10 => "SAS",
                11 => "SATA",
                12 => "SD",
                13 => "MMC",
                14 | 15 => "Wirtualny",
                16 => "Storage Spaces",
                17 => "NVMe",
                19 => "UFS",
                _ => "",
            }
            .into();
            d.removable |= matches!(bus, 7 | 12 | 13);
            if d.bus == "NVMe" {
                d.model = d.model.trim_start_matches("NVMe ").into()
            }
        }
        q[0] = 7; // StorageDeviceSeekPenaltyProperty
        if ioctl(&h, QUERY, &q, &mut o).is_some_and(|n| n >= 9) {
            d.spinning = Some(o[8] != 0)
        }
    }
    Some(d)
}

/// Dyski z literą. Każdy sprawdzany osobno, martwy dysk sieciowy jest pomijany po 2 s (uśpiony lokalny ma 10 s na start).
pub fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let (tx, rx) = mpsc::channel();
    let t0 = Instant::now();
    let mut wait = vec![];
    for i in (0..26).filter(|i| mask >> i & 1 == 1) {
        let root = format!("{}:\\", (b'A' + i as u8) as char);
        let net = unsafe { GetDriveTypeW(wide(&root).as_ptr()) } == 4;
        wait.push((i, t0 + Duration::from_secs(if net { 2 } else { 10 })));
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send((i, probe(&root)));
        });
    }
    let mut v = vec![];
    while let Some(end) = wait.iter().map(|w| w.1).max() {
        match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            Ok((i, d)) => {
                wait.retain(|w| w.0 != i);
                v.extend(d)
            }
            Err(_) => break,
        }
    }
    v.sort_by(|a, b| a.root.cmp(&b.root));
    v
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

/// Cytowanie argumentu zgodne z CommandLineToArgvW.
fn quote(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '\n', '\x0b', '"']) {
        return a.into();
    }
    let (mut o, mut bs) = (String::from("\""), 0);
    for c in a.chars() {
        if c == '"' {
            o.push_str(&"\\".repeat(bs + 1))
        }
        bs = if c == '\\' { bs + 1 } else { 0 };
        o.push(c);
    }
    o + &"\\".repeat(bs) + "\""
}
/// Uruchamia program ponownie z prośbą Windows o zgodę (UAC). Err, gdy użytkownik odmówi.
pub fn relaunch_as_admin(args: &[String]) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|_| "Nie wiem, gdzie leży program")?;
    let (verb, exe) = (wide("runas"), wide(&exe.to_string_lossy()));
    let args = wide(&args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" "));
    let mut i: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    i.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
    (i.lpVerb, i.lpFile, i.lpParameters, i.nShow) = (verb.as_ptr(), exe.as_ptr(), args.as_ptr(), SW_SHOWNORMAL);
    if unsafe { ShellExecuteExW(&mut i) } != 0 {
        return Ok(());
    }
    Err(match unsafe { GetLastError() } {
        ERROR_CANCELLED => "Nie wyrażono zgody administratora".into(),
        e => format!("Nie udało się uruchomić jako administrator (błąd {e})"),
    })
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn quoting_round_trip() {
        let args = ["a", "", "C:\\", "C:\\Moje pliki\\", "a\"b", "x\\\\\"y z\\\\", "żółć"];
        let line = wide(&format!("p.exe {}", args.map(quote).join(" ")));
        let mut n = 0;
        let got: Vec<String> = unsafe {
            let v = CommandLineToArgvW(line.as_ptr(), &mut n);
            (1..n as usize)
                .map(|i| {
                    let p = *v.add(i);
                    text(std::slice::from_raw_parts(p, (0..).position(|k| *p.add(k) == 0).unwrap()))
                })
                .collect()
        };
        assert_eq!(got, args);
    }
    #[test]
    fn paths_and_drives() {
        assert_eq!(full_path("c:").unwrap(), "C:\\");
        assert_eq!(full_path("C:/Users/").unwrap(), "C:\\Users");
        assert_eq!(full_path("\\\\?\\C:\\Users").unwrap(), "C:\\Users");
        assert_eq!(volume_of("C:\\Windows"), "C:\\");
        let d = drives();
        let sys = d.iter().find(|d| d.root == "C:\\").unwrap();
        assert!(sys.total > sys.free && sys.free > 0 && sys.cluster >= 512 && !sys.fs.is_empty(), "{sys:?}");
    }
}
