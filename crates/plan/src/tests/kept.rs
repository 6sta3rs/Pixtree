//! Rzeczy, które plan miał zachować, choć coś poszło nie po myśli.
use super::*;
use std::time::Duration;

/// Dopisane w ostatniej chwili zostaje obok jako `.pixtree-old`, więc folderu nad tym nie wolno usunąć.
#[test]
#[cfg_attr(not(far), ignore = "needs PIXTREE_TEST_FAR")]
fn late_line_in_a_moved_log_is_not_deleted_with_its_folder() {
    let t = tmp();
    put(&t.c("logs-syslog\\today.log"), "stara linia\n");
    put(&t.c("logs-syslog\\old.log"), "x");
    let f = t.c("logs-syslog\\today.log");
    // program, który dopisuje i pozwala innym usuwać
    let mut w = fs::OpenOptions::new().append(true).share_mode(7).open(f).unwrap();
    when("oryginał znika", move || {
        use std::io::Write;
        std::thread::sleep(Duration::from_millis(30));
        w.write_all("nowa linia\n".as_bytes()).unwrap()
    });
    let ops = vec![op(Move, &t.c("logs-syslog\\today.log"), &t.d("today.log")), op(Delete, &t.c("logs-syslog"), "")];
    let e = Exec::default();
    let r = execute(&plan(ops.clone()), H, &e);
    unhook();
    let id = r.id;
    assert_eq!((r.done, r.failed.len()), (1, 1), "{:?}", r.failed);
    assert!(get(&t.c("logs-syslog\\today.log.pixtree-old")).contains("nowa linia") && there(&t.d("today.log")));
    // reszta planu nie wie już o przeniesieniu, a dalej nie wolno jej tego usunąć
    let left = plan(ops).left(&e.status.lock().unwrap(), &e.went.lock().unwrap());
    let r = execute(&left, H, &Exec::default());
    assert_eq!(r.done, 0);
    assert!(get(&t.c("logs-syslog\\today.log.pixtree-old")).contains("nowa linia"));
    // cofnięcie oddaje plik, a dopisana linia dalej leży obok
    undo(id.unwrap()).unwrap();
    assert!(get(&t.c("logs-syslog\\today.log")).starts_with("stara linia") && !there(&t.d("today.log")));
    assert!(get(&t.c("logs-syslog\\today.log.pixtree-old")).contains("nowa linia"));
}
#[test]
fn folder_with_leftovers_of_a_move_is_not_deleted() {
    let t = tmp();
    put(&t.c("logs\\today.log.pixtree-old"), "nowa linia");
    put(&t.c("logs\\x"), "x");
    for permanent in [true, false] {
        let p = plan(vec![op(Delete, &t.c("logs"), "")]);
        let r = execute(&p, Opts { hash: true, permanent }, &Exec::default());
        assert!(r.done == 0 && fails(&r).contains("today.log.pixtree-old"), "{r:?}");
        assert!(there(&t.c("logs\\today.log.pixtree-old")) && there(&t.c("logs\\x")));
    }
    // wskazane wprost znika
    assert_eq!(go(vec![op(Delete, &t.c("logs\\today.log.pixtree-old"), "")]).0.done, 1);
}
/// Stare zostaje na miejscu, gdy nowego nie da się ruszyć albo się nie zmieści.
#[test]
fn old_item_stays_until_the_new_one_can_move() {
    let t = tmp();
    put(&t.c("nowe\\1"), "nowe");
    put(&t.c("stare\\1"), "stare");
    let l = hold(&t.c("nowe\\1"));
    let ops = vec![op(Delete, &t.c("stare"), ""), op(Move, &t.c("nowe"), &t.c("stare"))];
    let (r, e) = go(ops);
    drop(l);
    assert_eq!((r.done, get(&t.c("stare\\1")).as_str()), (0, "stare"), "{:?}", r.failed);
    assert!(matches!(e.status.lock().unwrap()[..], [Status::Failed(Why::Locked, _), Status::Failed(Why::Held, _)]));
    // kopii wystarczy odczyt, ale plik otwarty na wyłączność nie da się przeczytać
    let l = fs::OpenOptions::new().read(true).share_mode(0).open(t.c("nowe\\1")).unwrap();
    let copy = vec![op(Delete, &t.c("stare"), ""), op(Copy, &t.c("nowe"), &t.c("stare"))];
    assert_eq!((go(copy.clone()).0.done, get(&t.c("stare\\1")).as_str()), (0, "stare"));
    drop(l);
    *ROOM.lock().unwrap() = Some(Box::new(|| 2));
    assert_eq!((go(copy).0.done, get(&t.c("stare\\1")).as_str()), (0, "stare"));
}
/// Zastąpienie kopią albo nowym folderem też da się cofnąć: to, co stanęło w miejscu starego, idzie do Kosza.
#[test]
fn item_replaced_with_a_copy_can_come_back() {
    let t = tmp();
    put(&t.c("nowe"), "nowe");
    put(&t.c("stare"), "stare");
    put(&t.c("snapshots\\1"), "s");
    let (r, _) = go(vec![
        op(Delete, &t.c("stare"), ""),
        op(Copy, &t.c("nowe"), &t.c("stare")),
        op(Delete, &t.c("snapshots"), ""),
        op(NewDir, &t.c("snapshots"), ""),
    ]);
    assert!(r.done == 4 && get(&t.c("stare")) == "nowe" && !there(&t.c("snapshots\\1")), "{:?}", r.failed);
    let m = undo(r.id.unwrap()).unwrap();
    assert_eq!(
        (get(&t.c("stare")), get(&t.c("nowe")), get(&t.c("snapshots\\1"))),
        ("stare".into(), "nowe".into(), "s".into())
    );
    assert!(m.contains("stare"), "mówi, co jest teraz w Koszu: {m}");
    // kopia jest już w Koszu, więc oryginału też nie wolno usunąć; to samo po drugim zapytaniu, gdy wpis jest cofnięty
    let mut p = plan(["nowe", "stare", "snapshots\\1", "inne"].map(|f| op(Delete, &t.c(f), "")).to_vec());
    spare(&mut [&mut p], &undo_brings(r.id.unwrap()));
    assert_eq!(p.ops, [op(Delete, &t.c("inne"), "")]);
    sweep(&t);
}
/// Zepsuta operacja, która miała zająć miejsce starego, też wstrzymuje jego usunięcie.
#[test]
fn unclear_replacement_keeps_the_old_item() {
    let t = tmp();
    for f in ["nowe", "stare"] {
        put(&t.c(f), f)
    }
    let (r, _) = go(vec![
        op(Copy, &t.c("nowe"), &t.c("obok")),
        op(Move, &t.c("nowe"), &t.c("stare")),
        op(Delete, &t.c("stare"), ""),
    ]);
    assert!(r.done == 0 && get(&t.c("stare")) == "stare", "{r:?}");
}
/// Operacja przez krótką nazwę 8.3: cofnięcie oddaje pełną nazwę, a usunięte da się znaleźć w Koszu.
#[test]
fn undo_gives_back_long_names() {
    let t = tmp();
    for d in ["backup-full-2026-11", "decommissioned-hosts"] {
        put(&t.c(&format!("{d}\\1")), d)
    }
    let (a, b) = (t.c("BACKUP~1"), t.c("DECOMM~1"));
    if !there(&a) || !there(&b) {
        return eprintln!("ten dysk nie tworzy nazw 8.3");
    }
    let p = plan(vec![op(Move, &a, &t.c("przeniesione")), op(Delete, &b, "")]);
    let r = execute(&p, Opts { hash: true, permanent: false }, &Exec::default());
    assert_eq!(r.done, 2, "{:?}", r.failed);
    undo(r.id.unwrap()).unwrap();
    let mut n: Vec<String> =
        fs::read_dir(&t.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    n.sort();
    assert_eq!(n, ["backup-full-2026-11", "decommissioned-hosts"]);
}
/// Długie nazwy różne dopiero za 230. znakiem nie dostają tej samej nazwy tymczasowej.
#[test]
fn long_names_copied_together_do_not_mix() {
    let n = |i: usize| format!("{}-{i}", "telemetry-".repeat(24));
    for round in 0..15 {
        let t = tmp();
        for i in 0..4 {
            put(&t.c(&n(i)), format!("{i}").repeat(300_000))
        }
        let (r, _) = go((0..4).map(|i| op(Copy, &t.c(&n(i)), &t.d(&format!("k\\{}", n(i))))).collect());
        assert_eq!(r.done, 4, "{round}: {:?}", r.failed);
        for i in 0..4 {
            assert!(get(&t.d(&format!("k\\{}", n(i)))).starts_with(&i.to_string()))
        }
        no_junk(&t.d("k"));
    }
}
/// Pauza zaraz po szybkich przeniesieniach: wszystkie są już w historii, bo pauza może skończyć się wyłączeniem.
#[test]
fn pause_saves_the_way_back_first() {
    let t = tmp();
    for i in 0..6 {
        put(&t.c(&format!("srv-{i}")), "x")
    }
    LANES.store(2, Relaxed);
    let e = Arc::new(Exec::default());
    let (e2, mut n) = (e.clone(), 0);
    on_hook(move |s| {
        n += (s == "operacja") as u32;
        if n == 4 {
            e2.pause.store(true, Relaxed)
        }
    });
    let ops = (0..6).map(|i| op(Move, &t.c(&format!("srv-{i}")), &t.c(&format!("nowe-{i}")))).collect();
    let e3 = e.clone();
    let h = std::thread::spawn(move || execute(&plan(ops), H, &e3));
    std::thread::sleep(Duration::from_millis(500));
    let done = e.went.lock().unwrap().clone();
    let saved = done.iter().filter(|w| history().iter().any(|h| back(h, &w.1))).count();
    unhook();
    e.pause.store(false, Relaxed);
    assert_eq!(h.join().unwrap().done, 6);
    assert!(done.len() >= 4 && saved == done.len(), "{saved} z {}", done.len());
}
/// Wiele kopii, które się nie mieszczą: o miejsce pytamy raz na przebieg, a nie raz na parę operacji.
#[test]
fn full_disk_does_not_slow_the_start() {
    let t = tmp();
    let n = 60;
    for i in 0..n {
        put(&t.c(&format!("vm-{i}")), vec![0u8; 9000])
    }
    // dwa puste pliki kosztują więcej czasu niż jeden mały, więc ta kopia jest ostatnia w kolejce
    for f in ["1", "2"] {
        put(&t.c(&format!("zmiesci-sie\\{f}")), "")
    }
    let asked = Arc::new(AtomicU32::new(0));
    let (a, first) = (asked.clone(), Arc::new(AtomicU32::new(u32::MAX)));
    *ROOM.lock().unwrap() = Some(Box::new(move || {
        a.fetch_add(1, Relaxed);
        10_000
    }));
    let (a, f) = (asked.clone(), first.clone());
    on_hook(move |s| {
        if s == "operacja" {
            f.fetch_min(a.load(Relaxed), Relaxed);
        }
    });
    let mut ops: Vec<Op> = (0..n).map(|i| op(Copy, &t.c(&format!("vm-{i}")), &t.d(&format!("k\\vm-{i}")))).collect();
    ops.push(op(Copy, &t.c("zmiesci-sie"), &t.d("k\\ok")));
    let e = Exec::default();
    execute(&plan(ops), H, &e);
    unhook();
    assert_eq!(e.status.lock().unwrap()[n], Status::Done);
    assert!(first.load(Relaxed) < 20, "pytań o miejsce przed pierwszą operacją: {first:?}");
}
/// Cel, który przez dowiązanie jest źródłem, nie jest zmianą.
#[test]
fn target_that_is_the_source_through_a_junction_stays_in_place() {
    let t = tmp();
    put(&t.c("a\\1"), "1");
    junction(&t.c("j"), &t.c("a"));
    let p = plan(vec![op(Move, &t.c("a\\1"), &t.c("j\\1"))]);
    let v: Vec<_> = p.validate(&[]).into_iter().map(|i| (i.level, i.why)).collect();
    assert_eq!(v, [(Level::Warn, Why::Done)]);
    let r = execute(&p, H, &Exec::default());
    assert!(r.done == 1 && get(&t.c("a\\1")) == "1", "{:?}", r.failed);
    // sama wielkość liter dalej się zmienia
    assert_eq!(go(vec![op(Rename, &t.c("a"), &t.c("A"))]).0.done, 1);
    assert!(fs::read_dir(&t.0).unwrap().any(|e| e.unwrap().file_name() == "A"));
}
/// Cel pod czymś, co jest plikiem, widać od razu i prostym zdaniem.
#[test]
fn target_under_a_file_is_a_clear_problem() {
    let t = tmp();
    for f in ["a", "b", "plik"] {
        put(&t.c(f), f)
    }
    let p = plan(vec![op(Move, &t.c("a"), &t.c("plik\\a")), op(NewDir, &t.c("plik\\x\\y"), "")]);
    let v: Vec<_> = p.validate(&[]).into_iter().filter(|i| i.level == Level::Error).collect();
    assert!(v.len() == 2 && v.iter().all(|i| i.text.contains("plik jest plikiem")), "{v:?}");
    // plik stanął tam dopiero w trakcie
    let (r, _) = go(vec![op(Move, &t.c("a"), &t.c("nowy")), op(Move, &t.c("b"), &t.c("nowy\\b"))]);
    assert!(r.done == 1 && fails(&r).contains("nowy jest plikiem"), "{r:?}");
}
