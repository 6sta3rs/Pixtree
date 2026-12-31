use super::*;

#[test]
#[cfg_attr(not(far), ignore = "needs PIXTREE_TEST_FAR")]
fn cross_move_keeps_everything() {
    let t = tmp();
    let (s, d) = (t.c("źródło 日本 🙂"), t.d("nowy\\cel 日本 🙂"));
    let deep = (0..12).fold(s.clone(), |a, i| format!("{a}\\bardzo długa nazwa folderu {i}"));
    put(&format!("{deep}\\głęboko.txt"), "głęboko");
    assert!(deep.len() > 260);
    put(&format!("{s}\\duży.bin"), (0..3_000_001u32).map(|i| (i * 7 >> 3) as u8).collect::<Vec<u8>>());
    put(&format!("{s}\\pusty"), "");
    put(&format!("{s}\\ro.txt"), "tylko odczyt");
    fs::write(format!("{s}\\ro.txt:Zone.Identifier"), "ads").unwrap();
    fs::create_dir(format!("{s}\\pusty folder")).unwrap();
    fs::create_dir(t.c("poza")).unwrap();
    put(&t.c("poza\\straznik"), "żyję");
    junction(&format!("{s}\\link"), &t.c("poza"));
    let sym = std::os::windows::fs::symlink_file("ro.txt", format!("{s}\\sym")).is_ok();
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    use std::os::windows::fs::FileTimesExt;
    fs::File::options()
        .write(true)
        .open(format!("{s}\\ro.txt"))
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(old).set_created(old))
        .unwrap();
    sys::open_raw(&vp(&format!("{s}\\pusty folder")), 0x100)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(old))
        .unwrap();
    sys::set_attrs(&vp(&format!("{s}\\ro.txt")), 1 | 2).unwrap();
    sys::set_attrs(&vp(&format!("{s}\\pusty folder")), 1).unwrap();

    let (r, e) = go(vec![op(Move, &s, &d)]);
    assert_eq!((r.done, r.failed.len()), (1, 0), "{:?}", r.failed);
    assert!(!there(&s) && there(&d));
    assert_eq!(get(&format!("{}\\głęboko.txt", deep.replace(&s, &d))), "głęboko");
    assert_eq!(get(&format!("{d}\\ro.txt:Zone.Identifier")), "ads");
    assert_eq!(get(&format!("{d}\\link\\straznik")), "żyję");
    let m = fs::symlink_metadata(vp(&format!("{d}\\ro.txt"))).unwrap();
    assert_eq!((m.modified().unwrap(), m.created().unwrap(), m.file_attributes() & 3), (old, old, 3));
    let m = fs::metadata(format!("{d}\\pusty folder")).unwrap();
    assert_eq!((m.modified().unwrap(), m.file_attributes() & 1), (old, 1));
    assert!(fs::symlink_metadata(format!("{d}\\link")).unwrap().is_symlink());
    if sym {
        assert_eq!(fs::read_link(format!("{d}\\sym")).unwrap(), Path::new("ro.txt"))
    }
    assert_eq!(e.done.load(Relaxed), e.total.load(Relaxed));
    assert_eq!(e.files.load(Relaxed), 4);
    assert_eq!(r.freed, e.total.load(Relaxed));
    assert!(there(&t.c("poza\\straznik")));
    no_junk(&t.0);
    no_junk(&t.d("nowy"));

    // i z powrotem
    let h = entry("źródło 日本");
    assert!(matches!(h.undo, Undo::Steps(_)));
    undo(h.id).unwrap();
    assert!(there(&format!("{deep}\\głęboko.txt")) && !there(&d));
    assert_eq!(entry("źródło 日本").undo, Undo::Undone);
    assert!(undo(h.id).is_err());
    // tylko-do-odczytu nie przeszkadza w usuwaniu na stałe, dowiązanie nie prowadzi na zewnątrz
    delete_forever(&[s.clone()], "Ty").ok();
    assert!(!there(&s));
    assert_eq!(get(&t.c("poza\\straznik")), "żyję");
    no_junk(&t.0);
}
#[test]
fn single_file_link_and_copy_across_disks() {
    let t = tmp();
    put(&t.c("plik"), "p");
    put(&t.c("k\\1"), "k");
    put(&t.c("poza\\straznik"), "s");
    junction(&t.c("l"), &t.c("poza"));
    let r = execute(
        &plan(vec![
            op(Move, &t.c("plik"), &t.d("plik")),
            op(Move, &t.c("l"), &t.d("l")),
            op(Copy, &t.c("k"), &t.d("k")),
        ]),
        Opts { hash: false, permanent: false },
        &Exec::default(),
    );
    assert_eq!(r.done, 3, "{:?}", r.failed);
    assert!(!there(&t.c("plik")) && !there(&t.c("l")) && there(&t.c("k\\1")) && there(&t.c("poza\\straznik")));
    assert_eq!((get(&t.d("plik")), get(&t.d("k\\1")), get(&t.d("l\\straznik"))), ("p".into(), "k".into(), "s".into()));
}
#[test]
fn nested_ops() {
    for far in [false, true] {
        let t = tmp();
        let to = |p: &str| if far { t.d(p) } else { t.c(&format!("na\\{p}")) };
        for f in [
            "p\\src\\a",
            "p\\node_modules\\m",
            "p\\assets\\deep\\g",
            "p\\assets\\o",
            "p\\doc\\d",
            "b\\1",
            "bk\\x\\1",
            "n\\1",
        ] {
            put(&t.c(f), f)
        }
        let (r, e) = go(vec![
            op(Move, &t.c("p"), &to("p2")),
            op(Delete, &t.c("p\\node_modules"), ""),
            op(Move, &t.c("p\\assets"), &to("assets")),
            op(Move, &t.c("p\\assets\\deep"), &to("deep")),
            op(Rename, &t.c("p\\doc"), &to("p2\\docs")),
            op(Move, &t.c("n"), &t.c("p\\n")), // do środka tego, co się przenosi
            op(Delete, &t.c("bk\\x"), ""),
            op(Copy, &t.c("bk"), &to("bk")), // kopia przed usuwaniem wnętrza
            op(NewDir, &to("nowy\\pod"), ""),
            op(Move, &t.c("b"), &to("nowy\\b")),
        ]);
        assert_eq!((r.done, r.failed.len()), (10, 0), "{:?}", r.failed);
        for (f, c) in [
            ("p2\\src\\a", "p\\src\\a"),
            ("assets\\o", "p\\assets\\o"),
            ("deep\\g", "p\\assets\\deep\\g"),
            ("p2\\docs\\d", "p\\doc\\d"),
            ("p2\\n\\1", "n\\1"),
            ("bk\\x\\1", "bk\\x\\1"),
            ("nowy\\b\\1", "b\\1"),
        ] {
            assert_eq!(get(&to(f)), c)
        }
        for f in [t.c("p"), t.c("n"), t.c("b"), t.c("bk\\x"), to("p2\\node_modules"), to("p2\\assets"), to("p2\\doc")] {
            assert!(!there(&f), "{f}")
        }
        assert!(there(&to("nowy\\pod")) && there(&t.c("bk")));
        assert_eq!(e.done.load(Relaxed), e.total.load(Relaxed));
        // cofnięcie odtwarza układ sprzed przeniesień
        undo(history().iter().find(|h| back(h, &t.c("p"))).unwrap().id).unwrap();
        for f in ["p\\src\\a", "p\\assets\\deep\\g", "p\\assets\\o", "p\\doc\\d", "b\\1", "n\\1"] {
            assert_eq!(get(&t.c(f)), f)
        }
    }
}
#[test]
fn deletes_go_first() {
    let ops = [
        op(Move, "C:\\a", "D:\\a"),
        op(Copy, "C:\\b", "D:\\b"),
        op(Delete, "C:\\p", ""),
        op(Move, "C:\\p\\keep", "D:\\keep"), // ratunek przed usunięciem p
        op(Delete, "C:\\k", ""),
        op(Delete, "C:\\a\\x", ""),
    ];
    assert_eq!(crate::plan::graph(&ops).class, [2, 2, 0, 1, 0, 0]);
}
/// Kosz i przeniesienia na przemian: jeden wpis, cofany od ostatniego kroku.
#[test]
fn plan_undone_at_once() {
    let t = tmp();
    let files = ["a\\keep\\1", "a\\2", "k\\1"];
    for f in files {
        put(&t.c(f), f)
    }
    let ops = vec![op(Move, &t.c("a\\keep"), &t.c("keep")), op(Delete, &t.c("a"), ""), op(Delete, &t.c("k"), "")];
    let r = execute(&plan(ops), Opts { hash: true, permanent: false }, &Exec::default());
    assert_eq!((r.done, r.failed.len()), (3, 0), "{:?}", r.failed);
    let e = history().remove(0);
    assert!(back(&e, &t.c("a\\keep")) && matches!(&e.undo, Undo::Steps(v) if v.len() == 3), "{e:?}");
    undo(e.id).unwrap();
    for f in files {
        assert_eq!(get(&t.c(f)), f)
    }
    assert!(!there(&t.c("keep")));
}
#[test]
fn failed_rescue_blocks_delete() {
    let t = tmp();
    for f in ["a\\keep\\1", "a\\2", "k\\1"] {
        put(&t.c(f), "x")
    }
    let lock = fs::OpenOptions::new().read(true).share_mode(1).open(t.c("a\\keep\\1")).unwrap();
    let (r, _) = go(vec![
        op(Delete, &t.c("a"), ""),
        op(Move, &t.c("a\\keep"), &t.d("keep")),
        op(Copy, &t.c("k"), &t.c("a")),
        op(Delete, &t.c("k"), ""),
    ]);
    drop(lock);
    assert_eq!((r.done, r.failed.len()), (0, 4), "{:?}", r.failed);
    assert!(there(&t.c("a\\keep\\1")) && there(&t.c("a\\2")) && there(&t.c("k\\1")));
}
#[test]
fn rescue_before_delete_in_any_order() {
    for late in [false, true] {
        for locked in [false, true] {
            let t = tmp();
            for f in ["a\\keep\\1", "a\\2"] {
                put(&t.c(f), "x")
            }
            let mut v = vec![op(Move, &t.c("a\\keep"), &t.d("keep")), op(Delete, &t.c("a"), "")];
            if late {
                v.reverse()
            }
            let mut p = Plan::default();
            for o in v {
                p.add(o).unwrap()
            }
            assert_eq!(errors(&p), Vec::<String>::new());
            let lock = locked.then(|| fs::OpenOptions::new().read(true).share_mode(1).open(t.c("a\\keep\\1")).unwrap());
            let r = execute(&p, H, &Exec::default());
            drop(lock);
            assert_eq!(
                (r.done, there(&t.c("a\\2")), there(&t.c("a\\keep\\1")), there(&t.d("keep\\1"))),
                if locked { (0, true, true, false) } else { (2, false, false, true) },
                "{:?}",
                r.failed
            );
        }
    }
    // operacja ratunkowa z niepoprawnym celem też wstrzymuje usunięcie
    let t = tmp();
    put(&t.c("a\\keep"), "x");
    assert_eq!(go(vec![op(Delete, &t.c("a"), ""), op(Move, &t.c("a\\keep"), &t.c("x|y"))]).0.failed.len(), 2);
    assert!(there(&t.c("a\\keep")));
}
/// Strumienie folderu jadą z nim; gdy dysk docelowy ich nie zna, oryginał zostaje.
#[test]
#[cfg_attr(not(far), ignore = "needs PIXTREE_TEST_FAR")]
fn alternate_streams() {
    let t = tmp();
    put(&t.c("f\\1"), "x");
    put(&t.c("p"), "x");
    fs::write(t.c("f:dane"), "folder").unwrap();
    fs::write(t.c("p:dane"), "plik").unwrap();
    run::FAT.store(true, Relaxed);
    for p in ["f", "p"] {
        let (r, _) = go(vec![op(Move, &t.c(p), &t.d(p))]);
        assert!(
            fails(&r).contains("nie zachowa dodatkowych danych (dane)") && there(&t.c(p)) && !there(&t.d(p)),
            "{r:?}"
        );
    }
    run::FAT.store(false, Relaxed);
    let (r, _) = go(vec![op(Move, &t.c("f"), &t.d("f")), op(Move, &t.c("p"), &t.d("p"))]);
    assert_eq!(
        (r.done, get(&t.d("f:dane")), get(&t.d("p:dane"))),
        (2, "folder".into(), "plik".into()),
        "{:?}",
        r.failed
    );
}
#[test]
fn streams_of_a_folder_are_seen() {
    let t = tmp();
    fs::create_dir(t.c("f")).unwrap();
    fs::write(t.c("f:dane"), "folder").unwrap();
    assert_eq!(sys::streams(&vp(&t.c("f"))).unwrap(), [(":dane:$DATA".into(), 6, blake3::hash(b"folder"))]);
}
#[test]
fn flush_keeps_attributes() {
    let t = tmp();
    put(&t.c("ro"), "x");
    let p = vp(&t.c("ro"));
    sys::set_attrs(&p, 1 | 2).unwrap();
    sys::flush(&p, true).unwrap();
    assert_eq!(fs::metadata(&p).unwrap().file_attributes() & 3, 3);
}
