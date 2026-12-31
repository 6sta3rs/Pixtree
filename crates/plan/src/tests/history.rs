use super::*;

#[test]
fn history_saved_before_copy() {
    let t = tmp();
    for f in ["a", "b", "k"] {
        put(&t.c(f), "x")
    }
    let (seen, b) = (Arc::new(Mutex::new(false)), t.c("b"));
    let s = seen.clone();
    when("plik", move || *s.lock().unwrap() = history().iter().any(|h| back(h, &b)));
    let (r, _) =
        go(vec![op(Move, &t.c("a"), &t.c("a2")), op(Move, &t.c("b"), &t.c("b2")), op(Copy, &t.c("k"), &t.c("k2"))]);
    HOOK.with(|h| *h.borrow_mut() = None);
    assert!(r.done == 3 && *seen.lock().unwrap());
}
#[test]
fn undo_waits_its_turn() {
    let t = tmp();
    for f in ["a", "b"] {
        put(&t.c(f), "x")
    }
    go(vec![op(Move, &t.c("a"), &t.c("a2"))]);
    let id = entry(&t.c("a")).id;
    let got = Arc::new(Mutex::new(vec![]));
    let g = got.clone();
    when("operacja", move || g.lock().unwrap().push(undo(id).unwrap_err()));
    go(vec![op(Move, &t.c("b"), &t.c("b2"))]);
    let g = got.clone();
    when("cofanie", move || g.lock().unwrap().push(undo(id).unwrap_err()));
    undo(id).unwrap();
    HOOK.with(|h| *h.borrow_mut() = None);
    assert_eq!(*got.lock().unwrap(), ["Najpierw poczekaj na koniec planu", "Ten wpis jest już cofany"]);
    assert!(there(&t.c("a")) && there(&t.c("b2")));
}

#[test]
fn history_survives_damage() {
    let t = tmp();
    put(&t.c("h1"), "1");
    assert_eq!(go(vec![op(Rename, &t.c("h1"), &t.c("H1"))]).0.done, 1);
    let a = entry(&t.c("h1"));
    use std::io::Write;
    fs::File::options()
        .append(true)
        .open(px_core::data_dir().join("history.jsonl"))
        .unwrap()
        .write_all(b"{\"id\":1,\"when\":\xff\xfe urwane")
        .unwrap();
    put(&t.c("h2"), "1");
    delete_forever(&[t.c("h2")], "Agent: X").ok();
    let b = entry(&t.c("h2"));
    assert!(
        entry(&t.c("h1")).id == a.id
            && b.id > a.id
            && b.who == "Agent: X"
            && b.freed == 1
            && b.undo == Undo::Impossible
    );
    assert!(undo(b.id).is_err() && undo(5).is_err());
    let h = history();
    assert!(h.windows(2).all(|w| w[0].id > w[1].id));
}
#[test]
fn verbs_reject_bad_paths() {
    for f in [open, show_in_explorer, open_terminal, properties] {
        assert!(f("C:\\nie ma takiego & calc").is_err() && f("calc").is_err())
    }
    assert_eq!(run::measure("C:\\nie ma takiego"), (0, 0));
}
/// Brak jednego elementu nie blokuje reszty; już przywrócone ręcznie liczy się jako cofnięte.
#[test]
fn undo_skips_only_what_depends() {
    let t = tmp();
    for f in ["a", "b\\1", "c", "e"] {
        put(&t.c(f), f)
    }
    let ops = [("a", "a2"), ("b", "b2"), ("b\\1", "z\\1"), ("c", "c2"), ("e", "e2")];
    go(ops.iter().map(|(a, b)| op(Move, &t.c(a), &t.d(b))).collect());
    let id = history()[0].id;
    fs::remove_file(t.d("c2")).unwrap();
    fs::rename(t.d("e2"), t.d("obok")).unwrap();
    fs::copy(t.d("obok"), t.c("e")).unwrap();
    let e = undo(id).unwrap_err();
    assert!(e.contains("c2") && !e.contains('\n'), "{e}");
    assert!(there(&t.c("a")) && there(&t.c("b\\1")) && there(&t.c("e")));
    assert!(matches!(&history()[0].undo, Undo::Steps(v) if v.len() == 1));
    put(&t.d("c2"), "c");
    undo(id).unwrap();
    assert!(there(&t.c("c")) && undo(id).is_err());
}
/// Wpisy zapisane przez starsze wersje dalej dają się cofnąć.
#[test]
fn old_entries_still_undo() {
    let t = tmp();
    put(&t.c("nowe"), "x");
    put(&t.c("kosz"), "k");
    let b = recycle(&[t.c("kosz")], "Ty").ok().unwrap();
    let when = history().iter().find(|e| e.id == b).unwrap().when;
    let old = |id, undo| {
        crate::hist::write(&Entry { id, when, who: "Ty".into(), text: String::new(), freed: 0, undo }).unwrap();
        crate::undo(id).unwrap()
    };
    old(7, Undo::MoveBack(vec![(t.c("nowe"), t.c("stare"))]));
    old(8, Undo::Restore(vec![t.c("kosz")]));
    assert!(there(&t.c("stare")) && get(&t.c("kosz")) == "k");
}
/// Awaria w chwili usuwania oryginału: droga powrotna jest już zapisana.
#[test]
fn move_saved_before_original_goes() {
    if !sys::drive_exists('D') {
        return;
    }
    let t = tmp();
    put(&t.c("s\\1"), "x");
    let (seen, s) = (Arc::new(Mutex::new(false)), t.c("s"));
    let n = seen.clone();
    when("oryginał znika", move || *n.lock().unwrap() = history().iter().any(|h| back(h, &s)));
    let (r, _) = go(vec![op(Move, &t.c("s"), &t.d("s"))]);
    HOOK.with(|h| *h.borrow_mut() = None);
    assert!(r.done == 1 && *seen.lock().unwrap());
}
/// Raport wskazuje wpis tylko wtedy, gdy jest co cofnąć: przeniesienie, a nie kopia czy usunięcie na stałe.
#[test]
fn report_points_at_what_can_be_undone() {
    let t = tmp();
    for f in ["a", "k", "u"] {
        put(&t.c(f), f)
    }
    let copy = op(Copy, &t.c("k"), &t.c("k2"));
    let (r, _) = go(vec![copy, op(Delete, &t.c("u"), ""), op(NewDir, &t.c("n"), "")]);
    assert!(r.done == 3 && r.id.is_none(), "{r:?}");
    let (r, _) = go(vec![op(Move, &t.c("nie ma"), &t.c("x"))]);
    assert!(r.done == 0 && r.id.is_none(), "{r:?}");
    let (r, _) = go(vec![op(Copy, &t.c("k"), &t.c("k3")), op(Move, &t.c("a"), &t.c("a2"))]);
    assert_eq!(r.id, Some(entry(&t.c("a")).id));
    undo(r.id.unwrap()).unwrap();
    assert!(there(&t.c("a")) && !there(&t.c("a2")) && there(&t.c("k3")));
}
