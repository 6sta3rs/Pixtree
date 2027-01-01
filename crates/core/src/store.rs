//! Zapis ostatniego skanu, żeby okno i agenci nie musieli skanować od nowa.
use crate::tree::*;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once, PoisonError};

const MAGIC: &[u8; 8] = b"PXTREE05";
/// Bez numerów rekordów plików. Czytamy go dalej, ale odświeżyć się nie da: potrzebny jest pełny skan.
const OLD: &[u8; 8] = b"PXTREE04";

/// Plik -> kolejność drzewa zapisanego ostatnio przez ten proces. Blokada pozycji = jeden zapis naraz.
type Slot = Arc<Mutex<(u64, u64)>>;
static SAVED: Mutex<Vec<(PathBuf, Slot)>> = Mutex::new(vec![]);

/// Folder zapisanych skanów, uporządkowany raz na uruchomienie programu.
fn scans() -> PathBuf {
    let d = crate::data_dir().join("skany");
    let _ = std::fs::create_dir_all(&d);
    static CLEAN: Once = Once::new();
    CLEAN.call_once(|| {
        clean(&d, 60);
        rename_old(&d)
    });
    d
}
/// "C:\\" -> %APPDATA%\pixtree\skany\C.scan ; folder -> nazwa z oczyszczonych znaków
pub fn snapshot_path(root: &str) -> PathBuf {
    let n: String = crate::norm(root)
        .to_uppercase()
        .chars()
        .filter(|c| *c != ':')
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    scans().join(format!("{}.scan", n.chars().take(120).collect::<String>()))
}
/// Dawniej skany miały rozszerzenie .pxt, które teraz ma archiwum. Zmiana nazwy oszczędza ponownego skanowania.
/// Z dwóch skanów tego samego miejsca zostaje nowszy, bo starsza wersja programu mogła działać już po zmianie.
fn rename_old(dir: &Path) {
    let when = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        let scan = || {
            let mut m = [0; 6];
            std::fs::File::open(&p)?.read_exact(&mut m).map(|_| m == MAGIC[..6])
        };
        if p.extension().is_some_and(|x| x == "pxt") && scan().unwrap_or(false) {
            let new = p.with_extension("scan");
            let _ = if when(&p) > when(&new) { std::fs::rename(&p, new) } else { std::fs::remove_file(&p) };
        }
    }
}
/// Usuwa pliki tymczasowe po zapisach przerwanych razem z programem ("C.1234.tmp").
/// Trwający zapis jest bezpieczny: otwartego pliku nie da się usunąć, a tuż przed zmianą nazwy jest młodszy niż `secs`.
fn clean(dir: &Path, secs: u64) {
    let ours = |n: &str| {
        n.strip_suffix(".tmp").and_then(|n| n.rsplit_once('.')).is_some_and(|(root, pid)| {
            root.chars().all(|c| c.is_alphanumeric() || c == '_') && pid.parse::<u32>().is_ok()
        })
    };
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = || e.metadata().ok()?.modified().ok()?.elapsed().ok().filter(|a| a.as_secs() >= secs);
        if e.file_name().to_str().is_some_and(ours) && old().is_some() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
/// Zapisane skany, najnowszy pierwszy.
pub fn snapshots() -> Vec<PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(scans())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "scan"))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|x| x.1).collect()
}
fn put(w: &mut impl Write, b: &[u8]) -> io::Result<()> {
    w.write_all(&(b.len() as u32).to_le_bytes())?;
    w.write_all(b)
}
fn u32r(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}
fn u64r(r: &mut impl Read) -> io::Result<u64> {
    let mut b = [0; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}
fn get(r: &mut impl Read) -> io::Result<String> {
    let n = u32r(r)? as usize;
    if n > 1 << 20 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut b = vec![0; n];
    r.read_exact(&mut b)?;
    String::from_utf8(b).map_err(|_| io::ErrorKind::InvalidData.into())
}

impl Tree {
    /// Usunięte po skanie pliki nie są zapisywane. Można wołać z wielu wątków: nowsze drzewo nigdy nie ustąpi starszemu,
    /// a zapis starszego nic wtedy nie robi.
    pub fn save(&self, p: &Path) -> io::Result<()> {
        let slot = {
            let mut all = SAVED.lock().unwrap_or_else(PoisonError::into_inner);
            let i = all.iter().position(|x| x.0 == p).unwrap_or_else(|| {
                all.push((p.into(), Slot::default()));
                all.len() - 1
            });
            all[i].1.clone()
        };
        let mut last = slot.lock().unwrap_or_else(PoisonError::into_inner);
        if *last > self.order {
            return Ok(());
        }
        let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
        let r = self.write(&tmp).and_then(|_| std::fs::rename(&tmp, p));
        match r {
            Ok(()) => *last = self.order,
            Err(_) => drop(std::fs::remove_file(&tmp)), // na pełnym dysku zająłby resztę miejsca
        }
        r
    }
    fn write(&self, tmp: &Path) -> io::Result<()> {
        let mut lap = std::time::Instant::now();
        // bez współdzielenia: sprzątanie w drugim procesie nie usunie pliku w trakcie pisania
        let f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(tmp)?;
        let mut w = BufWriter::with_capacity(1 << 20, f);
        w.write_all(MAGIC)?;
        put(&mut w, self.root.as_bytes())?;
        w.write_all(&self.scanned_at.to_le_bytes())?;
        w.write_all(&self.secs.to_bits().to_le_bytes())?;
        w.write_all(&[self.fast as u8])?;
        w.write_all(&(self.denied.len() as u32).to_le_bytes())?;
        for d in &self.denied {
            put(&mut w, d.as_bytes())?
        }
        let mut new = vec![u32::MAX; self.nodes.len()];
        let mut n = 0u32;
        self.walk(ROOT, &mut |i, _| {
            new[i as usize] = n;
            n += 1;
            true
        });
        w.write_all(&n.to_le_bytes())?;
        let mut err = None;
        self.walk(ROOT, &mut |i, x| {
            if i == ROOT || err.is_some() {
                return true;
            }
            let (s, a) = if x.is_dir() { (0, 0) } else { (x.size, x.alloc) };
            let name = self.name(i).as_bytes();
            let mut b = [0u8; 32];
            b[..2].copy_from_slice(&(name.len() as u16).to_le_bytes());
            b[2..4].copy_from_slice(&x.flags.to_le_bytes());
            b[4..8].copy_from_slice(&new[x.parent as usize].to_le_bytes());
            b[8..12].copy_from_slice(&x.mtime.to_le_bytes());
            b[12..20].copy_from_slice(&s.to_le_bytes());
            b[20..28].copy_from_slice(&a.to_le_bytes());
            b[28..].copy_from_slice(&x.rec.to_le_bytes());
            if let Err(e) = w.write_all(&b).and_then(|_| w.write_all(name)) {
                err = Some(e)
            }
            true
        });
        if let Some(e) = err {
            return Err(e);
        }
        w.write_all(&self.serial.to_le_bytes())?;
        w.write_all(&self.journal.0.to_le_bytes())?;
        w.write_all(&self.journal.1.to_le_bytes())?;
        let dirs: Vec<u8> = self
            .dirs
            .iter()
            .filter(|d| new[d.1 as usize] != u32::MAX)
            .flat_map(|d| (d.0 as u64 | (new[d.1 as usize] as u64) << 32).to_le_bytes())
            .collect();
        w.write_all(&(dirs.len() as u32 / 8).to_le_bytes())?;
        w.write_all(&dirs)?;
        crate::lap(&mut lap, "zapis: układanie i pisanie");
        w.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        crate::lap(&mut lap, "zapis: sync");
        Ok(())
    }
    pub fn load(p: &Path) -> io::Result<Tree> {
        let mut lap = std::time::Instant::now();
        let mut r = BufReader::with_capacity(1 << 20, std::fs::File::open(p)?);
        let mut m = [0; 8];
        r.read_exact(&mut m)?;
        let old = &m == OLD;
        if &m != MAGIC && !old {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let root = get(&mut r)?;
        let at = u64r(&mut r)?;
        let secs = f32::from_bits(u32r(&mut r)?);
        let mut fast = [0];
        r.read_exact(&mut fast)?;
        let denied = (0..u32r(&mut r)?).map(|_| get(&mut r)).collect::<io::Result<Vec<_>>>()?;
        let n = u32r(&mut r)? as usize;
        let mut b = Builder::new(n.min(20_000_000));
        let (mut h, mut name) = ([0u8; 32], vec![]);
        for _ in 1..n {
            r.read_exact(&mut h[..if old { 28 } else { 32 }])?;
            name.resize(u16::from_le_bytes([h[0], h[1]]) as usize, 0);
            r.read_exact(&mut name)?;
            let s = std::str::from_utf8(&name).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
            let u = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
            let q = |i: usize| u64::from_le_bytes(h[i..i + 8].try_into().unwrap());
            let id = b.push(u(4), s, q(12), q(20), u(8), u16::from_le_bytes([h[2], h[3]]));
            b.node_mut(id).rec = u(28);
        }
        crate::lap(&mut lap, "odczyt: węzły");
        let len = b.len() as u32;
        let serial = u32r(&mut r)?;
        let journal = (u64r(&mut r)?, u64r(&mut r)? as i64);
        let k = u32r(&mut r)?;
        let dirs = (0..k.min(len))
            .map(|_| u64r(&mut r).map(|x| (x as u32, (x >> 32) as Id)))
            .collect::<io::Result<Vec<_>>>()?;
        if dirs.iter().any(|d| d.1 >= len) {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut t = b.finish(&root);
        (t.serial, t.journal, t.dirs) = (serial, if old { (0, 0) } else { journal }, dirs);
        (t.scanned_at, t.secs, t.fast, t.denied) = (at, secs, fast[0] != 0, denied);
        Ok(t)
    }
}

#[cfg(test)]
mod tests;
