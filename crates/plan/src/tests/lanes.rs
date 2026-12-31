use super::*;
use std::time::Duration;

pub(super) fn small(t: &T, d: &str, n: usize) {
    for i in 0..n {
        put(&t.c(&format!("{d}\\RACK-{i:03}")), format!("{d}{i}"))
    }
}
/// Kopie, przeniesienia i Kosz naraz: jeden wpis, a cofnięcie oddaje układ sprzed planu.
#[test]
fn undo_after_lanes() {
    let t = tmp();
    let n = 12;
    for i in 0..n {
        small(&t, &format!("hall\\srv-{i}"), 4);
        small(&t, &format!("old-{i}"), 3);
        small(&t, &format!("log-{i}"), 3);
    }
    let mut ops: Vec<Op> =
        (0..n).map(|i| op(Move, &t.c(&format!("hall\\srv-{i}")), &t.d(&format!("nowy\\srv-{i}")))).collect();
    ops.extend((0..n).map(|i| op(Copy, &t.c(&format!("log-{i}")), &t.d(&format!("kopia\\log-{i}")))));
    ops.extend((0..n).map(|i| op(Delete, &t.c(&format!("old-{i}")), "")));
    ops.push(op(Rename, &t.c("hall"), &t.c("hall-b")));
    let e = Exec::default();
    let r = execute(&plan(ops.clone()), Opts { hash: true, permanent: false }, &e);
    assert_eq!((r.done, r.failed.len()), (ops.len(), 0), "{:?}", r.failed);
    assert_eq!(e.done.load(Relaxed), e.total.load(Relaxed));
    assert!(e.lanes.lock().unwrap().is_empty() && e.now().done == e.done.load(Relaxed));
    let h = history().into_iter().find(|h| matches!(&h.undo, Undo::Steps(v) if v.len() == 2 * n + 1)).unwrap();
    undo(h.id).unwrap();
    for i in 0..n {
        for k in 0..4 {
            assert_eq!(get(&t.c(&format!("hall\\srv-{i}\\RACK-{k:03}"))), format!("hall\\srv-{i}{k}"))
        }
        assert_eq!(get(&t.c(&format!("old-{i}\\RACK-002"))), format!("old-{i}2"));
    }
    assert!(!there(&t.c("hall-b")));
}
/// Naraz biegną naprawdę co najmniej dwie operacje, a zależna nie rusza przed swoją poprzedniczką.
#[test]
fn lanes_overlap_but_respect_order() {
    let t = tmp();
    for i in 0..6 {
        small(&t, &format!("s{i}"), 20)
    }
    let e = Arc::new(Exec::default());
    let (e2, max) = (e.clone(), Arc::new(AtomicU32::new(0)));
    let m = max.clone();
    on_hook(move |_| {
        let st = e2.status.lock().unwrap();
        m.fetch_max(st.iter().filter(|s| **s == Status::Running).count() as u32, Relaxed);
        // 6: usunięcie całości po wszystkich kopiach
        assert!(st[6] == Status::Waiting || st[..6].iter().all(|s| *s == Status::Done));
    });
    let mut ops: Vec<Op> = (0..6).map(|i| op(Copy, &t.c(&format!("s{i}")), &t.d(&format!("k\\s{i}")))).collect();
    ops.push(op(Delete, &t.0, ""));
    let r = execute(&plan(ops), H, &e);
    unhook();
    fs::create_dir_all(&t.0).unwrap();
    assert_eq!((r.done, r.failed.len()), (7, 0), "{:?}", r.failed);
    assert!(max.load(Relaxed) >= 2, "{max:?}");
}
/// Stop w środku: każda przerwana ma cały oryginał, nic nie zostaje w połowie.
#[test]
fn stop_in_the_middle() {
    let t = tmp();
    for i in 0..8 {
        small(&t, &format!("s{i}"), 10)
    }
    let e = Arc::new(Exec::default());
    let (e2, mut n) = (e.clone(), 0);
    on_hook(move |s| {
        n += (s == "plik") as u32;
        if n == 25 {
            e2.stop.store(true, Relaxed)
        }
    });
    let r =
        execute(&plan((0..8).map(|i| op(Copy, &t.c(&format!("s{i}")), &t.d(&format!("nad\\s{i}")))).collect()), H, &e);
    unhook();
    let st = e.status.lock().unwrap().clone();
    assert!(
        r.done < 8 && r.failed.is_empty() && st.iter().all(|s| matches!(s, Status::Done | Status::Skipped)),
        "{st:?}"
    );
    for (i, s) in st.iter().enumerate() {
        assert_eq!(there(&t.d(&format!("nad\\s{i}"))), *s == Status::Done);
        assert_eq!(fs::read_dir(t.c(&format!("s{i}"))).unwrap().count(), 10)
    }
    if r.done > 0 {
        no_junk(&t.d("nad"))
    } else {
        assert!(!there(&t.d("nad")))
    }
}
/// Blokada, która minie, nie psuje planu; to, co zależy od odłożonej, czeka na nią.
#[test]
fn busy_file_is_retried_at_the_end() {
    let t = tmp();
    for f in ["a\\keep\\1", "a\\2", "x\\1", "y\\1"] {
        put(&t.c(f), f)
    }
    let h = Arc::new(Mutex::new(Some(hold(&t.c("a\\keep\\1")))));
    let (h2, e) = (h.clone(), Arc::new(Exec::default()));
    let e2 = e.clone();
    on_hook(move |_| {
        // puszcza dopiero, gdy ratunek raz się nie udał
        if e2.log.lock().unwrap().iter().any(|l| l.1.contains("jeszcze raz na końcu")) {
            h2.lock().unwrap().take();
        }
    });
    let ops = vec![
        op(Delete, &t.c("a"), ""),
        op(Move, &t.c("a\\keep"), &t.d("keep")),
        op(Copy, &t.c("x"), &t.d("x")),
        op(Copy, &t.c("y"), &t.d("y")),
    ];
    let r = execute(&plan(ops), H, &e);
    unhook();
    assert_eq!((r.done, r.failed.len()), (4, 0), "{:?}", r.failed);
    assert!(get(&t.d("keep\\1")) == "a\\keep\\1" && !there(&t.c("a")));
}
/// Nieudana poprzedniczka zatrzymuje tylko to, co od niej zależy.
#[test]
fn failed_dependency_stops_only_dependents() {
    let t = tmp();
    for f in ["a\\keep\\1", "a\\2", "x\\1", "z\\1"] {
        put(&t.c(f), f)
    }
    let l = hold(&t.c("a\\keep\\1"));
    let (r, e) = go(vec![
        op(Delete, &t.c("a"), ""),
        op(Move, &t.c("a\\keep"), &t.d("keep")),
        op(Copy, &t.c("x"), &t.d("x")),
        op(Delete, &t.c("z"), ""),
    ]);
    drop(l);
    assert_eq!((r.done, r.failed.len()), (2, 2), "{:?}", r.failed);
    assert!(there(&t.c("a\\2")) && there(&t.d("x\\1")) && !there(&t.c("z")));
    assert!(matches!(
        e.status.lock().unwrap()[..],
        [Status::Failed(Why::Held, _), Status::Failed(Why::Locked, _), Status::Done, Status::Done]
    ));
}
/// Kilka torów tworzy naraz ten sam brakujący folder, a część z nich się nie udaje.
#[test]
fn shared_new_parent() {
    for round in 0..5 {
        let t = tmp();
        for i in 0..8 {
            small(&t, &format!("s{i}"), 1)
        }
        let locks: Vec<_> = (0..4).map(|i| hold(&t.c(&format!("s{}\\RACK-000", i * 2)))).collect();
        let e = Exec::default();
        // blokada odczytu przerywa kopię po utworzeniu folderów
        let ops = (0..8)
            .map(|i| op(if i % 2 == 0 { Rename } else { Copy }, &t.c(&format!("s{i}")), &t.d(&format!("n\\m\\s{i}"))))
            .collect();
        let r = execute(&plan(ops), H, &e);
        drop(locks);
        assert_eq!((r.done, r.failed.len()), (4, 4), "{round}: {:?}", r.failed);
        let r = go((0..4).map(|i| op(Copy, &t.c(&format!("s{i}")), &t.d(&format!("q\\{i}\\s")))).collect()).0;
        assert_eq!(r.done, 4, "{:?}", r.failed);
        std::thread::sleep(Duration::from_millis(1));
    }
}
/// Skończone przeniesienie jest w historii, choć obok długo trwa kopia.
#[test]
fn history_saved_beside_long_copy() {
    let t = tmp();
    put(&t.c("duzy"), vec![1u8; 8 << 20]);
    for i in 0..3 {
        put(&t.c(&format!("a{i}")), "x")
    }
    let (seen, last) = (Arc::new(Mutex::new(false)), t.c("a2"));
    let s = seen.clone();
    when("skopiowane", move || {
        std::thread::sleep(Duration::from_millis(1600));
        *s.lock().unwrap() = history().iter().any(|h| back(h, &last))
    });
    let mut ops: Vec<Op> = (0..3).map(|i| op(Rename, &t.c(&format!("a{i}")), &t.c(&format!("b{i}")))).collect();
    ops.push(op(Copy, &t.c("duzy"), &t.d("duzy")));
    let (r, _) = go(ops);
    unhook();
    assert!(r.done == 4 && *seen.lock().unwrap());
}
