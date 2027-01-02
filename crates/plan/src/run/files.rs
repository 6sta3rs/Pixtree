//! Zmiany nazw, usuwanie i sprzątanie po nieudanej kopii.
use super::{
    bad,
    list::{each, list, Ent, K},
    why, Fail, FILES,
};
use crate::{path::*, plan::exists, sys, Exec, Why};
use px_core::trf;
use std::fs;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    Mutex,
};
use std::time::Duration;

/// Krótkie ponawianie (antywirus i indeksowanie chwilowo trzymają świeże pliki).
pub(super) fn mv(a: &Path, b: &Path, tries: u32) -> io::Result<()> {
    again(tries, || sys::rename(a, b))
}
pub(super) fn again(tries: u32, f: impl Fn() -> io::Result<()>) -> io::Result<()> {
    let mut n = 0;
    loop {
        let r = f();
        n += 1;
        match &r {
            Err(e) if n < tries && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                std::thread::sleep(Duration::from_millis(150))
            }
            _ => return r,
        }
    }
}
/// Powód nieudanej zmiany nazwy; dla folderu szuka programu, który trzyma coś w środku.
pub(super) fn held(e: io::Error, src: &Path) -> Fail {
    if !matches!(e.raw_os_error(), Some(5 | 32 | 33)) {
        return bad(e, src);
    }
    let l = list(src, &Exec::default()).unwrap_or_default();
    let files: Vec<PathBuf> = l.iter().filter(|x| x.kind == K::File).map(|x| x.at(src)).collect();
    let w = files.chunks(500).take(40).map(sys::who_locks).find(|w| !w.is_empty()).unwrap_or_default();
    let p = show(src);
    let text = if w.is_empty() {
        trf!(
            "{p} jest używany przez jakiś program (np. terminal lub edytor) albo brakuje uprawnień",
            "{p} is in use by a program (such as a terminal or editor), or access is denied"
        )
    } else {
        trf!("{p} jest używany przez: {}", "{p} is in use by: {}", w.join(", "))
    };
    Fail::Msg(Why::Locked, text)
}
/// Początek nazwy, który ma najwyżej `room` znaków Windows.
pub(super) fn fit(n: &str, room: usize) -> &str {
    let mut len = 0;
    let fit = n.chars().take_while(|c| {
        len += c.len_utf16();
        len <= room
    });
    &n[..fit.map(char::len_utf8).sum()]
}
/// Wolna nazwa tymczasowa obok `base`; długa nazwa jest skracana, bo Windows przyjmuje najwyżej 255 znaków.
pub(super) fn free_name(base: &str, ext: &str) -> PathBuf {
    let n = name(base);
    let fit = fit(n, 230).len(); // po nim zostaje miejsce na dopisek
                                 // skrócone nazwy dwóch operacji bywają takie same, więc każda dostaje własny numer
    static CUT: AtomicU32 = AtomicU32::new(2);
    let from = if fit < n.len() { CUT.fetch_add(1, Relaxed) } else { 1 };
    let base = &base[..base.len() - n.len() + fit];
    (from..)
        .map(|i| format!("{base}.{ext}{}", if i == 1 { String::new() } else { i.to_string() }))
        .find(|p| !exists(p))
        .map(|p| vp(&p))
        .unwrap()
}
pub(super) fn del_one(p: &Path, k: K) -> io::Result<()> {
    let go = || if matches!(k, K::Dir | K::Link(true)) { fs::remove_dir(p) } else { fs::remove_file(p) };
    go().or_else(|e| match e.raw_os_error() {
        Some(5) => {
            if let Ok(m) = fs::symlink_metadata(p) {
                if m.file_attributes() & 1 != 0 {
                    let _ = sys::set_attrs(p, m.file_attributes() & 0x26);
                }
            }
            go()
        }
        Some(32 | 145) => {
            std::thread::sleep(Duration::from_millis(50));
            go()
        }
        _ => Err(e),
    })
}
/// Usuwa dokładnie to, co jest w spisie (nic, co pojawiło się później). Zwraca pierwszy błąd.
/// Pliki i dowiązania na kilku wątkach, foldery po nich i po kolei, od najgłębszych.
pub(super) fn del_listed(root: &Path, l: &[Ent]) -> Option<String> {
    let first = Mutex::new(None);
    let one = |e: &&Ent| {
        let p = e.at(root);
        let ok = match fs::symlink_metadata(&p) {
            Ok(m) if e.kind == K::File && (m.len(), m.last_write_time()) != (e.size, e.mtime) => Err(trf!(
                "plik zmienił się w ostatniej chwili: {}",
                "the file changed at the last moment: {}",
                show(&p)
            )),
            Ok(_) => del_one(&p, e.kind).map_err(|x| why(&x, &p.to_string_lossy())),
            Err(x) => Err(why(&x, &p.to_string_lossy())),
        };
        if let Err(x) = ok {
            first.lock().unwrap().get_or_insert(x);
        }
        Ok(())
    };
    let (dirs, rest): (Vec<&Ent>, Vec<&Ent>) = l.iter().rev().partition(|e| e.kind == K::Dir);
    let r = each(FILES, &rest, one).and_then(|_| each(1, &dirs, one));
    first.into_inner().unwrap().or_else(|| r.err().and_then(Fail::text))
}
/// Usuwa wycofaną kopię według jej spisu; tekst, gdy zostało w niej coś, czego nie skopiowaliśmy.
pub(super) fn unmade(part: &Path, copy: &[Ent]) -> Option<String> {
    for _ in 0..5 {
        del_listed(part, copy);
        if fs::symlink_metadata(part).is_err() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Some(trf!(
        "W wycofanej kopii zostały nowe albo zmienione pliki, sprawdź je: {}",
        "The withdrawn copy still has new or changed files, check them: {}",
        show(part)
    ))
}
/// Sprząta naszą własną kopię; tekst, gdy coś zostało.
fn scrap(part: &Path) -> Option<String> {
    for _ in 0..5 {
        if fs::symlink_metadata(part).is_err() {
            return None;
        }
        del_listed(part, &list(part, &Exec::default()).unwrap_or_default());
        if fs::symlink_metadata(part).is_err() {
            return None;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Some(trf!(
        "Niepełna kopia została w {}, można ją usunąć",
        "An incomplete copy is left in {}, you can delete it",
        show(part)
    ))
}
pub(super) fn scrapped(f: Fail, part: &Path) -> Fail {
    match (scrap(part), f) {
        (Some(n), Fail::Stopped) => trf!("Zatrzymano. {n}", "Stopped. {n}").into(),
        (Some(n), f) => f.map(|m| format!("{m}. {n}")),
        (_, f) => f,
    }
}
