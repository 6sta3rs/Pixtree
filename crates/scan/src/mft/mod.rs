//! Szybki skan NTFS: cała tabela MFT czytana wprost z woluminu (tylko odczyt, wymaga administratora).
//! Parsowanie to czyste funkcje na bajtach: uszkodzone dane dają None, nigdy panikę.
mod assemble;
mod extents;
mod record;
#[cfg(test)]
mod tests;

pub use extents::Geometry;

use crate::{stopped, sys, Progress};
use assemble::Acc;
use extents::{bad_table, jobs, mft_extents, Buf, Pread};
use px_core::{tr, trf, Tree};
use record::{attrs, fixup, merge, parse, resident, runs, Rec};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    Mutex,
};

const NONE: u32 = u32::MAX;
/// rodzic plików systemowych NTFS (rekordy 0-15)
const META: u32 = u32::MAX - 1;
const ROOT_REC: usize = 5;
const CHUNK: usize = 4 << 20;
const REF: u64 = 0xFFFF_FFFF_FFFF;

/// Całość na dowolnym źródle bajtów (wolumin albo obraz w testach).
fn build(root: &str, g: &Geometry, pread: &Pread, p: &Progress) -> Result<Tree, String> {
    if !matches!(g.record, 512..=65536)
        || !g.record.is_power_of_two()
        || !g.cluster.is_power_of_two()
        || g.cluster < 512
    {
        return Err(bad_table().into());
    }
    let (ext, bits) = mft_extents(g, pread).ok_or_else(bad_table)?;
    let len = g.mft_len.min(ext.len());
    let records = (len / g.record as u64).min(META as u64) as usize;
    let jobs = jobs(&bits, g.record, g.cluster.max(4096), len);
    drop(bits);
    let acc = Mutex::new(Acc::new(records));
    let (next, stop, err) = (AtomicU64::new(0), AtomicBool::new(false), Mutex::new(None));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8) {
            s.spawn(|| {
                let mut buf = Buf::new(CHUNK);
                let mut list = Vec::with_capacity(CHUNK / g.record);
                while !stop.load(Relaxed) && !p.cancel.load(Relaxed) {
                    let j = next.fetch_add(1, Relaxed) as usize;
                    let Some(&(at, n)) = jobs.get(j) else { return };
                    let n = n as usize;
                    let b = &mut buf.bytes()[..n.next_multiple_of(g.cluster.max(4096) as usize)];
                    if let Err(e) = ext.read(at, b, pread) {
                        *err.lock().unwrap() = Some(e);
                        stop.store(true, Relaxed);
                        return;
                    }
                    let first = (at / g.record as u64) as usize;
                    list.extend(
                        b[..n].chunks_exact_mut(g.record).enumerate().filter_map(|(i, r)| Some((first + i, parse(r)?))),
                    );
                    let mut a = acc.lock().unwrap();
                    let (f, by) = list.drain(..).fold((0, 0), |s, (no, r)| {
                        let x = a.add(no, r);
                        (s.0 + x.0, s.1 + x.1)
                    });
                    drop(a);
                    p.files.fetch_add(f, Relaxed);
                    p.bytes.fetch_add(by, Relaxed);
                    *p.current.lock().unwrap() =
                        trf!("Czytam spis plików: {}%", "Reading the file table: {}%", (j + 1) * 100 / jobs.len());
                }
            });
        }
    });
    if p.cancel.load(Relaxed) {
        return Err(stopped());
    }
    if let Some(e) = err.into_inner().unwrap() {
        return Err(e);
    }
    *p.current.lock().unwrap() = tr!("Układam pliki w foldery", "Sorting files into folders").into();
    Ok(acc.into_inner().unwrap().finish(root, p))
}

pub fn scan(root: &str, p: &Progress) -> Result<Tree, String> {
    if root.len() != 3 || !root.ends_with(":\\") {
        return Err(tr!("Szybki skan działa tylko dla całego dysku", "Fast scan works only on a whole drive").into());
    }
    let d = sys::probe(root).ok_or(tr!("Nie ma takiego dysku", "No such drive"))?;
    if d.fs != "NTFS" || d.network {
        return Err(tr!("Szybki skan działa tylko na dyskach NTFS", "Fast scan works only on NTFS drives").into());
    }
    if !sys::is_admin() {
        return Err(tr!("Szybki skan wymaga uprawnień administratora", "Fast scan needs administrator rights").into());
    }
    let v = sys::Volume::open(&root[..2])
        .ok_or(tr!("Nie udało się otworzyć dysku do szybkiego skanu", "Could not open the drive for a fast scan"))?;
    build(root, &v.geometry(), &|at, b| v.read(at, b), p)
}
