//! Archiwum z dysku jako strumień tar.
use super::{belt::belt, BLOCK};
use crate::{
    run::{bad, copy::from_disk, Fail, Res, FILES},
    Exec,
};
use px_core::tr;
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;

pub(super) fn damaged() -> Fail {
    tr!("archiwum jest uszkodzone albo niepełne", "the archive is damaged or incomplete").to_string().into()
}
/// Rozpakowany strumień tar.
pub(super) struct Flow<'a> {
    next: &'a mut dyn FnMut() -> Option<Res<Vec<u8>>>,
    buf: Vec<u8>,
    at: usize,
    /// ile bajtów już wyszło
    pub seen: u64,
    pub fail: Option<Fail>,
}
impl Read for Flow<'_> {
    fn read(&mut self, d: &mut [u8]) -> io::Result<usize> {
        while self.at == self.buf.len() {
            match (self.next)() {
                None => return Ok(0),
                Some(Ok(b)) => (self.buf, self.at) = (b, 0),
                Some(Err(f)) => {
                    self.fail = Some(f);
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
            }
        }
        let n = d.len().min(self.buf.len() - self.at);
        d[..n].copy_from_slice(&self.buf[self.at..self.at + n]);
        self.at += n;
        self.seen += n as u64;
        Ok(n)
    }
}
impl Flow<'_> {
    /// Powód błędu odczytu: zapamiętany z taśmy, a bez niego zepsuty tar.
    pub fn why(&mut self, _: io::Error) -> Fail {
        self.fail.take().unwrap_or_else(damaged)
    }
}
/// Czyta archiwum prosto z dysku, ramki rozpakowuje na wielu wątkach i podaje tar po kolei.
/// Całe archiwum jest warte `worth` postępu.
pub(super) fn frames<R>(a: &Path, worth: u64, p: &Exec, take: impl FnOnce(&mut Flow) -> Res<R>) -> Res<R> {
    let size = fs::metadata(a).map_err(|e| bad(e, a))?.len();
    let feed = |put: &mut dyn FnMut((Vec<u8>, usize)) -> Res<()>| {
        let (mut buf, mut read, mut told) = (Vec::<u8>::new(), 0, 0);
        let whole = from_disk(a, size, &Default::default(), p, &mut |b| {
            buf.extend_from_slice(b);
            read += b.len() as u64;
            let now = (worth as u128 * read as u128 / size as u128) as u64;
            p.done.fetch_add(now - told, Relaxed);
            told = now;
            let mut at = 0;
            while let Ok(n) = zstd::zstd_safe::find_frame_compressed_size(&buf[at..]) {
                let frame = &buf[at..at + n];
                // pustych ramek pixtree nie pisze
                match zstd::zstd_safe::get_frame_content_size(frame) {
                    Ok(Some(n)) if (1..=BLOCK as u64).contains(&n) => put((frame.to_vec(), n as usize))?,
                    _ => return Err(damaged()),
                }
                at += n
            }
            buf.drain(..at);
            // ramka spakowana przez pixtree nigdy nie jest większa: to nie jest nasze archiwum
            if buf.len() > BLOCK + (1 << 20) {
                return Err(damaged());
            }
            Ok(true)
        })?;
        if whole && buf.is_empty() && size > 0 {
            Ok(())
        } else {
            Err(damaged())
        }
    };
    let open = |(b, n): (Vec<u8>, usize)| {
        let v = zstd::bulk::decompress(&b, n).map_err(|_| damaged())?;
        if v.len() == n {
            Ok(v)
        } else {
            Err(damaged())
        }
    };
    belt(FILES, p, feed, open, |next| take(&mut Flow { next, buf: vec![], at: 0, seen: 0, fail: None })).map(|x| x.1)
}
