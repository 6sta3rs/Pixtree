//! Cienka warstwa nad Win32. Ścieżki wchodzą już z przedrostkiem `\\?\` (patrz `path::vp`), chyba że napisano inaczej.
use std::cell::RefCell;
use std::ffi::{c_void, OsString};
use std::fs::{self, File, FileTimes, OpenOptions};
use std::io;
use std::os::windows::{
    ffi::{OsStrExt, OsStringExt},
    fs::{FileTimesExt, MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use windows::core::{implement, w, Interface, Ref, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::{
    Foundation::{E_ABORT, HANDLE},
    Storage::FileSystem::*,
    System::{Com::*, Ioctl::*, Registry::*, RestartManager::*, SystemInformation::GetLocalTime, IO::DeviceIoControl},
    UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
};

pub fn wide(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}
fn pw(v: &[u16]) -> PCWSTR {
    PCWSTR(v.as_ptr())
}
fn until0(b: &[u16]) -> String {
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

/// Czeka, aż zawartość pliku naprawdę trafi na dysk. Plik tylko do odczytu na chwilę przestaje nim być.
pub fn flush(p: &Path) -> io::Result<()> {
    let a = fs::symlink_metadata(p)?.file_attributes();
    if a & 1 != 0 {
        set_attrs(p, a & 0x2026)?
    }
    let r = OpenOptions::new().write(true).open(p).and_then(|f| f.sync_all());
    if a & 1 != 0 {
        set_attrs(p, a & 0x2027)?
    }
    r
}
/// Dodatkowe strumienie (nazwa z `:` na początku, rozmiar), bez pustych i bez znacznika pobrania z sieci.
pub fn streams(p: &Path) -> io::Result<Vec<(OsString, u64)>> {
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
            v.push((n, d.StreamSize as u64))
        }
        if let Err(e) = unsafe { FindNextStreamW(f, &mut d as *mut _ as _) }.map_err(io_err) {
            break if e.raw_os_error() == Some(38) { Ok(v) } else { Err(e) };
        }
    };
    let _ = unsafe { FindClose(f) };
    r
}
pub fn copy_stream(a: &Path, b: &Path, name: &OsString) -> io::Result<()> {
    let at = |p: &Path| {
        let mut s = p.as_os_str().to_os_string();
        s.push(name);
        s
    };
    let mut to = File::create(at(b))?;
    io::copy(&mut File::open(at(a))?, &mut to)?;
    to.sync_all()
}
/// (czy NTFS, czy przechowuje dodatkowe strumienie)
pub fn fs_kind(root: &str) -> Option<(bool, bool)> {
    let (mut flags, mut n) = (0, [0u16; 32]);
    unsafe { GetVolumeInformationW(&HSTRING::from(root), None, None, None, Some(&mut flags), Some(&mut n)) }.ok()?;
    Some((until0(&n) == "NTFS", flags & 0x4_0000 != 0)) // FILE_NAMED_STREAMS
}

fn h(f: &File) -> HANDLE {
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
/// (USB lub wymienny, talerzowy)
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

/// Programy trzymające pliki (Restart Manager nie zna folderów, podaj pliki).
pub fn who_locks(files: &[PathBuf]) -> Vec<String> {
    let names: Vec<Vec<u16>> = files
        .iter()
        .take(2000)
        .map(|f| {
            let v = wide(f);
            if v.len() < 260 {
                v[4..].to_vec()
            } else {
                v
            }
        })
        .collect();
    let ptrs: Vec<PCWSTR> = names.iter().map(|n| pw(n)).collect();
    if ptrs.is_empty() {
        return vec![];
    }
    let (mut s, mut key) = (0, [0u16; 64]);
    let mut out = vec![];
    unsafe {
        if RmStartSession(&mut s, None, PWSTR(key.as_mut_ptr())).0 != 0 {
            return out;
        }
        if RmRegisterResources(s, Some(&ptrs), None, None).0 == 0 {
            let mut info = vec![RM_PROCESS_INFO::default(); 32];
            let (mut need, mut n, mut why) = (0, 32, 0);
            if RmGetList(s, &mut need, &mut n, Some(info.as_mut_ptr()), &mut why).0 == 0 {
                for i in &info[..n as usize] {
                    let t = until0(&i.strAppName);
                    if !t.is_empty() && !out.contains(&t) {
                        out.push(t)
                    }
                }
            }
        }
        let _ = RmEndSession(s);
    }
    out
}

fn reg(root: HKEY, key: &str, val: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    (unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            val,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut v as *mut u32 as _),
            Some(&mut n),
        )
    }
    .0 == 0)
        .then_some(v)
}
/// Ile bajtów zmieści Kosz tego woluminu. None: Kosza nie ma albo jest wyłączony.
/// Ważne: za duży element powłoka usuwa NA ZAWSZE mimo wszystkich flag (sprawdzone w Windows 11), więc to jedyna prawdziwa zapora.
pub fn bin_capacity(v: &Vol) -> Option<u64> {
    if !fixed(&v.root) {
        return None;
    }
    const POL: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    if [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].iter().any(|k| reg(*k, POL, w!("NoRecycleFiles")).unwrap_or(0) != 0) {
        return None;
    }
    const BB: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket";
    let guid = v.id.trim_start_matches(r"\\?\Volume").trim_end_matches('\\');
    let key = format!(r"{BB}\Volume\{guid}");
    if [BB, &key].iter().any(|k| reg(HKEY_CURRENT_USER, k, w!("NukeOnDelete")).unwrap_or(0) != 0) {
        return None;
    }
    let mut total = 0;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(&v.root), None, Some(&mut total), None) }.ok()?;
    // brak ustawień użytkownika: ostrożnie 4% dysku (system daje od 5%)
    let cap = reg(HKEY_CURRENT_USER, &key, w!("MaxCapacity")).map_or(total / 25, |mb| (mb as u64) << 20);
    let pol = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .iter()
        .filter_map(|k| reg(*k, POL, w!("RecycleBinSize")))
        .min()
        .unwrap_or(100);
    Some(cap.min(total / 100 * pol as u64))
}

/// Ile bajtów leży już w Koszu tego woluminu. None: nie da się odczytać.
pub fn bin_used(v: &Vol) -> Option<u64> {
    let mut i = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    match unsafe { SHQueryRecycleBinW(&HSTRING::from(&v.root), &mut i) } {
        Ok(()) => u64::try_from(i.i64Size).ok(),
        // na tym dysku nikt jeszcze nic nie usuwał
        _ => fs::symlink_metadata(format!("{}$Recycle.Bin", v.root))
            .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
            .then_some(0),
    }
}

/// Osobny wątek z COM: okno programu może mieć własny tryb COM.
pub fn com<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| {
        s.spawn(|| unsafe {
            let ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
            let r = f();
            if ok {
                CoUninitialize()
            }
            r
        })
        .join()
    })
    .unwrap_or_else(|e| std::panic::resume_unwind(e))
}

#[derive(Default)]
struct Seen {
    refused: bool,
    landed: bool,
    hr: i32,
}
#[implement(IFileOperationProgressSink)]
struct Sink(Rc<RefCell<Seen>>);
type R = windows::core::Result<()>;
#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Sink_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> R {
        // bez tej flagi powłoka usunęłaby element na zawsze
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            self.0.borrow_mut().refused = true;
            return Err(E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(&self, _: u32, _: Ref<IShellItem>, hr: HRESULT, new: Ref<IShellItem>) -> R {
        let mut s = self.0.borrow_mut();
        s.landed = new.is_some();
        s.hr = hr.0;
        Ok(())
    }
    fn StartOperations(&self) -> R {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> R {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> R {
        Ok(())
    }
    fn PostRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR, _: HRESULT, _: Ref<IShellItem>) -> R {
        Ok(())
    }
    fn PreMoveItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> R {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> R {
        Ok(())
    }
    fn PreCopyItem(&self, _: u32, _: Ref<IShellItem>, _: Ref<IShellItem>, _: &PCWSTR) -> R {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> R {
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> R {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> R {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> R {
        Ok(())
    }
    fn ResetTimer(&self) -> R {
        Ok(())
    }
    fn PauseTimer(&self) -> R {
        Ok(())
    }
    fn ResumeTimer(&self) -> R {
        Ok(())
    }
}
#[derive(Debug)]
pub enum BinErr {
    /// powłoka chciała usunąć na stałe, przerwane
    Refused,
    /// zniknęło, ale nie trafiło do Kosza
    Gone,
    Io(io::Error),
}
/// `path` bez przedrostka `\\?\` (powłoka go nie rozumie).
pub fn to_bin(path: &str) -> Result<(), BinErr> {
    com(|| unsafe {
        let seen = Rc::new(RefCell::new(Seen::default()));
        let run = || -> windows::core::Result<()> {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(
                FOF_SILENT
                    | FOF_NOCONFIRMATION
                    | FOF_NOERRORUI
                    | FOF_NOCONFIRMMKDIR
                    | FOF_NO_CONNECTED_ELEMENTS
                    | FOF_ALLOWUNDO
                    | FOFX_RECYCLEONDELETE
                    | FOFX_EARLYFAILURE,
            )?;
            let it: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
            let sink: IFileOperationProgressSink = Sink(seen.clone()).into();
            op.DeleteItem(&it, &sink)?;
            op.PerformOperations()?;
            if op.GetAnyOperationsAborted()?.as_bool() {
                return Err(E_ABORT.into());
            }
            Ok(())
        };
        let r = run();
        let s = seen.borrow();
        let there = fs::symlink_metadata(crate::path::vp(path)).is_ok();
        match r {
            _ if s.refused && there => Err(BinErr::Refused),
            _ if !there && s.landed => Ok(()),
            _ if !there => Err(BinErr::Gone),
            Err(e) if s.hr >= 0 => Err(BinErr::Io(io_err(e))),
            _ => Err(BinErr::Io(io_err(windows::core::Error::from_hresult(HRESULT(s.hr))))),
        }
    })
}

fn coinit() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
}
pub fn shell(verb: &str, path: &str) -> io::Result<()> {
    coinit();
    let (v, p) = (HSTRING::from(verb), HSTRING::from(path));
    let dir = HSTRING::from(Path::new(path).parent().unwrap_or(Path::new(path)).as_os_str());
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        lpVerb: PCWSTR(v.as_ptr()),
        lpFile: PCWSTR(p.as_ptr()),
        lpDirectory: PCWSTR(dir.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC | if verb == "properties" { SEE_MASK_INVOKEIDLIST } else { 0 },
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut i) }.map_err(io_err)
}
pub fn select(path: &str) -> io::Result<()> {
    coinit();
    let mut id = std::ptr::null_mut();
    unsafe {
        SHParseDisplayName(&HSTRING::from(path), None, &mut id, 0, None).map_err(io_err)?;
        let r = SHOpenFolderAndSelectItems(id, None, 0).map_err(io_err);
        CoTaskMemFree(Some(id as _));
        r
    }
}

/// (nazwa skrótu, dokąd prowadzi) z Pulpitu (bez podfolderów, bywają ogromne) i menu Start.
pub fn shortcuts() -> Vec<(String, String)> {
    com(|| unsafe {
        let mut dirs: Vec<(bool, PathBuf)> = [
            (false, FOLDERID_Desktop),
            (false, FOLDERID_PublicDesktop),
            (true, FOLDERID_StartMenu),
            (true, FOLDERID_CommonStartMenu),
        ]
        .iter()
        .filter_map(|(deep, f)| {
            let p = SHGetKnownFolderPath(f, KF_FLAG_DEFAULT, None).ok()?;
            let s = OsString::from_wide(p.as_wide());
            CoTaskMemFree(Some(p.0 as _));
            Some((*deep, s.into()))
        })
        .collect();
        let mut out = vec![];
        let Ok(l) = CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER) else { return out };
        let Ok(f) = l.cast::<IPersistFile>() else { return out };
        while let Some((deep, d)) = dirs.pop() {
            for e in fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    if deep {
                        dirs.push((true, p))
                    }
                    continue;
                }
                if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                    continue;
                }
                let mut b = [0u16; 1024];
                if f.Load(&HSTRING::from(p.as_os_str()), STGM_READ).is_ok()
                    && l.GetPath(&mut b, std::ptr::null_mut(), 4).is_ok()
                    && b[0] != 0
                {
                    out.push((p.file_stem().unwrap_or_default().to_string_lossy().into(), until0(&b)));
                }
            }
        }
        out
    })
}
