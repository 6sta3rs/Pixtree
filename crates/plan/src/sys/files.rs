//! Pliki: zmiana nazwy, kopiowanie, atrybuty, strumienie i dowiązania.
use super::{io_err, pw, wide};
use std::ffi::{c_void, OsString};
use std::fs::{self, File, FileTimes, OpenOptions};
use std::io;
use std::os::windows::{
    ffi::OsStringExt,
    fs::{FileTimesExt, MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::path::Path;
use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::*,
    System::{Ioctl::*, IO::DeviceIoControl},
};

/// Nigdy nie nadpisuje celu i nigdy sam nie kopiuje między dyskami (wtedy błąd 17).
pub fn rename(a: &Path, b: &Path) -> io::Result<()> {
    unsafe { MoveFileExW(pw(&wide(a)), pw(&wide(b)), MOVEFILE_WRITE_THROUGH) }.map_err(io_err)
}

/// Kopia jednego pliku razem ze strumieniami ADS. `step(ile doszło)` zwraca false, by przerwać.
pub fn copy_file(a: &Path, b: &Path, step: &mut dyn FnMut(u64) -> bool) -> io::Result<()> {
    struct Ctx<'a> {
        step: &'a mut dyn FnMut(u64) -> bool,
        last: u64,
    }
    unsafe extern "system" fn cb(
        _: i64,
        now: i64,
        _: i64,
        _: i64,
        _: u32,
        _: LPPROGRESS_ROUTINE_CALLBACK_REASON,
        _: HANDLE,
        _: HANDLE,
        d: *const c_void,
    ) -> COPYPROGRESSROUTINE_PROGRESS {
        let c = unsafe { &mut *(d as *mut Ctx) };
        let add = (now as u64).saturating_sub(c.last);
        c.last = now as u64;
        if (c.step)(add) {
            PROGRESS_CONTINUE
        } else {
            PROGRESS_CANCEL
        }
    }
    let mut c = Ctx { step, last: 0 };
    let flags = COPYFILE_FLAGS(COPY_FILE_FAIL_IF_EXISTS.0 | COPY_FILE_COPY_SYMLINK.0);
    unsafe { CopyFileExW(pw(&wide(a)), pw(&wide(b)), Some(cb), Some(&mut c as *mut Ctx as *const c_void), None, flags) }
        .map_err(io_err)
}

const RAW: u32 = 0x0200_0000 | 0x0020_0000; // BACKUP_SEMANTICS | OPEN_REPARSE_POINT
/// Uchwyt do samego wpisu (nie do celu dowiązania).
pub fn open_raw(p: &Path, access: u32) -> io::Result<File> {
    OpenOptions::new().access_mode(access).custom_flags(RAW).open(p)
}
pub fn set_attrs(p: &Path, a: u32) -> io::Result<()> {
    unsafe { SetFileAttributesW(pw(&wide(p)), FILE_FLAGS_AND_ATTRIBUTES(if a == 0 { 0x80 } else { a })) }
        .map_err(io_err)
}
pub fn set_times(p: &Path, m: &fs::Metadata) -> io::Result<()> {
    let mut t = FileTimes::new();
    if let Ok(x) = m.modified() {
        t = t.set_modified(x)
    }
    if let Ok(x) = m.accessed() {
        t = t.set_accessed(x)
    }
    if let Ok(x) = m.created() {
        t = t.set_created(x)
    }
    open_raw(p, 0x100)?.set_times(t) // FILE_WRITE_ATTRIBUTES
}
/// Czy wolno usunąć wpis: otwarcie z prawem DELETE ujawnia blokady i brak uprawnień.
pub fn probe(p: &Path) -> io::Result<()> {
    open_raw(p, 0x1_0000).map(drop)
}

#[link(name = "ntdll")]
extern "system" {
    fn NtFlushBuffersFileEx(h: *mut c_void, flags: u32, p: *const c_void, n: u32, io: *mut [usize; 2]) -> i32;
}
/// Zapisuje dane i metadane pliku na dysk. Pamięć samego dysku opróżnia tylko `full`, i to od razu dla całego dysku,
/// więc po wielu plikach wystarczy jedno takie wywołanie. Plik tylko do odczytu na chwilę przestaje nim być.
pub fn flush(p: &Path, full: bool) -> io::Result<()> {
    let a = fs::symlink_metadata(p)?.file_attributes();
    if a & 1 != 0 {
        set_attrs(p, a & 0x2026)?
    }
    let r = OpenOptions::new().write(true).open(p).and_then(|f| {
        // 2: FLUSH_FLAGS_NO_SYNC; system plików, który go nie zna, dostaje zwykłe opróżnienie
        if !full && unsafe { NtFlushBuffersFileEx(f.as_raw_handle(), 2, std::ptr::null(), 0, &mut [0; 2]) } == 0 {
            return Ok(());
        }
        f.sync_all()
    });
    if a & 1 != 0 {
        set_attrs(p, a & 0x2027)?
    }
    r
}
fn stream(p: &Path, name: &OsString) -> OsString {
    [p.as_os_str(), name].into_iter().collect()
}
/// Dodatkowy strumień: nazwa z `:` na początku, rozmiar i skrót treści.
pub type Stream = (OsString, u64, blake3::Hash);
/// Dodatkowe strumienie, bez pustych i bez znacznika pobrania z sieci.
pub fn streams(p: &Path) -> io::Result<Vec<Stream>> {
    let (mut d, mut v) = (WIN32_FIND_STREAM_DATA::default(), vec![]);
    let f = match unsafe { FindFirstStreamW(pw(&wide(p)), FindStreamInfoStandard, &mut d as *mut _ as _, None) }
        .map_err(io_err)
    {
        Err(e) if matches!(e.raw_os_error(), Some(1 | 38 | 50 | 87)) => return Ok(v), // folder bez strumieni albo dysk, który ich nie zna
        r => r?,
    };
    let r = loop {
        let n = &d.cStreamName[..d.cStreamName.iter().position(|c| *c == 0).unwrap_or(d.cStreamName.len())];
        let n = OsString::from_wide(n);
        if d.StreamSize > 0 && n != "::$DATA" && !n.eq_ignore_ascii_case(":Zone.Identifier:$DATA") {
            let mut h = blake3::Hasher::new();
            let r = File::open(stream(p, &n)).and_then(|f| h.update_reader(f).map(|_| ()));
            if let Err(e) = r {
                break Err(e);
            }
            v.push((n, d.StreamSize as u64, h.finalize()))
        }
        if let Err(e) = unsafe { FindNextStreamW(f, &mut d as *mut _ as _) }.map_err(io_err) {
            break if e.raw_os_error() == Some(38) { Ok(v) } else { Err(e) };
        }
    };
    let _ = unsafe { FindClose(f) };
    r
}
pub fn copy_stream(a: &Path, b: &Path, name: &OsString) -> io::Result<()> {
    let mut from = File::open(stream(a, name))?;
    let mut to = File::create(stream(b, name))?;
    io::copy(&mut from, &mut to)?;
    to.sync_all()
}
pub fn del_stream(p: &Path, name: &OsString) -> io::Result<()> {
    fs::remove_file(stream(p, name))
}
/// Nazwa tak, jak porównuje je Windows: dwie takie same nie zmieszczą się w jednym folderze.
pub fn fold(n: &str) -> Vec<u16> {
    #[link(name = "ntdll")]
    extern "system" {
        fn RtlUpcaseUnicodeChar(c: u16) -> u16;
    }
    n.encode_utf16().map(|c| unsafe { RtlUpcaseUnicodeChar(c) }).collect()
}
pub(super) fn h(f: &File) -> HANDLE {
    HANDLE(f.as_raw_handle())
}
pub fn reparse(p: &Path) -> io::Result<Vec<u8>> {
    let f = open_raw(p, 0x80)?;
    let (mut b, mut n) = (vec![0u8; 16 << 10], 0);
    unsafe {
        DeviceIoControl(
            h(&f),
            FSCTL_GET_REPARSE_POINT,
            None,
            0,
            Some(b.as_mut_ptr() as _),
            b.len() as u32,
            Some(&mut n),
            None,
        )
    }
    .map_err(io_err)?;
    b.truncate(n as usize);
    Ok(b)
}
pub fn set_reparse(p: &Path, data: &[u8]) -> io::Result<()> {
    let f = open_raw(p, 0x4000_0000)?;
    unsafe {
        DeviceIoControl(
            h(&f),
            FSCTL_SET_REPARSE_POINT,
            Some(data.as_ptr() as _),
            data.len() as u32,
            None,
            0,
            None,
            None,
        )
    }
    .map_err(io_err)
}
