//! Zwykły skan: wiele wątków czyta foldery przez NtQueryDirectoryFile (rozmiary bez otwierania plików).
use crate::{flags, name_hash, rank, sys, u32_at, u64_at, unix, utf8, Progress, STOP};
use px_core::{fmt_num, Builder, Id, Tree, CLOUD, DENIED, DIR, LINK, ROOT};
use std::{
    collections::{BTreeMap, HashMap},
    ffi::c_void,
    ptr::null_mut,
    sync::{atomic::Ordering::Relaxed, Condvar, Mutex},
    time::Duration,
};
use windows_sys::Win32::Foundation::{
    HANDLE, NTSTATUS, STATUS_DELETE_PENDING, STATUS_NO_MORE_FILES, STATUS_NO_SUCH_FILE, STATUS_OBJECT_NAME_NOT_FOUND,
    STATUS_OBJECT_PATH_NOT_FOUND, UNICODE_STRING,
};
use windows_sys::Win32::Storage::FileSystem::GetCompressedFileSizeW;

#[repr(C)]
struct ObjAttr {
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
    fn NtQueryDirectoryFile(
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
    fn RtlSetThreadPlaceholderCompatibilityMode(mode: i8) -> i8;
}

pub struct Task {
    pub id: Id,
    pub top: u32,
    pub rank: u64,
    pub rec: u32,
    pub path: Box<[u16]>,
}
/// Pliki folderu sprzed odświeżenia: nazwa -> (rozmiar, na dysku, data, znaczniki)
pub type Files = HashMap<String, (u64, u64, u32, u16)>;
#[derive(Default)]
pub struct Shared {
    pub b: Builder,
    pub stack: Vec<Task>,
    /// dysk talerzowy: foldery w kolejności położenia, głowica jedzie w jedną stronę
    pub sweep: Option<(BTreeMap<(u32, Id), Task>, (u32, Id))>,
    /// odświeżanie: podfoldery już znane (nie wchodzimy) i stare pliki; na końcu zostają te, których już nie ma
    pub known: HashMap<Id, HashMap<String, (Id, u32)>>,
    pub files: HashMap<Id, Files>,
    pub dirs: Vec<(u32, Id)>,
    pub busy: usize,
    pub top: Vec<(String, u64, u64)>,
    /// NTFS: numer rekordu MFT -> pierwszy węzeł tego pliku (0 = jeszcze nie było)
    pub seen: Vec<Id>,
    pub denied: Vec<String>,
    pub root_error: Option<NTSTATUS>,
}
impl Shared {
    fn put(&mut self, t: Task) {
        match &mut self.sweep {
            Some((m, _)) => {
                m.insert((t.rec, t.id), t);
            }
            None => self.stack.push(t),
        }
    }
    fn pop(&mut self) -> Option<Task> {
        let Some((m, at)) = &mut self.sweep else { return self.stack.pop() };
        let k = *m.range(*at..).next().or_else(|| m.iter().next())?.0;
        *at = k;
        m.remove(&k)
    }
}
struct Entry {
    name: (u32, u32),
    size: u64,
    alloc: u64,
    rec: usize,
    mtime: u32,
    flags: u16,
    path: Option<Box<[u16]>>,
}

/// Otwiera folder do wylistowania; `path` w postaci \??\C:\...
fn open_dir(path: &[u16]) -> Result<sys::Handle, NTSTATUS> {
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
fn packed_size(parent: &[u16], name: &[u8]) -> u64 {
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
fn show(path: &[u16]) -> String {
    let s = String::from_utf16_lossy(path.get(4..).unwrap_or(&[]));
    match s.strip_prefix("UNC\\") {
        Some(r) => format!("\\\\{r}"),
        None => s,
    }
}

/// Wpisy z bufora FILE_ID_FULL_DIR_INFORMATION.
fn parse(buf: &[u8], parent: &[u16], cluster: u64, names: &mut String, out: &mut Vec<Entry>) -> Option<()> {
    let mut o = 0;
    loop {
        let b = buf.get(o..)?;
        let name = b.get(80..80 + u32_at(b, 60)? as usize)?;
        if name != b".\0" && name != b".\0.\0" {
            let attr = u32_at(b, 56)?;
            let dir = attr & 0x10 != 0;
            let f = flags(dir, attr, u32_at(b, 64)?); // EaSize = tag, gdy to reparse point
            let start = names.len() as u32;
            utf8(name, names);
            let (mut size, mut alloc) = (u64_at(b, 40)?, u64_at(b, 48)?);
            if dir {
                (size, alloc) = (0, 0)
            }
            if cluster > 0 && f & (LINK | CLOUD) == 0 {
                // plik spakowany przez system (WOF) ma w spisie 0 bajtów, choć zajmuje miejsce: takich jest mało, dopytujemy
                if alloc == 0 && size > 0 {
                    alloc = packed_size(parent, name)
                }
                // niepełny klaster: mały plik trzymany w samej tabeli MFT, nie zajmuje nic
                if alloc % cluster != 0 {
                    alloc = 0
                }
            }
            let path = (dir && f & (LINK | CLOUD) == 0).then(|| {
                let mut p = Vec::with_capacity(parent.len() + 1 + name.len() / 2);
                p.extend_from_slice(parent);
                if p.last() != Some(&92) {
                    p.push(92)
                }
                p.extend(name.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])));
                p.into_boxed_slice()
            });
            let rec = (u64_at(b, 72)? & 0xFFFF_FFFF_FFFF) as usize;
            out.push(Entry {
                name: (start, names.len() as u32),
                size,
                alloc,
                rec,
                mtime: unix(u64_at(b, 24)?),
                flags: f,
                path,
            });
        }
        match u32_at(b, 0)? {
            0 => return Some(()),
            n => o += n as usize,
        }
    }
}

fn worker(m: &Mutex<Shared>, cv: &Condvar, p: &Progress, cluster: u64) {
    sys::quiet();
    // chcemy widzieć prawdziwe znaczniki plików z chmury (PHCM_EXPOSE_PLACEHOLDERS)
    unsafe {
        RtlSetThreadPlaceholderCompatibilityMode(2);
    }
    let mut buf = vec![0u64; 8 << 10]; // 64 KB, wyrównane do 8; większy bufor był wolniejszy
    let (mut names, mut list) = (String::new(), Vec::new());
    let mut s = m.lock().unwrap();
    loop {
        let t = loop {
            if p.cancel.load(Relaxed) {
                return;
            }
            if let Some(t) = s.pop() {
                break t;
            }
            if s.busy == 0 {
                cv.notify_all();
                return;
            }
            s = cv.wait_timeout(s, Duration::from_millis(50)).unwrap().0;
        };
        s.busy += 1;
        drop(s);

        let h = open_dir(&t.path);
        let err = loop {
            let st = match &h {
                Err(e) => *e,
                Ok(h) => {
                    let mut io = [0usize; 2];
                    let st = unsafe {
                        NtQueryDirectoryFile(
                            h.0,
                            null_mut(),
                            null_mut(),
                            null_mut(),
                            &mut io,
                            buf.as_mut_ptr() as *mut _,
                            (buf.len() * 8) as u32,
                            38,
                            0,
                            null_mut(),
                            0,
                        )
                    };
                    if st == 0 && io[1] > 0 {
                        let bytes =
                            unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, io[1].min(buf.len() * 8)) };
                        names.clear();
                        parse(bytes, &t.path, cluster, &mut names, &mut list);
                        add(&mut m.lock().unwrap(), cv, p, &t, &names, &mut list, cluster > 0);
                        if p.cancel.load(Relaxed) {
                            return;
                        }
                        continue;
                    }
                    st
                }
            };
            break st;
        };
        drop(h);
        s = m.lock().unwrap();
        match err {
            0 | STATUS_NO_MORE_FILES | STATUS_NO_SUCH_FILE => {}
            e if t.id == ROOT => s.root_error = Some(e),
            // folder zniknął w trakcie skanu
            STATUS_OBJECT_NAME_NOT_FOUND | STATUS_OBJECT_PATH_NOT_FOUND | STATUS_DELETE_PENDING => {}
            _ => {
                s.b.node_mut(t.id).flags |= DENIED;
                // odświeżanie bez uprawnień: zostaje to, co widział skan z uprawnieniami
                s.known.remove(&t.id);
                for (n, (size, alloc, mtime, f)) in s.files.remove(&t.id).unwrap_or_default() {
                    s.b.push(t.id, &n, size, alloc, mtime, f);
                }
                s.denied.push(show(&t.path));
            }
        }
        s.busy -= 1;
    }
}

/// Dopisuje wpisy jednego folderu do drzewa i kolejki.
fn add(s: &mut Shared, cv: &Condvar, p: &Progress, t: &Task, names: &str, list: &mut Vec<Entry>, ntfs: bool) {
    let (mut files, mut bytes, mut dirs) = (0, 0, 0);
    for mut e in list.drain(..) {
        let name = &names[e.name.0 as usize..e.name.1 as usize];
        let dir = e.flags & DIR != 0;
        if e.path.is_some() {
            if let Some(m) = s.known.get_mut(&t.id) {
                if m.get(name).is_some_and(|x| x.1 as usize == e.rec) {
                    m.remove(name);
                    continue;
                }
            }
        }
        // twardy link policzony już gdzie indziej zostaje zerem
        if !dir {
            if let Some(&(0, 0, m, _)) = s.files.get(&t.id).and_then(|f| f.get(name)) {
                if m == e.mtime {
                    (e.size, e.alloc) = (0, 0)
                }
            }
        }
        let next = s.b.len() as Id;
        // rekordy MFT są numerowane po kolei, więc wystarczy tablica; limit chroni przed bzdurnym numerem
        if ntfs && !dir && e.rec < 1 << 28 {
            if e.rec >= s.seen.len() {
                s.seen.resize((e.rec + 1).next_power_of_two(), 0)
            }
            let first = s.seen[e.rec];
            if first == 0 {
                s.seen[e.rec] = next
            } else {
                let parent = s.b.node_mut(first).parent;
                // ranga folderu czeka w jego polu `alloc` (zerowana przed finish)
                if t.rank < s.b.node_mut(parent).alloc {
                    let x = s.b.node_mut(first);
                    (x.size, x.alloc) = (0, 0);
                    s.seen[e.rec] = next;
                } else {
                    (e.size, e.alloc) = (0, 0)
                }
            }
            if first == 0 {
                bytes += e.alloc
            }
        } else {
            bytes += e.alloc
        }
        files += !dir as u64;
        let r = if dir { rank(t.rank, name_hash(name)) } else { 0 };
        let id = s.b.push(t.id, name, e.size, if dir { r } else { e.alloc }, e.mtime, e.flags);
        if dir {
            let top = if t.id == ROOT {
                s.top.push((name.into(), 0, 0));
                s.top.len() as u32 - 1
            } else {
                t.top
            };
            if let Some(path) = e.path {
                if e.rec <= u32::MAX as usize {
                    s.dirs.push((e.rec as u32, id))
                }
                s.put(Task { id, top, rank: r, rec: e.rec as u32, path });
                dirs += 1
            }
        }
    }
    if let Some(x) = s.top.get_mut(t.top as usize) {
        x.1 += bytes;
        x.2 += files
    }
    p.files.fetch_add(files, Relaxed);
    p.bytes.fetch_add(bytes, Relaxed);
    if dirs > 1 {
        cv.notify_all()
    }
}

pub fn scan(root: &str, p: &Progress) -> Result<Tree, String> {
    let d = sys::probe(&sys::volume_of(root)).unwrap_or_default();
    let cpus = std::thread::available_parallelism().map_or(4, |n| n.get());
    // zimny dysk: wątki czekają na odczyt i dwa razy więcej niż rdzeni pomaga; rozgrzany: 16, 24 i 32 wątki dają to samo (zmierzone)
    let threads = if d.spinning == Some(true) || d.bus == "USB" { 4 } else { (cpus * 2).clamp(8, 32) };
    let cap = if root.len() == 3 { (d.total.saturating_sub(d.free) / 128_000).min(4_000_000) as usize } else { 1000 };
    let path = match root.strip_prefix("\\\\") {
        Some(r) => format!("\\??\\UNC\\{r}"),
        None => format!("\\??\\{root}"),
    };
    let task = Task { id: ROOT, top: u32::MAX, rank: 0, rec: 0, path: path.encode_utf16().collect() };
    let hdd = threads == 4;
    let s = Shared {
        b: Builder::new(cap),
        stack: vec![task],
        sweep: hdd.then(Default::default),
        dirs: sys::record(root).map(|r| (r, ROOT)).into_iter().collect(),
        ..Default::default()
    };
    let mut lap = std::time::Instant::now();
    let s = run(s, threads, if d.fs == "NTFS" && !d.network { d.cluster as u64 } else { 0 }, p)?;
    px_core::lap(&mut lap, "skan: czytanie folderów");
    if let Some(e) = s.root_error {
        return Err(match e as u32 {
            0xC000_0022 => format!("Brak dostępu do {root}"),
            0xC000_0034 | 0xC000_003A | 0xC000_0103 => format!("Nie ma takiego folderu: {root}"),
            e => format!("Nie można otworzyć {root} (błąd {e:08X})"),
        });
    }
    Ok(tree(s, root, p))
}
/// Kończy zadania z kolejki. `cluster` > 0: lokalny NTFS, rozpoznajemy twarde linki i pliki w MFT.
pub fn run(mut s: Shared, threads: usize, cluster: u64, p: &Progress) -> Result<Shared, String> {
    if s.sweep.is_some() {
        for t in std::mem::take(&mut s.stack) {
            s.put(t)
        }
    }
    let m = Mutex::new(s);
    let cv = Condvar::new();
    std::thread::scope(|sc| {
        let w: Vec<_> = (0..threads).map(|_| sc.spawn(|| worker(&m, &cv, p, cluster))).collect();
        while w.iter().any(|w| !w.is_finished()) {
            let (top, cur) = {
                let s = m.lock().unwrap();
                (s.top.clone(), s.sweep.as_ref().map_or(s.stack.last(), |x| x.0.values().next()).map(|t| show(&t.path)))
            };
            *p.top.lock().unwrap() = top;
            if let Some(c) = cur {
                *p.current.lock().unwrap() = c
            }
            for _ in 0..10 {
                if w.iter().all(|w| w.is_finished()) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10))
            }
        }
    });
    if p.cancel.load(Relaxed) {
        return Err(STOP.into());
    }
    Ok(m.into_inner().unwrap())
}
pub fn tree(s: Shared, root: &str, p: &Progress) -> Tree {
    let Shared { mut b, mut denied, mut dirs, .. } = s;
    *p.current.lock().unwrap() = format!("Układam {} plików", fmt_num(p.files.load(Relaxed)));
    for i in 0..b.len() as Id {
        let n = b.node_mut(i);
        if n.is_dir() {
            n.alloc = 0
        }
    }
    let mut t = b.finish(root);
    denied.sort_unstable();
    dirs.sort_unstable();
    (t.denied, t.dirs) = (denied, dirs);
    t
}

#[cfg(test)]
mod t {
    use super::*;
    use crate::{scan, Mode};
    use std::{fs, os::windows::fs::OpenOptionsExt, path::PathBuf, process::Command};

    #[test]
    fn real_folder() {
        let dir = std::env::temp_dir().join(format!("pixtree-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        struct Clean(PathBuf);
        impl Drop for Clean {
            fn drop(&mut self) {
                let _ = fs::remove_dir(self.0.join("petla"));
                let _ = fs::remove_dir_all(format!("\\\\?\\{}", self.0.display()));
            }
        }
        let _c = Clean(dir.clone());
        fs::write(dir.join("zażółć 日本 🦀.bin"), vec![1; 10_000]).unwrap();
        fs::write(dir.join("maly.txt"), "abc").unwrap();
        fs::create_dir_all(dir.join("pusty/też pusty")).unwrap();
        fs::write(dir.join("a.bin"), vec![1; 50_000]).unwrap();
        fs::create_dir(dir.join("winsxs")).unwrap();
        fs::hard_link(dir.join("a.bin"), dir.join("winsxs/b.bin")).unwrap();
        let long =
            format!("\\\\?\\{}\\{}", dir.display(), ["d".repeat(120), "e".repeat(120), "f".repeat(120)].join("\\"));
        fs::create_dir_all(&long).unwrap();
        fs::write(format!("{long}\\x"), vec![1; 5000]).unwrap();
        fs::write(format!("{long}\\kropka."), "1").unwrap();
        assert!(Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(dir.join("petla"))
            .arg(&dir)
            .output()
            .unwrap()
            .status
            .success());
        let _lock = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(0)
            .open(dir.join("zajęty"))
            .unwrap();

        fs::write(dir.join("spakowany.txt"), "pixtree ".repeat(50_000)).unwrap();
        assert!(Command::new("compact")
            .args(["/c", "/exe:xpress4k"])
            .arg(dir.join("spakowany.txt"))
            .output()
            .unwrap()
            .status
            .success());

        let p = Progress::default();
        let root = dir.to_str().unwrap();
        let t = scan(root, Mode::Normal, &p).unwrap();
        let r = t.get(ROOT);
        assert_eq!((r.files, r.size), (8, 10_000 + 3 + 50_000 + 5000 + 1 + 400_000));
        assert_eq!(p.files.load(Relaxed), 8);
        assert_eq!(p.bytes.load(Relaxed), r.alloc);
        let n = |s: &str| t.get(t.find(&format!("{root}\\{s}")).unwrap_or_else(|| panic!("brak {s}")));
        assert_eq!(n("petla").flags, DIR | LINK);
        assert!(!n("petla").has_kids());
        assert!(n("pusty\\też pusty").is_dir());
        assert_eq!((n("a.bin").size, n("winsxs\\b.bin").size), (50_000, 0));
        assert_eq!(n("zażółć 日本 🦀.bin").alloc, 12288);
        assert!((4096..100_000).contains(&n("spakowany.txt").alloc), "{}", n("spakowany.txt").alloc);
        assert_eq!(n("maly.txt").alloc, 0);
        assert!(n("a.bin").mtime > 1_700_000_000);
        assert!(t.denied.is_empty() && !t.fast);

        assert!(scan(&format!("{root}\\nie ma"), Mode::Normal, &p).is_err_and(|e| e.starts_with("Nie ma")));
        assert!(scan(root, Mode::Fast, &p).is_err());
        p.cancel.store(true, Relaxed);
        assert_eq!(scan(root, Mode::Normal, &p).err().unwrap(), STOP);
    }
}
