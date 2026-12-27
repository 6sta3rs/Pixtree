use super::*;

#[test]
fn failed_inner_delete_does_not_break_move() {
    let t = tmp();
    for f in ["p\\a", "p\\nm\\1"] {
        put(&t.c(f), "x")
    }
    let h = Arc::new(std::sync::Mutex::new(Some(
        fs::OpenOptions::new().read(true).share_mode(1).open(t.c("p\\nm\\1")).unwrap(),
    )));
    let (h2, mut n) = (h.clone(), 0);
    HOOK.with(|k| {
        *k.borrow_mut() = Some(Box::new(move |s| {
            if s == "operacja" {
                n += 1;
                if n == 2 {
                    h2.lock().unwrap().take();
                }
            }
        }))
    });
    let (r, e) = go(vec![op(Move, &t.c("p"), &t.d("p")), op(Delete, &t.c("p\\nm"), "")]);
    assert_eq!((r.done, r.failed.len()), (1, 1), "{:?}", r.failed);
    assert!(there(&t.d("p\\nm\\1")) && there(&t.d("p\\a")) && !there(&t.c("p")));
    let s = e.status.lock().unwrap();
    assert!(
        s[0] == Status::Done
            && matches!(&s[1], Status::Failed(m) if m.contains("jest używany przez") && m.contains("p\\nm\\1")),
        "{s:?}"
    );
}
#[test]
fn injected_failures_leave_original() {
    let t = tmp();
    let mk = || {
        let _ = fs::remove_dir_all(t.c("s"));
        put(&t.c("s\\a"), "aaaa");
        put(&t.c("s\\p\\b"), vec![7u8; 3 << 20]);
        put(&t.c("s\\z"), "z")
    };
    let check = |r: &Report, msg: &str| {
        HOOK.with(|h| *h.borrow_mut() = None);
        assert!(r.done == 0 && fails(r).contains(msg), "{msg}: {:?}", r.failed);
        assert_eq!((get(&t.c("s\\a")).len(), fs::metadata(t.c("s\\p\\b")).unwrap().len()), (4, 3 << 20));
        no_junk(&t.0);
        no_junk(&t.1);
    };
    let one = || go(vec![op(Move, &t.c("s"), &t.d("nad\\s"))]).0;
    // cel pojawia się w trakcie
    for at in ["plik", "przed zmianą nazwy"] {
        mk();
        let d = t.d("nad\\s");
        when(at, move || put(&format!("{d}\\obce"), "obce"));
        check(&one(), "już istnieje");
        assert_eq!(get(&t.d("nad\\s\\obce")), "obce");
        fs::remove_dir_all(t.d("nad")).unwrap();
    }
    // oryginał zmienia się w trakcie: ten sam rozmiar, nowy plik, usunięty plik, także już po podmianie
    for at in ["skopiowane", "kopia na miejscu"] {
        mk();
        let f = t.c("s\\a");
        when(at, move || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            fs::write(f, "bbbb").unwrap()
        });
        check(&one(), "zmienił się");
        assert_eq!(get(&t.c("s\\a")), "bbbb");
        mk();
        let f = t.c("s\\nowy");
        when(at, move || put(&f, "n"));
        check(&one(), "zmienił się");
        assert!(there(&t.c("s\\nowy")) && !there(&t.d("nad")));
    }
    // uszkodzona kopia o tym samym rozmiarze i dacie
    mk();
    let f = t.d("nad\\s.pixtree-part\\p\\b");
    when("skopiowane", move || {
        use std::io::{Seek, SeekFrom, Write};
        let mut h = fs::File::options().write(true).open(f).unwrap();
        h.seek(SeekFrom::Start(2 << 20)).unwrap();
        h.write_all(b"!").unwrap()
    });
    check(&one(), "zawartość kopii różni się");
    // brakujący plik w kopii
    mk();
    let f = t.d("nad\\s.pixtree-part\\z");
    when("skopiowane", move || fs::remove_file(f).unwrap());
    check(&one(), "kopia różni się");
    // plik zablokowany przed startem i tuż przed usunięciem oryginału
    mk();
    let l = fs::OpenOptions::new().read(true).share_mode(1).open(t.c("s\\p\\b")).unwrap();
    check(&one(), "jest używany przez");
    drop(l);
    let held = Arc::new(std::sync::Mutex::new(None));
    let (h, f) = (held.clone(), t.c("s\\p\\b"));
    when("kopia na miejscu", move || *h.lock().unwrap() = Some(fs::File::open(f).unwrap()));
    check(&one(), "jest używany przez");
    held.lock().unwrap().take();
    assert!(!there(&t.d("nad")));
    // stary śmieć po awarii nie jest ruszany ani nie przeszkadza
    put(&t.d("nad\\s.pixtree-part\\stare"), "stare");
    assert_eq!(one().done, 1);
    assert_eq!(get(&t.d("nad\\s.pixtree-part\\stare")), "stare");
}
#[test]
fn stop_and_pause() {
    let t = tmp();
    put(&t.c("s\\duży"), vec![1u8; 40 << 20]);
    put(&t.c("x"), "x");
    let e = Arc::new(Exec::default());
    let e2 = e.clone();
    when("bajty", move || e2.stop.store(true, Relaxed));
    let r = execute(&plan(vec![op(Move, &t.c("s"), &t.d("nad\\s")), op(Delete, &t.c("x"), "")]), H, &e);
    HOOK.with(|h| *h.borrow_mut() = None);
    // usuwanie idzie pierwsze, więc zatrzymanie kopiowania już go nie cofa
    assert_eq!((r.done, r.failed.len()), (1, 0));
    assert_eq!(*e.status.lock().unwrap(), [Status::Skipped, Status::Done]);
    assert!(there(&t.c("s\\duży")) && !there(&t.c("x")) && !there(&t.d("nad")));
    put(&t.c("x"), "x");
    let e = Exec::default();
    e.pause.store(true, Relaxed);
    std::thread::scope(|s| {
        let h = s.spawn(|| execute(&plan(vec![op(Move, &t.c("x"), &t.c("y"))]), H, &e));
        std::thread::sleep(std::time::Duration::from_millis(400));
        assert!(there(&t.c("x")) && *e.status.lock().unwrap() == [Status::Waiting]);
        e.pause.store(false, Relaxed);
        assert_eq!(h.join().unwrap().done, 1);
    });
    // pauza w trakcie kopiowania i w trakcie porównywania; z pauzy można też zatrzymać
    for (at, stop) in [("bajty", false), ("skopiowane", false), ("bajty", true)] {
        let e = Arc::new(Exec::default());
        let (e2, e3, src, dst) = (e.clone(), e.clone(), t.c("s"), t.c("kopia"));
        let h = std::thread::spawn(move || {
            when(at, move || e2.pause.store(true, Relaxed));
            execute(&plan(vec![op(Copy, &src, &dst)]), H, &e3)
        });
        while !e.pause.load(Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(5))
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        let n = e.done.load(Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!h.is_finished() && e.done.load(Relaxed) == n && !there(&t.c("kopia")));
        if stop {
            e.stop.store(true, Relaxed)
        } else {
            e.pause.store(false, Relaxed)
        }
        assert_eq!(h.join().unwrap().done, !stop as usize);
        assert_eq!(there(&t.c("kopia")), !stop);
        if !stop {
            fs::remove_dir_all(t.c("kopia")).unwrap()
        }
    }
}
/// Wycofana kopia: znika to, co skopiowaliśmy, a zostaje to, co ktoś w niej zapisał.
#[test]
fn withdrawn_copy_keeps_foreign_files() {
    if !sys::drive_exists('D') {
        return;
    }
    let t = tmp();
    put(&t.c("s\\a"), "a");
    let (d, f) = (t.d("s"), t.c("s\\a"));
    let held = Arc::new(Mutex::new(None));
    let h = held.clone();
    when("kopia na miejscu", move || {
        put(&format!("{d}\\obce"), "obce");
        *h.lock().unwrap() = Some(fs::File::open(f).unwrap())
    });
    let (r, _) = go(vec![op(Move, &t.c("s"), &t.d("s"))]);
    HOOK.with(|h| *h.borrow_mut() = None);
    held.lock().unwrap().take();
    assert!(fails(&r).contains("nowe albo zmienione pliki"), "{r:?}");
    assert_eq!(get(&t.d("s.pixtree-part\\obce")), "obce");
    assert!(there(&t.c("s\\a")) && !there(&t.d("s.pixtree-part\\a")) && !there(&t.d("s")));
}
#[test]
fn long_names() {
    let t = tmp();
    let n = format!("{}ż", "ą".repeat(249));
    for x in ["del", "mv"] {
        put(&t.c(&format!("{x}\\{n}")), x)
    }
    delete_forever(&[t.c(&format!("del\\{n}"))], "Ty").ok();
    let (r, _) = go(vec![op(Move, &t.c(&format!("mv\\{n}")), &t.d(&n))]);
    assert!(r.done == 1 && get(&t.d(&n)) == "mv" && !there(&t.c(&format!("mv\\{n}"))), "{r:?}");
}
/// Reszta planu idzie za przeniesionym folderem, a nowy folder powstaje dokładnie tam, gdzie zapisano.
#[test]
fn rest_follows_moved_folder() {
    let t = tmp();
    for f in ["app\\cfg\\1", "nowa\\cfg\\1"] {
        put(&t.c(f), f)
    }
    let p = plan(vec![
        op(Rename, &t.c("app"), &t.c("app_old")),
        op(Rename, &t.c("nowa"), &t.c("app")),
        op(Move, &t.c("app\\cfg"), &t.d("cfg")),
        op(NewDir, &t.c("nowa"), ""),
    ]);
    put(&t.d("cfg"), "zajęte");
    let e = Exec::default();
    let r = execute(&p, H, &e);
    assert_eq!((r.done, r.failed.len()), (3, 1), "{:?}", r.failed);
    assert!(there(&t.c("nowa")) && get(&t.c("app\\cfg\\1")) == "nowa\\cfg\\1");
    let left = p.left(&e.status.lock().unwrap(), &e.went.lock().unwrap());
    assert_eq!(left.ops, [op(Move, &t.c("app_old\\cfg"), &t.d("cfg"))]);
}
