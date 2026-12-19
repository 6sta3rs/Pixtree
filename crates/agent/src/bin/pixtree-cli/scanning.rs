//! Skan z postępem na stderr i otwieranie zapisanego skanu.
use crate::{
    args::{full, Fail},
    query,
};
use px_core::{fmt_num, fmt_size, tr, trf, Id, Tree, ROOT};
use std::io::IsTerminal;
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;

pub(crate) static STOP: AtomicBool = AtomicBool::new(false);
/// Ctrl+C prosi o przerwanie, żeby test dysku zdążył usunąć plik próbny; drugie kończy od razu.
fn catch_ctrl_c() {
    extern "system" fn h(_: u32) -> i32 {
        !STOP.swap(true, Ordering::Relaxed) as i32
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleCtrlHandler(h: extern "system" fn(u32) -> i32, add: i32) -> i32;
    }
    unsafe { SetConsoleCtrlHandler(h, 1) };
}
/// Uruchamia `work` w tle i co chwilę pokazuje postęp na stderr. `cancel` dostaje Ctrl+C.
pub(crate) fn with_progress<T: Send>(
    cancel: &AtomicBool,
    line: impl Fn() -> String,
    work: impl FnOnce() -> T + Send,
) -> T {
    catch_ctrl_c();
    let tty = std::io::stderr().is_terminal();
    std::thread::scope(|s| {
        let h = s.spawn(work);
        let mut i = 0u32;
        while !h.is_finished() {
            std::thread::sleep(Duration::from_millis(20));
            if STOP.load(Ordering::Relaxed) {
                cancel.store(true, Ordering::Relaxed)
            }
            i += 1;
            if i % if tty { 10 } else { 250 } == 0 {
                if tty {
                    eprint!("\r\x1b[K{}", line())
                } else {
                    eprintln!("{}", line())
                }
            }
        }
        if tty {
            eprint!("\r\x1b[K")
        }
        h.join().unwrap_or_else(|_| {
            eprintln!("{}", tr!("Błąd programu", "Program error"));
            std::process::exit(1)
        })
    })
}

pub(crate) fn scan(root: &str, fast: bool) -> Result<Tree, Fail> {
    if !Path::new(root).is_dir() {
        return Err(trf!("Nie ma takiego folderu: {root}", "No such folder: {root}").into());
    }
    let p = px_scan::Progress::default();
    let line = || {
        trf!(
            "Skanuję {root}: {} plików, {}",
            "Scanning {root}: {} files, {}",
            fmt_num(p.files.load(Ordering::Relaxed)),
            fmt_size(p.bytes.load(Ordering::Relaxed))
        )
    };
    let r = with_progress(&p.cancel, line, || {
        if fast {
            px_scan::scan(root, px_scan::Mode::Fast, &p)
        } else {
            query::scan(root, &p)
        }
    });
    Ok(r?)
}
/// Zapisany skan obejmujący `path` albo nowy. Wiek zapisu idzie na stderr, żeby nie mieszać się z wynikiem.
pub(crate) fn open(path: Option<&str>) -> Result<(Arc<Tree>, Id), Fail> {
    let mut st = query::Store::default();
    let path = path.map(full).transpose()?;
    let saved = match &path {
        Some(p) => st.covering(p),
        None => st.newest(),
    };
    if let Some(t) = saved {
        let id = match &path {
            Some(p) => t.find(p),
            None => Some(ROOT),
        };
        match id {
            Some(id) => {
                eprintln!(
                    "{}",
                    trf!("Zapisany skan {} sprzed {}", "Saved scan of {} from {} ago", t.root, query::age(&t))
                );
                return Ok((t, id));
            }
            None => eprintln!(
                "{}",
                tr!(
                    "Tego folderu nie ma w zapisanym skanie, skanuję go teraz",
                    "The saved scan does not have this folder, scanning it now"
                )
            ),
        }
    }
    let root = path.unwrap_or_else(|| std::env::var("SystemDrive").unwrap_or("C:".into()) + "\\");
    Ok((Arc::new(scan(&root, false)?), ROOT))
}
