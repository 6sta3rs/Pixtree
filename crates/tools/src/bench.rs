use crate::{BenchProgress, BenchResult, Test, TESTS};
use px_core::{tr, trf};
use std::{
    fs::{File, OpenOptions},
    io::{Error, ErrorKind},
    os::windows::fs::{FileExt, OpenOptionsExt},
    sync::atomic::Ordering::Relaxed,
    time::{Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::{GENERIC_READ, GENERIC_WRITE},
    Storage::FileSystem::*,
};

const MB: u64 = 1 << 20;
const BIG: u64 = 4 * MB;
const SECTOR: usize = 4096;

/// Jeden plik tymczasowy `<root>pixtree-test.tmp`, zawsze usuwany (także po przerwaniu i błędzie). Bez pamięci podręcznej Windows.
/// `quick`: ok. 30 s, inaczej ok. 3 min. Przerwanie = Err("Przerwano"), gotowe wyniki zostają w `p.result`.
pub fn bench(root: &str, quick: bool, p: &BenchProgress) -> Result<BenchResult, String> {
    // 4095 MB, bo FAT32 nie przyjmie większego pliku
    if quick {
        run(root, 2048 * MB, 5.0, p)
    } else {
        run(root, 4095 * MB, 30.0, p)
    }
}

/// Ile można zapisać, zostawiając wolne 10% dysku albo 5 GB (co mniejsze).
fn room(free: u64, total: u64) -> u64 {
    free.saturating_sub((total / 10).min(5 << 30))
}
/// Rozmiar pliku próbnego albo None, gdy na dysku jest za mało wolnego miejsca.
fn size_for(want: u64, free: u64, total: u64) -> Option<u64> {
    let size = want.min(room(free, total)) / MB * MB;
    (size >= want.min(256 * MB)).then_some(size)
}
fn space(dir: &str) -> Result<(u64, u64), Error> {
    let w: Vec<u16> = dir.encode_utf16().chain([0]).collect();
    let (mut free, mut total) = (0, 0);
    // SAFETY: tekst zakończony zerem, wskaźniki na zmienne lokalne
    if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, std::ptr::null_mut()) } == 0 {
        return Err(Error::last_os_error());
    }
    Ok((free, total))
}
/// System kasuje plik przy zamknięciu uchwytu, także gdy program zginie. Istniejącego nie ruszamy.
fn create(path: &str) -> Result<File, String> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(0)
        .access_mode(GENERIC_READ | GENERIC_WRITE | DELETE)
        .custom_flags(FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH | FILE_FLAG_DELETE_ON_CLOSE)
        .open(path)
        .map_err(|e| match e.kind() {
            ErrorKind::AlreadyExists => trf!(
                "Plik {path} już istnieje. Usuń go i spróbuj ponownie",
                "{path} already exists. Delete it and try again"
            ),
            ErrorKind::PermissionDenied => trf!(
                "Brak prawa zapisu: {path}. Uruchom jako administrator",
                "No write access: {path}. Run as administrator"
            ),
            _ => fail(e),
        })
}
fn fail(e: Error) -> String {
    trf!("Test dysku przerwany: {e}", "Drive test aborted: {e}")
}
fn rnd(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}
fn index(t: Test) -> usize {
    TESTS.iter().position(|&x| x == t).unwrap_or(0)
}

struct Run<'a> {
    f: File,
    buf: &'a mut [u8],
    seed: u64,
    len: u64,
    secs: f64,
    t0: Instant,
    p: &'a BenchProgress,
}
impl Run<'_> {
    /// Zwraca (bajty, operacje, sekundy).
    fn test(&mut self, test: Test) -> Result<(u64, u64, f64), String> {
        let p = self.p;
        p.step.store(index(test) as u64, Relaxed);
        let write = matches!(test, Test::SeqWrite | Test::RandWrite4K);
        let rand = match test {
            Test::Rand1M => MB,
            Test::Rand64K => 64 << 10,
            Test::Rand4K | Test::RandWrite4K => 4 << 10,
            _ => 0,
        };
        // zapis ciągły tworzy plik dla reszty testów, więc wolny dysk dostaje więcej czasu
        let secs = if test == Test::SeqWrite { self.secs * 2.0 } else { self.secs };
        let s = Instant::now();
        let (mut at, mut sum, mut ops, mut last, mut last_sum, mut seq) = (0, 0, 0, 0.0, 0, MB);
        loop {
            let el = s.elapsed().as_secs_f64();
            let done = (el >= secs && sum > 0) || (test == Test::SeqWrite && at >= self.len);
            if el - last >= 0.1 || (done && last == 0.0) {
                let v = (sum - last_sum) as f64 / 1e6 / (el - last).max(1e-6);
                p.samples.lock().unwrap_or_else(|e| e.into_inner()).push((
                    index(test) as u8,
                    self.t0.elapsed().as_secs_f32(),
                    v as f32,
                ));
                // 4 MB dają pełną prędkość; przy bardzo wolnym dysku 1 MB, żeby Stop działał od razu
                seq = if v > 40.0 { BIG } else { MB };
                (last, last_sum) = (el, sum);
            }
            if p.cancel.load(Relaxed) {
                return Err(tr!("Przerwano", "Cancelled").into());
            }
            if done {
                if test == Test::SeqWrite {
                    self.len = at
                }
                return Ok((sum, ops, el));
            }
            let n = if rand > 0 {
                at = rnd(&mut self.seed) % (self.len / rand) * rand;
                rand
            } else {
                if at >= self.len {
                    at = 0
                }
                seq.min(self.len - at)
            };
            let b = &mut self.buf[..n as usize];
            let got = if write {
                // każdy sektor inny, żeby dysk nie mógł niczego skleić
                for c in b.chunks_mut(SECTOR) {
                    c[..8].copy_from_slice(&rnd(&mut self.seed).to_le_bytes())
                }
                self.f.seek_write(b, at)
            } else {
                self.f.seek_read(b, at)
            }
            .map_err(fail)?;
            if got as u64 != n {
                return Err(tr!(
                    "Test dysku przerwany: niepełny odczyt albo zapis",
                    "Drive test aborted: incomplete read or write"
                )
                .into());
            }
            if write {
                p.written.fetch_add(n, Relaxed);
            }
            if rand == 0 {
                at += n
            }
            sum += n;
            ops += 1;
        }
    }
}

fn run(root: &str, want: u64, secs: f64, p: &BenchProgress) -> Result<BenchResult, String> {
    let root = format!("{}\\", root.trim_end_matches('\\'));
    let (free, total) =
        space(&root).map_err(|e| trf!("Nie widzę dysku {root}: {e}", "Cannot see drive {root}: {e}"))?;
    let size = size_for(want, free, total).ok_or_else(|| {
        trf!(
            "Za mało wolnego miejsca na test: wolne {}",
            "Not enough free space for the test: {} free",
            px_core::fmt_size(free)
        )
    })?;
    measure(&root, size, secs, p)
}
/// Sam pomiar, bez sprawdzania wolnego miejsca (robi to `run`), więc testy działają też na prawie pełnym dysku.
fn measure(root: &str, size: u64, secs: f64, p: &BenchProgress) -> Result<BenchResult, String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let mut seed = now.as_nanos() as u64 | 1;
    let mut mem = vec![0u8; BIG as usize + SECTOR];
    let o = mem.as_ptr().align_offset(SECTOR);
    let buf = &mut mem[o..][..BIG as usize];
    for c in buf.chunks_exact_mut(8) {
        c.copy_from_slice(&rnd(&mut seed).to_le_bytes())
    }
    let f = create(&format!("{root}pixtree-test.tmp"))?;
    f.set_len(size).map_err(fail)?;
    let mut r = Run { f, buf, seed, len: size, secs, t0: Instant::now(), p };
    let mut res = BenchResult { when: now.as_secs(), ..Default::default() };
    for t in [Test::SeqWrite, Test::SeqRead, Test::Rand1M, Test::Rand64K, Test::Rand4K, Test::RandWrite4K] {
        let (b, ops, s) = r.test(t)?;
        res.mbs[index(t)] = Some((b as f64 / 1e6 / s) as f32);
        if t == Test::Rand64K {
            res.access_ms = Some((s * 1000.0 / ops as f64) as f32)
        }
        *p.result.lock().unwrap_or_else(|e| e.into_inner()) = res.clone();
    }
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dup::tests::Tmp;
    #[test]
    fn small_run_cancel_panic_and_foreign_file() {
        let d = Tmp::new("bench");
        let (root, f) = (&format!("{}\\", d.0.display()), d.0.join("pixtree-test.tmp"));
        let p = BenchProgress::default();
        let r = measure(root, 32 * MB, 0.15, &p).unwrap();
        assert!(
            r.mbs.iter().all(|x| x.is_some_and(|v| v > 0.0 && v.is_finite())) && r.access_ms.unwrap() > 0.0,
            "{r:?}"
        );
        assert!(!f.exists() && *p.result.lock().unwrap() == r && p.written.load(Relaxed) < 200 * MB);
        {
            let s = p.samples.lock().unwrap();
            assert!((0..6).all(|i| s.iter().any(|x| x.0 == i)) && s.windows(2).all(|w| w[0].1 <= w[1].1));
        }

        let p = BenchProgress::default();
        std::thread::scope(|s| {
            let h = s.spawn(|| measure(root, 32 * MB, 2.0, &p));
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert!(std::fs::read_dir(&d.0).unwrap().count() == 1);
            let t = Instant::now();
            p.cancel.store(true, Relaxed);
            assert_eq!(h.join().unwrap(), Err("Przerwano".into()));
            assert!(t.elapsed().as_millis() < 500);
        });
        assert!(!f.exists());

        let _ = std::panic::catch_unwind(|| {
            let _f = create(f.to_str().unwrap()).unwrap();
            panic!("celowo")
        });
        assert!(!f.exists());

        std::fs::write(&f, "cudze").unwrap();
        assert!(measure(root, 32 * MB, 0.1, &p).unwrap_err().contains("już istnieje"));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "cudze");
    }
    #[test]
    fn free_space_rule() {
        assert_eq!(room(63 << 30, 477 << 30), 58 << 30);
        assert_eq!(room(1 << 30, 16 << 30), 0);
        // test zmniejsza plik do 256 MB, a poniżej tego odmawia; rezerwa zostaje zawsze
        let (gb, reserve) = (1 << 30, 5 << 30);
        assert_eq!(size_for(2 * gb, 100 * gb, 477 * gb), Some(2 * gb));
        assert_eq!(size_for(2 * gb, reserve + 300 * MB, 477 * gb), Some(300 * MB));
        assert_eq!(size_for(2 * gb, reserve + 255 * MB, 477 * gb), None);
        assert_eq!(size_for(32 * MB, reserve, 477 * gb), None);
    }
}
