use crate::{scan, stopped, sys, Mode, Progress};
use px_core::{tr, DIR, LINK, ROOT};
use std::sync::atomic::Ordering::Relaxed;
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
    let long = format!("\\\\?\\{}\\{}", dir.display(), ["d".repeat(120), "e".repeat(120), "f".repeat(120)].join("\\"));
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
    let _lock =
        fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(0).open(dir.join("zajęty")).unwrap();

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

    assert!(scan(&format!("{root}\\nie ma"), Mode::Normal, &p).is_err_and(|e| e.starts_with(tr!("Nie ma", "No such"))));
    assert!(scan(root, Mode::Fast, &p).is_err());
    p.cancel.store(true, Relaxed);
    assert_eq!(scan(root, Mode::Normal, &p).err().unwrap(), stopped());
}

#[test]
fn folder_gone_during_scan_is_an_error() {
    let dir = std::env::temp_dir().join(format!("pixtree-znika-{}", std::process::id()));
    let root = dir.join("root");
    // skan stoi na zajętym `current` już po przeczytaniu plików, a przed złożeniem drzewa
    let scan_while = |change: &dyn Fn() -> std::io::Result<()>| {
        fs::create_dir_all(root.join("a")).unwrap();
        fs::write(root.join("a/f"), "x").unwrap();
        let p = Progress::default();
        std::thread::scope(|s| {
            let hold = p.current.lock().unwrap();
            let h = s.spawn(|| scan(root.to_str().unwrap(), Mode::Normal, &p));
            // wątek skanu zamyka folder chwilę po policzeniu plików, do tego czasu Windows odmawia zmiany
            let ok = (0..400).any(|_| {
                std::thread::sleep(std::time::Duration::from_millis(5));
                p.files.load(Relaxed) > 0 && change().is_ok()
            });
            drop(hold);
            assert!(ok);
            h.join().unwrap()
        })
    };
    // zwykłe usunięcie w środku nie jest błędem
    assert!(scan_while(&|| fs::remove_dir_all(root.join("a"))).is_ok());
    assert!(scan_while(&|| fs::rename(&root, dir.join("przeniesiony"))).is_err());
    let ntfs = sys::probe(&sys::volume_of(dir.to_str().unwrap())).unwrap().fs == "NTFS";
    let swapped = scan_while(&|| fs::rename(&root, dir.join("drugi")).and_then(|_| fs::create_dir(&root)));
    assert!(swapped.is_err() || !ntfs);
    assert!(sys::open_dir(root.to_str().unwrap()).is_some_and(|h| sys::mounted(&h)) || !ntfs);
    fs::remove_dir_all(&dir).unwrap();
}
