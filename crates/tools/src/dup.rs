use crate::DupProgress;
use px_core::{Id, Tree, CLOUD, LINK};
use rayon::prelude::*;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    fs::{File, OpenOptions},
    io::Read,
    mem::{size_of, zeroed},
    os::windows::{
        fs::{FileExt, MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    sync::atomic::Ordering::Relaxed,
};
use windows_sys::Win32::{
    Storage::FileSystem::*,
    System::{Ioctl::*, IO::DeviceIoControl},
};

const PART: u64 = 16 << 10;
type Hash = [u8; 32];
type FileId = (u64, [u8; 16]);
struct Item {
    size: u64,
    hash: Hash,
    id: Id,
}

/// Ścieżka bez limitu 260 znaków i bez "poprawiania" dziwnych nazw.
fn verbatim(p: String) -> String {
    if p.as_bytes().get(1) == Some(&b':') {
        format!("\\\\?\\{p}")
    } else {
        p
    }
}
fn open(t: &Tree, id: Id, size: u64, flags: u32) -> Option<File> {
    let f =
        OpenOptions::new().read(true).custom_flags(flags | FILE_FLAG_OPEN_NO_RECALL).open(verbatim(t.path(id))).ok()?;
    let m = f.metadata().ok()?;
    let cloud = FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    (m.is_file() && m.len() == size && m.file_attributes() & cloud == 0).then_some(f)
}
/// None: system plików bez identyfikatorów (FAT), a więc i bez twardych dowiązań
fn file_id(f: &File) -> Option<FileId> {
    // SAFETY: bufor ma podany rozmiar, uchwyt żyje
    unsafe {
        let mut i: FILE_ID_INFO = zeroed();
        (GetFileInformationByHandleEx(
            f.as_raw_handle(),
            FileIdInfo,
            &mut i as *mut _ as _,
            size_of::<FILE_ID_INFO>() as u32,
        ) != 0)
            .then_some((i.VolumeSerialNumber, i.FileId.Identifier))
    }
}
/// Skrót pierwszych i ostatnich 16 KB; pliki do 32 KB w całości.
fn ends(t: &Tree, id: Id, size: u64) -> Option<(Hash, Option<FileId>)> {
    let f = open(t, id, size, FILE_FLAG_RANDOM_ACCESS)?;
    let mut b = [0; 2 * PART as usize];
    let b = &mut b[..size.min(2 * PART) as usize];
    let read = |b: &mut [u8], at: u64| {
        let mut i = 0;
        while i < b.len() {
            i += f.seek_read(&mut b[i..], at + i as u64).ok().filter(|&n| n > 0)?
        }
        Some(())
    };
    let (x, y) = b.split_at_mut(size.min(PART) as usize);
    read(x, 0)?;
    read(y, size - y.len() as u64)?;
    Some((blake3::hash(b).into(), file_id(&f)))
}
fn full(t: &Tree, id: Id, size: u64, p: &DupProgress, b: &mut Vec<u8>) -> Option<Hash> {
    let mut counted = 0;
    let h = (|| {
        let mut f = open(t, id, size, FILE_FLAG_SEQUENTIAL_SCAN)?;
        b.resize(1 << 20, 0);
        let (mut h, mut at) = (blake3::Hasher::new(), 0);
        loop {
            if p.cancel.load(Relaxed) {
                return None;
            }
            let n = f.read(b).ok()?;
            if n == 0 {
                break;
            }
            h.update(&b[..n]);
            at += n as u64;
            if at > size {
                return None;
            }
            let c = at.saturating_sub(2 * PART); // końcówki policzył już pierwszy etap
            p.done.fetch_add(c - counted, Relaxed);
            counted = c;
        }
        (at == size && f.metadata().ok()?.len() == size).then(|| h.finalize().into())
    })();
    p.done.fetch_add(size.saturating_sub(2 * PART) - counted, Relaxed);
    h
}
/// Dysk talerzowy albo nieznany (USB, sieć): czytamy jednym wątkiem, bo głowica nie lubi skakać.
fn slow_seek(root: &str) -> bool {
    let Some(d) = root.get(..2).filter(|d| d.ends_with(':')) else { return true };
    let Ok(f) = OpenOptions::new().access_mode(0).open(format!("\\\\.\\{d}")) else { return true };
    // SAFETY: struktury POD o podanych rozmiarach, uchwyt żyje
    unsafe {
        let (mut q, mut r, mut n): (STORAGE_PROPERTY_QUERY, DEVICE_SEEK_PENALTY_DESCRIPTOR, u32) = zeroed();
        q.PropertyId = StorageDeviceSeekPenaltyProperty;
        q.QueryType = PropertyStandardQuery;
        DeviceIoControl(
            f.as_raw_handle(),
            IOCTL_STORAGE_QUERY_PROPERTY,
            &q as *const _ as _,
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            &mut r as *mut _ as _,
            size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32,
            &mut n,
            std::ptr::null_mut(),
        ) == 0
            || r.IncursSeekPenalty
    }
}
/// Grupy co najmniej 2 plików o tym samym rozmiarze i skrócie.
fn groups(mut v: Vec<Item>) -> Vec<Vec<Item>> {
    v.par_sort_unstable_by_key(|x| (Reverse(x.size), x.hash, x.id));
    let mut out: Vec<Vec<Item>> = vec![];
    for x in v {
        match out.last_mut() {
            Some(g) if g[0].size == x.size && g[0].hash == x.hash => g.push(x),
            _ => out.push(vec![x]),
        }
    }
    out.retain(|g| g.len() > 1);
    out
}

/// Grupy identycznych plików (rozmiar, potem początek i koniec, potem pełny skrót), od największej straty miejsca.
/// Pomija puste, niedostępne, zmienione od skanu i będące tylko w chmurze; z twardych dowiązań bierze jedno. Po przerwaniu: pusto.
pub fn duplicates(t: &Tree, from: Id, min: u64, p: &DupProgress) -> Vec<Vec<Id>> {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(slow_seek(&t.root) as usize).build(); // 0 = tyle co rdzeni
    match pool {
        Ok(x) => x.install(|| run(t, from, min, p)),
        Err(_) => run(t, from, min, p),
    }
}
fn run(t: &Tree, from: Id, min: u64, p: &DupProgress) -> Vec<Vec<Id>> {
    let stop = || p.cancel.load(Relaxed);
    let mut v: Vec<(u64, Id)> = vec![];
    t.walk(from, &mut |i, n| {
        if !n.is_dir() && n.flags & (LINK | CLOUD) == 0 && n.size >= min.max(1) {
            v.push((n.size, i))
        }
        n.flags & LINK == 0
    });
    let mut count = HashMap::<u64, u32>::new();
    for x in &v {
        *count.entry(x.0).or_default() += 1
    }
    v.retain(|x| count[&x.0] > 1);
    p.done.store(0, Relaxed);
    p.total.store(v.iter().map(|x| x.0).sum(), Relaxed);

    let ends: Vec<_> = v
        .par_iter()
        .map(|&(size, id)| {
            if stop() {
                return None;
            }
            let r = ends(t, id, size);
            p.done.fetch_add(if r.is_some() { size.min(2 * PART) } else { size }, Relaxed);
            r.map(|(hash, f)| (Item { size, hash, id }, f))
        })
        .collect();
    if stop() {
        return vec![];
    }
    let left = |x: &Item| x.size.saturating_sub(2 * PART);
    let all: u64 = ends.iter().flatten().map(|x| left(&x.0)).sum();
    let mut seen = HashSet::new();
    let g = groups(ends.into_iter().flatten().filter(|x| x.1.is_none_or(|f| seen.insert(f))).map(|x| x.0).collect());
    p.done.fetch_add(all - g.iter().flatten().map(left).sum::<u64>(), Relaxed);

    let mut v: Vec<Item> = g.into_iter().flatten().collect();
    v.sort_unstable_by_key(|x| x.id);
    let v: Vec<Option<Item>> = v
        .into_par_iter()
        .map_init(Vec::new, |b, x| {
            if x.size <= 2 * PART {
                Some(x)
            } else {
                full(t, x.id, x.size, p, b).map(|hash| Item { hash, ..x })
            }
        })
        .collect();
    if stop() {
        return vec![];
    }
    let mut g = groups(v.into_iter().flatten().collect());
    g.sort_by_key(|g| Reverse(g[0].size * (g.len() as u64 - 1)));
    g.into_iter().map(|g| g.into_iter().map(|x| x.id).collect()).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use px_core::{Builder, DIR, ROOT};
    use std::{fs, path::PathBuf};
    pub struct Tmp(pub PathBuf);
    impl Tmp {
        pub fn new(n: &str) -> Self {
            let d = std::env::temp_dir().join(format!("pixtree-test-{n}-{}", std::process::id()));
            fs::create_dir_all(&d).unwrap();
            Tmp(d)
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finds_only_real_duplicates() {
        let d = Tmp::new("dup");
        let mut b = Builder::new(16);
        let sub = b.push(ROOT, "sub", 0, 0, 0, DIR);
        fs::create_dir(d.0.join("sub")).unwrap();
        let big: Vec<u8> = (0..3_000_000u32).map(|i| ((i * 7) >> 3) as u8).collect();
        let mut mid = big.clone();
        mid[1_500_000] ^= 1; // różnica tylko w środku
        let mut add = |p, name: &str, data: &[u8], fl| {
            let f = if p == ROOT { d.0.join(name) } else { d.0.join("sub").join(name) };
            fs::write(f, data).unwrap();
            b.push(p, name, data.len() as u64, 0, 0, fl)
        };
        let a = add(ROOT, "a", &big, 0);
        let c = add(sub, "ć", &big, 0);
        add(ROOT, "mid", &mid, 0);
        add(ROOT, "cloud", &big, CLOUD);
        let s1 = add(ROOT, "s1", b"tak samo", 0);
        let s2 = add(sub, "s2", b"tak samo", 0);
        add(ROOT, "s3", b"inaczej!", 0);
        add(ROOT, "e1", b"", 0);
        add(ROOT, "e2", b"", 0);
        add(ROOT, "zmieniony", &big, 0);
        fs::hard_link(d.0.join("a"), d.0.join("hard")).unwrap();
        b.push(ROOT, "hard", big.len() as u64, 0, 0, 0);
        b.push(ROOT, "brak", big.len() as u64, 0, 0, 0);
        fs::write(d.0.join("zmieniony"), b"x").unwrap();
        let t = b.finish(d.0.to_str().unwrap());
        let p = DupProgress::default();
        assert_eq!(duplicates(&t, ROOT, 0, &p), [vec![a, c], vec![s1, s2]]);
        assert_eq!(p.done.into_inner(), p.total.into_inner());
        assert_eq!(duplicates(&t, ROOT, 1000, &DupProgress::default()), [vec![a, c]]);
        assert!(duplicates(&t, sub, 0, &DupProgress::default()).is_empty());
        assert!(duplicates(&t, ROOT, 0, &DupProgress { cancel: true.into(), ..Default::default() }).is_empty());
    }
    #[test]
    fn unknown_drive_is_slow() {
        println!("wolne szukanie: C: {} D: {}", slow_seek("C:\\"), slow_seek("D:\\"));
        assert!(slow_seek("\\\\srv\\x"));
    }
}
