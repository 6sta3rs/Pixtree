//! Kopiowanie wieloma wątkami: zmiany oryginału w trakcie, stop, pauza, blokady i błąd programu.
use super::*;
use std::time::Duration;

/// Tyle plików, żeby pracowało wszystkie osiem wątków.
fn many(t: &T, n: usize) {
    for i in 0..n {
        put(&t.c(&format!("s\\{}\\{i}", i % 5)), vec![i as u8; 5000])
    }
}
fn all_there(t: &T, n: usize) {
    for i in 0..n {
        assert_eq!(fs::read(t.c(&format!("s\\{}\\{i}", i % 5))).unwrap(), vec![i as u8; 5000])
    }
}
/// Data zapisu musi się różnić od poprzedniej.
fn later() {
    std::thread::sleep(Duration::from_millis(30))
}
/// Zmiana w trakcie kopiowania nie kasuje całej kopii: następna runda poprawia tylko to, co się różni.
fn change_at(at: &'static str, kind: Kind) {
    let t = tmp();
    one_try();
    many(&t, 100);
    let s = t.c("s");
    when(at, move || {
        later();
        fs::write(format!("{s}\\1\\1"), "nowa treść").unwrap();
        fs::remove_dir_all(format!("{s}\\4")).unwrap();
        put(&format!("{s}\\nowy\\n"), "n")
    });
    let e = Arc::new(Exec::default());
    let r = execute(&plan(vec![op(kind, &t.c("s"), &t.d("s"))]), H, &e);
    unhook();
    assert_eq!((r.done, r.failed.len()), (1, 0), "{at}: {:?}", r.failed);
    assert_eq!((get(&t.d("s\\1\\1")), get(&t.d("s\\nowy\\n"))), ("nowa treść".into(), "n".into()));
    assert!(!there(&t.d("s\\4")) && there(&t.c("s")) == (kind == Copy));
    assert_eq!(fs::read(t.d("s\\3\\98")).unwrap(), vec![98; 5000]);
    let n = e.now();
    assert_eq!((n.done, n.files, n.checked), (e.total.load(Relaxed), 81, n.done), "liczniki po poprawce");
    no_junk(&t.0);
    no_junk(&t.1);
}
#[test]
fn changed_files_are_copied_again() {
    change_at("skopiowane", Copy)
}
#[test]
#[cfg_attr(not(far), ignore = "needs PIXTREE_TEST_FAR")]
fn files_changed_after_the_copy_stands_are_copied_again() {
    change_at("skopiowane", Move);
    change_at("kopia na miejscu", Move)
}
/// Pliki, które znikają albo zmieniają się w trakcie własnego kopiowania, nie przerywają całości.
#[test]
fn vanished_files_do_not_stop_the_copy() {
    let t = tmp();
    one_try();
    put(&t.c("s\\a"), "a");
    put(&t.c("s\\b"), vec![1u8; 3 << 20]);
    put(&t.c("s\\z"), "z");
    let s = t.c("s");
    when("zapisany", move || {
        later();
        fs::write(format!("{s}\\a"), "A").unwrap();
        // ostatni plik spisu, ten, przez który idzie pełne opróżnienie
        fs::remove_file(format!("{s}\\z")).unwrap()
    });
    let (r, e) = go(vec![op(Copy, &t.c("s"), &t.d("s"))]);
    assert_eq!((r.done, r.failed.len()), (1, 0), "{:?}", r.failed);
    assert_eq!((get(&t.d("s\\a")), fs::metadata(t.d("s\\b")).unwrap().len()), ("A".into(), 3 << 20));
    assert!(!there(&t.d("s\\z")) && e.now().files == 2);
}
/// Plik, który zmienia się bez przerwy, kończy się jasnym błędem, a oryginał zostaje.
#[test]
fn endless_changes_fail() {
    let t = tmp();
    one_try();
    put(&t.c("s\\a"), "a");
    let (f, n) = (t.c("s\\a"), Arc::new(AtomicU32::new(0)));
    let k = n.clone();
    on_hook(move |s| {
        if s == "skopiowane" {
            later();
            fs::write(&f, format!("{}", k.fetch_add(1, Relaxed))).unwrap()
        }
    });
    let (r, e) = go(vec![op(Copy, &t.c("s"), &t.d("s"))]);
    unhook();
    assert!(fails(&r).contains("zmienił się"), "{r:?}");
    assert!(matches!(e.status.lock().unwrap()[0], Status::Failed(Why::Changed, _)));
    assert_eq!((n.load(Relaxed), get(&t.c("s\\a"))), (4, "3".into()));
    assert!(!there(&t.d("s")));
    no_junk(&t.1);
}
#[test]
fn one_locked_file_among_many_leaves_nothing() {
    let t = tmp();
    one_try();
    many(&t, 200);
    let l = fs::OpenOptions::new().read(true).share_mode(0).open(t.c("s\\2\\102")).unwrap();
    let mut kinds = vec![Copy];
    kinds.extend(far().map(|_| Move));
    for k in kinds {
        let (r, e) = go(vec![op(k, &t.c("s"), &t.d("nad\\s"))]);
        assert!(r.done == 0 && fails(&r).contains("jest używany przez") && fails(&r).contains("102"), "{r:?}");
        assert!(matches!(e.status.lock().unwrap()[0], Status::Failed(Why::Locked, _)));
        assert!(!there(&t.d("nad")));
    }
    drop(l);
    all_there(&t, 200);
    no_junk(&t.0)
}
/// Osiem wątków w połowie plików: pauza zatrzymuje liczniki, stop sprząta. Naraz jest otwartych najwyżej tyle plików, ile wolno.
#[test]
fn stop_and_pause_with_eight_workers() {
    let t = tmp();
    many(&t, 200);
    for stop in [false, true] {
        let e = Arc::new(Exec::default());
        let (e2, e3, mut n) = (e.clone(), e.clone(), 0);
        on_hook(move |s| {
            n += (s == "plik") as u32;
            if n == 50 {
                e2.pause.store(true, Relaxed)
            }
        });
        let ops = vec![op(Copy, &t.c("s"), &t.d("k"))];
        let h = std::thread::spawn(move || execute(&plan(ops), H, &e3));
        while !e.pause.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(2))
        }
        // każdy wątek kończy najpierw swój plik, a na zajętym komputerze to trwa
        let t0 = std::time::Instant::now();
        while run::open_now() > 0 && t0.elapsed().as_secs() < 5 {
            std::thread::sleep(Duration::from_millis(10))
        }
        std::thread::sleep(Duration::from_millis(250));
        let was = e.now();
        // miejsca wstrzymanego planu są wolne dla kogoś innego
        assert_eq!((run::open_now(), run::open_most() <= run::FILES), (0, true));
        std::thread::sleep(Duration::from_millis(200));
        assert!(e.now() == was && !h.is_finished() && was.files < 200, "{was:?}");
        unhook();
        if stop {
            e.stop.store(true, Relaxed)
        } else {
            e.pause.store(false, Relaxed)
        }
        let r = h.join().unwrap();
        assert_eq!((r.done, r.failed.len(), there(&t.d("k"))), (!stop as usize, 0, !stop), "{:?}", r.failed);
        no_junk(&t.1);
        let _ = fs::remove_dir_all(t.d("k"));
    }
    all_there(&t, 200)
}
/// Cztery tory, a każdy chce ośmiu wątków: nikt nie czeka na siebie i limit jest wspólny.
#[test]
fn four_lanes_share_the_file_limit() {
    let t = tmp();
    many(&t, 200);
    let e = Exec::default();
    let r = execute(&plan((0..5).map(|i| op(Copy, &t.c(&format!("s\\{i}")), &t.d(&format!("{i}")))).collect()), H, &e);
    assert_eq!((r.done, e.now().files, run::open_now()), (5, 200, 0), "{:?}", r.failed);
    assert!((2..=run::FILES).contains(&run::open_most()), "{}", run::open_most());
}
/// Pamięć dysku jest opróżniana raz, po ostatnim pliku i przed zmianą nazwy; poza NTFS przy każdym pliku.
#[test]
#[cfg_attr(not(far), ignore = "needs PIXTREE_TEST_FAR")]
fn disk_cache_is_flushed_once_after_the_last_file() {
    let t = tmp();
    one_try();
    LANES.store(1, Relaxed);
    for fat in [false, true] {
        many(&t, 40);
        run::FAT.store(fat, Relaxed);
        let seen = Arc::new(Mutex::new(vec![]));
        let s2 = seen.clone();
        on_hook(move |s| s2.lock().unwrap().push(s.to_string()));
        let (r, _) = go(vec![op(Move, &t.c("s"), &t.d(&format!("s{fat}")))]);
        unhook();
        run::FAT.store(false, Relaxed);
        assert_eq!(r.done, 1, "{:?}", r.failed);
        let v = seen.lock().unwrap();
        let at = |x: &str| v.iter().rposition(|s| s == x).unwrap();
        assert!(at("plik") < at("pełny zapis") && at("pełny zapis") < at("przed zmianą nazwy"), "{v:?}");
        let n = v.iter().filter(|s| *s == "pełny zapis").count();
        // równoległe wywołania z różnych wątków mogą się w teście pominąć, więc przy FAT liczy się „dużo”
        assert!(if fat { n > 5 } else { n == 1 }, "{n}");
    }
}
/// Błąd programu na każdym etapie przeniesienia: oryginał jest z powrotem na miejscu albo kopia jest cała i da się cofnąć.
#[test]
#[cfg_attr(not(far), ignore = "needs PIXTREE_TEST_FAR")]
fn program_error_gives_the_original_back() {
    std::panic::set_hook(Box::new(|i| {
        if !i.to_string().contains("celowy") {
            eprintln!("{i}")
        }
    }));
    let at = [
        "zapisany",
        "plik",
        "pełny zapis",
        "skopiowane",
        "przed zmianą nazwy",
        "kopia na miejscu",
        "oryginał odłożony",
        "oryginał znika",
    ];
    for at in at {
        let t = tmp();
        one_try();
        many(&t, 40);
        put(&t.c("obok"), "x");
        // jest też co cofnąć, więc cofnięcie nie może powiedzieć „gotowe” o czymś, czego nie oddało
        let mv = |a: &str, b: &str| op(Move, &t.c(a), b);
        when(at, || panic!("celowy błąd w teście"));
        let (r, e) = go(vec![mv("obok", &t.c("obok2")), mv("s", &t.d("s"))]);
        unhook();
        let last = at == "oryginał znika";
        assert_eq!((r.done, r.failed.len()), if last { (2, 0) } else { (1, 1) }, "{at}: {:?}", r.failed);
        if last {
            assert!(e.log.lock().unwrap().iter().any(|l| l.2 && l.1.contains("s.pixtree-old")));
        } else {
            assert!(fails(&r).contains("błąd programu") && !there(&t.d("s")));
            all_there(&t, 40);
            no_junk(&t.0)
        }
        no_junk(&t.1);
        undo(r.id.unwrap()).unwrap();
        all_there(&t, 40);
        assert!(there(&t.c("obok")) && !there(&t.d("s")), "{at}");
    }
}
