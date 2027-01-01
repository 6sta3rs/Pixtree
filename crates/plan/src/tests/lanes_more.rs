use super::{lanes::small, *};
use std::time::Duration;

fn spin(what: &str, f: impl Fn() -> bool) {
    let t = std::time::Instant::now();
    while !f() {
        assert!(t.elapsed().as_secs() < 20, "{what}");
        std::thread::sleep(Duration::from_millis(5))
    }
}
/// Dwie kopie, które razem się nie zmieszczą, idą jedna po drugiej i obie się udają.
#[test]
fn copies_that_do_not_fit_together_take_turns() {
    let t = tmp();
    for i in 0..2 {
        for k in 0..3 {
            put(&t.c(&format!("snap-{i}\\{k}")), vec![i as u8; 2 << 20])
        }
    }
    // miejsca jest 8 MB, a każda kopia ma 6
    let e = Arc::new(Exec::default());
    let (e3, to) = (e.clone(), t.1.clone());
    *ROOM.lock().unwrap() = Some(Box::new(move || (8u64 << 20).saturating_sub(run::measure(&to).0)));
    let max = Arc::new(AtomicU32::new(0));
    let m = max.clone();
    on_hook(move |_| {
        let n = e3.status.lock().unwrap().iter().filter(|s| **s == Status::Running).count();
        m.fetch_max(n as u32, Relaxed);
    });
    let ops = (0..2).map(|i| op(Copy, &t.c(&format!("snap-{i}")), &t.d(&format!("k-{i}")))).collect();
    let r = execute(&plan(ops), H, &e);
    assert_eq!((r.done, max.load(Relaxed)), (2, 1), "{:?}", r.failed);
}
/// Pauza zatrzymuje liczniki wszystkich torów, a po wznowieniu plan kończy się w całości.
#[test]
fn pause_stops_every_lane() {
    let t = tmp();
    for i in 0..8 {
        small(&t, &format!("logs-{i}"), 25)
    }
    let e = Arc::new(Exec::default());
    let (e2, mut n) = (e.clone(), 0);
    on_hook(move |s| {
        n += (s == "plik") as u32;
        if n == 30 {
            e2.pause.store(true, Relaxed)
        }
    });
    let (e3, ops) = (e.clone(), (0..8).map(|i| op(Copy, &t.c(&format!("logs-{i}")), &t.d(&format!("l{i}")))).collect());
    let h = std::thread::spawn(move || execute(&plan(ops), H, &e3));
    spin("pauza", || e.pause.load(Relaxed));
    std::thread::sleep(Duration::from_millis(250));
    let was = e.now();
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!((e.now(), was.lanes.len()), (was.clone(), 4));
    unhook();
    e.pause.store(false, Relaxed);
    let r = h.join().unwrap();
    assert_eq!((r.done, e.now().files, e.now().checked), (8, 200, e.total.load(Relaxed)), "{:?}", r.failed);
}
/// Usuwanie czegoś, czego już nie ma, jest skończone. Milczący dysk to co innego.
#[test]
fn deleting_what_is_gone_counts_as_done() {
    let t = tmp();
    put(&t.c("a\\1"), "x");
    let off = ('E'..='Z').find(|c| !sys::drive_exists(*c)).unwrap();
    let p = plan(vec![
        op(Delete, &t.c("nie ma"), ""),
        op(Delete, &format!("{off}:\\stare"), ""),
        op(Delete, &t.c("a"), ""),
    ]);
    let why: Vec<_> =
        p.validate(&[]).into_iter().filter(|i| i.why != Why::Other).map(|i| (i.op, i.level, i.why)).collect();
    assert_eq!(why, [(Some(0), Level::Warn, Why::Done), (Some(1), Level::Error, Why::Drive)]);
    let e = Exec::default();
    let r = execute(&p, H, &e);
    assert_eq!((r.done, r.failed.len()), (2, 1), "{:?}", r.failed);
    assert!(matches!(e.status.lock().unwrap()[1], Status::Failed(Why::Drive, _)));
    assert!(e.log.lock().unwrap().iter().any(|l| l.1.contains("Już nie ma")) && !there(&t.c("a")));
}
/// Zamiana starego na nowe: stare idzie do Kosza także przy „na stałe”, a cofnięcie oddaje oba.
#[test]
fn replaced_item_can_come_back() {
    let t = tmp();
    put(&t.c("nowe"), "nowe");
    put(&t.c("stare"), "stare");
    let ops = vec![op(Delete, &t.c("stare"), ""), op(Move, &t.c("nowe"), &t.c("stare"))];
    let (r, _) = go(ops.clone());
    assert!(r.done == 2 && get(&t.c("stare")) == "nowe", "{:?}", r.failed);
    undo(r.id.unwrap()).unwrap();
    assert_eq!((get(&t.c("stare")), get(&t.c("nowe"))), ("stare".into(), "nowe".into()));
    // nowego nie ma: stare zostaje, choć samo jego usunięcie jest poprawne
    fs::remove_file(t.c("nowe")).unwrap();
    let (r, e) = go(ops);
    assert!(r.done == 0 && get(&t.c("stare")) == "stare");
    assert!(matches!(e.status.lock().unwrap()[..], [Status::Failed(Why::Held, _), Status::Failed(Why::Gone, _)]));
}
/// Błąd zatrzymuje tylko swoją operację i te, które na niej wiszą; wstrzymana z zewnątrz działa tak samo.
#[test]
fn errors_hold_back_only_their_dependents() {
    let t = tmp();
    for f in ["a\\keep", "a\\2", "x", "y", "p", "q", "za petla\\p"] {
        put(&t.c(f), f)
    }
    let p = plan(vec![
        op(Delete, &t.c("a"), ""),
        op(Move, &t.c("a\\nie ma"), &t.d("keep")),
        op(Copy, &t.c("x"), &t.d("x")),
        op(Rename, &t.c("p"), &t.c("q")),
        op(Rename, &t.c("q"), &t.c("p")),
        op(Copy, &t.c("y"), &t.d("y")),
    ]);
    let v: Vec<_> =
        p.validate(&[]).into_iter().filter(|i| i.level == Level::Error).map(|i| (i.op.unwrap(), i.why)).collect();
    assert_eq!(v, [(3, Why::Loop), (4, Why::Loop), (1, Why::Gone), (0, Why::Held)]);
    let e = Exec::default();
    e.hold.lock().unwrap().push((5, Why::Duplicate, "zmieniony".into()));
    let r = execute(&p, H, &e);
    assert_eq!((r.done, r.failed.len()), (1, 5), "{:?}", r.failed);
    assert!(there(&t.d("x")) && !there(&t.d("y")) && get(&t.c("a\\2")) == "a\\2");
    assert!(matches!(e.status.lock().unwrap()[5], Status::Failed(Why::Duplicate, _)));
}
/// Kopia, której oryginał zaraz zniknie na stałe, musi być na dysku, zanim to się stanie. Zwykła kopia na to nie czeka.
#[test]
fn copy_is_flushed_before_its_original_is_deleted() {
    for (permanent, delete) in [(true, true), (false, true), (true, false)] {
        let t = tmp();
        one_try();
        put(&t.c("s\\a"), vec![1; 5000]);
        put(&t.c("inny"), "x");
        let seen = Arc::new(Mutex::new(vec![]));
        let s2 = seen.clone();
        on_hook(move |s| s2.lock().unwrap().push(s.to_string()));
        let gone = if delete { "s" } else { "inny" };
        // z Koszem wystarczy plan bez wykonania usuwania: „inny” zajmuje jego miejsce
        let ops = vec![op(Copy, &t.c("s\\a"), &t.d("a")), op(Delete, &t.c(gone), "")];
        let e = Exec::default();
        if !permanent {
            e.hold.lock().unwrap().push((1, Why::Held, "test".into()))
        }
        let r = execute(&plan(ops), Opts { hash: true, permanent }, &e);
        unhook();
        assert_eq!((r.done, there(&t.d("a"))), (1 + permanent as usize, true), "{:?}", r.failed);
        let v = seen.lock().unwrap();
        let full = v.iter().position(|s| s == "pełny zapis");
        assert_eq!(full.is_some(), permanent && delete, "{v:?}");
        assert!(full < v.iter().position(|s| s == "przed zmianą nazwy"))
    }
}
