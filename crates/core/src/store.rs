//! Zapis ostatniego skanu, żeby okno i agenci nie musieli skanować od nowa.
use crate::tree::*;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"PXTREE04";

/// "C:\\" -> %APPDATA%\pixtree\skany\C.pxt ; folder -> nazwa z oczyszczonych znaków
pub fn snapshot_path(root: &str) -> PathBuf {
    let d = crate::data_dir().join("skany");
    let _ = std::fs::create_dir_all(&d);
    let n: String = crate::norm(root)
        .to_uppercase()
        .chars()
        .filter(|c| *c != ':')
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect();
    d.join(format!("{}.pxt", n.chars().take(120).collect::<String>()))
}
/// Zapisane skany, najnowszy pierwszy.
pub fn snapshots() -> Vec<PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir(crate::data_dir().join("skany"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "pxt"))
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
    /// Usunięte po skanie pliki nie są zapisywane.
    pub fn save(&self, p: &Path) -> io::Result<()> {
        let mut lap = std::time::Instant::now();
        let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
        let mut w = BufWriter::with_capacity(1 << 20, std::fs::File::create(&tmp)?);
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
            let mut b = [0u8; 28];
            b[..2].copy_from_slice(&(name.len() as u16).to_le_bytes());
            b[2..4].copy_from_slice(&x.flags.to_le_bytes());
            b[4..8].copy_from_slice(&new[x.parent as usize].to_le_bytes());
            b[8..12].copy_from_slice(&x.mtime.to_le_bytes());
            b[12..20].copy_from_slice(&s.to_le_bytes());
            b[20..].copy_from_slice(&a.to_le_bytes());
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
        std::fs::rename(&tmp, p)
    }
    pub fn load(p: &Path) -> io::Result<Tree> {
        let mut lap = std::time::Instant::now();
        let mut r = BufReader::with_capacity(1 << 20, std::fs::File::open(p)?);
        let mut m = [0; 8];
        r.read_exact(&mut m)?;
        if &m != MAGIC {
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
        let (mut h, mut name) = ([0u8; 28], vec![]);
        for _ in 1..n {
            r.read_exact(&mut h)?;
            name.resize(u16::from_le_bytes([h[0], h[1]]) as usize, 0);
            r.read_exact(&mut name)?;
            let s = std::str::from_utf8(&name).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
            let u = |i: usize| u32::from_le_bytes(h[i..i + 4].try_into().unwrap());
            let q = |i: usize| u64::from_le_bytes(h[i..i + 8].try_into().unwrap());
            b.push(u(4), s, q(12), q(20), u(8), u16::from_le_bytes([h[2], h[3]]));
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
        (t.serial, t.journal, t.dirs) = (serial, journal, dirs);
        (t.scanned_at, t.secs, t.fast, t.denied) = (at, secs, fast[0] != 0, denied);
        Ok(t)
    }
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn round_trip() {
        let mut b = Builder::new(4);
        let a = b.push(ROOT, "Ąę", 0, 0, 5, DIR);
        b.push(a, "x", 7, 8, 9, 0);
        let g = b.push(a, "gone", 70, 80, 9, 0);
        let mut t = b.finish("C:\\");
        t.remove(g);
        (t.journal, t.dirs) = ((9, -5), vec![(5, ROOT), (7, a), (8, g)]);
        t.denied.push("C:\\z".into());
        (t.scanned_at, t.serial) = (77, 0xAB);
        let p = std::env::temp_dir().join(format!("pxt-{}.pxt", std::process::id()));
        t.save(&p).unwrap();
        let u = Tree::load(&p).unwrap();
        assert_eq!(
            (u.get(ROOT).size, u.get(ROOT).files, u.nodes.len(), u.scanned_at, &u.denied),
            (7, 1, 3, 77, &t.denied)
        );
        assert_eq!(
            (u.serial, u.journal, u.dirs.len(), u.dirs[1].0, u.path(u.dirs[1].1)),
            (0xAB, (9, -5), 2, 7, "C:\\Ąę".into())
        );
        assert!(u.find("C:\\ąę\\x").is_some());
        std::fs::write(&p, b"PXTREE04zepsute").unwrap();
        assert!(Tree::load(&p).is_err());
        std::fs::remove_file(p).unwrap();
    }
}
