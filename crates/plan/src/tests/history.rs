use super::*;

#[test]
fn history_saved_before_copy() {
    let t = tmp();
    for f in ["a", "b", "k"] {
        put(&t.c(f), "x")
    }
    let (seen, b) = (Arc::new(Mutex::new(false)), t.c("b"));
    let s = seen.clone();
    when("plik", move || {
        *s.lock().unwrap() =
            history().iter().any(|h| matches!(&h.undo, Undo::MoveBack(v) if v.iter().any(|x| x.1 == b)))
    });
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
