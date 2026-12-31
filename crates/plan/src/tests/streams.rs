//! Strumienie folderów zmieniane w trakcie kopiowania i przenoszenia.
use super::*;

/// Zapis strumienia nie zmienia daty folderu, więc trzeba porównać same strumienie, także te o tym samym rozmiarze.
fn stream_changes(kind: Kind, at: &'static str) {
    for what in ["nowy", "inny", "rośnie", "znika"] {
        // do tego miejsca dochodzi tylko folder, który już ma strumień
        if (what, at) == ("nowy", "strumienie") {
            continue;
        }
        let t = tmp();
        one_try();
        put(&t.c("s\\d\\b"), "b");
        let f = t.c("s\\d:x");
        if what != "nowy" {
            fs::write(&f, "111").unwrap()
        }
        let d = vp(&t.c("s\\d"));
        sys::set_attrs(&d, 1).unwrap(); // tylko do odczytu, jak foldery z własną ikoną
        when(at, move || {
            sys::set_attrs(&d, 0).unwrap();
            match what {
                "znika" => fs::remove_file(f).unwrap(),
                "rośnie" => fs::write(f, "11122").unwrap(),
                _ => fs::write(f, "222").unwrap(),
            }
            sys::set_attrs(&d, 1).unwrap()
        });
        let (r, _) = go(vec![op(kind, &t.c("s"), &t.d("s"))]);
        unhook();
        assert_eq!(r.done, 1, "{at} {what}: {:?}", r.failed);
        let want = [("znika", None), ("rośnie", Some("11122"))].into_iter().find(|x| x.0 == what);
        assert_eq!(fs::read_to_string(t.d("s\\d:x")).ok().as_deref(), want.map_or(Some("222"), |x| x.1), "{at} {what}");
        assert!(get(&t.d("s\\d\\b")) == "b" && there(&t.c("s")) == (kind == Copy));
        assert_eq!(fs::metadata(t.d("s\\d")).unwrap().file_attributes() & 1, 1);
        for x in [t.c("s\\d"), t.d("s\\d")] {
            let _ = sys::set_attrs(&vp(&x), 0);
        }
        no_junk(&t.0);
        no_junk(&t.1)
    }
}
#[test]
fn folder_streams_follow_the_original() {
    stream_changes(Copy, "skopiowane");
    stream_changes(Copy, "strumienie")
}
#[test]
#[cfg_attr(not(far), ignore = "needs PIXTREE_TEST_FAR")]
fn folder_streams_written_during_a_move_are_not_lost() {
    for at in ["skopiowane", "przed zmianą nazwy", "kopia na miejscu"] {
        stream_changes(Move, at)
    }
}
/// Folder, który znika, kiedy kopiujemy jego strumienie, znika też z kopii i niczego nie przerywa.
#[test]
fn folder_that_vanishes_with_its_streams_is_a_change() {
    let t = tmp();
    one_try();
    put(&t.c("s\\a"), "a");
    put(&t.c("s\\d\\b"), "b");
    fs::write(t.c("s\\d:x"), "1").unwrap();
    let d = t.c("s\\d");
    when("strumienie", move || fs::remove_dir_all(d).unwrap());
    let (r, _) = go(vec![op(Copy, &t.c("s"), &t.d("s"))]);
    unhook();
    assert_eq!((r.done, get(&t.d("s\\a")), there(&t.d("s\\d"))), (1, "a".into(), false), "{:?}", r.failed);
    no_junk(&t.1)
}
/// Strumień, który rośnie bez przerwy, to zmieniony oryginał, a nie wina dysku docelowego.
fn endless(kind: Kind, at: &'static [&'static str]) {
    let t = tmp();
    one_try();
    put(&t.c("s\\a"), "a");
    fs::write(t.c("s:x"), "1").unwrap();
    let (f, mut n) = (t.c("s:x"), 1);
    on_hook(move |s| {
        if at.contains(&s) {
            n += 1;
            fs::write(&f, "1".repeat(n)).unwrap()
        }
    });
    let (r, e) = go(vec![op(kind, &t.c("s"), &t.d("s"))]);
    unhook();
    assert!(fails(&r).contains("zmienił się") && !there(&t.d("s")), "{r:?}");
    assert!(matches!(e.status.lock().unwrap()[0], Status::Failed(Why::Changed, _)));
    assert_eq!((get(&t.c("s\\a")), get(&t.c("s:x"))), ("a".into(), "1".repeat(1 + 4 * at.len())));
    no_junk(&t.0);
    no_junk(&t.1)
}
#[test]
fn growing_stream_is_a_changed_original() {
    endless(Copy, &["skopiowane", "strumienie"])
}
#[test]
#[cfg_attr(not(far), ignore = "needs PIXTREE_TEST_FAR")]
fn growing_stream_gives_the_original_back() {
    endless(Move, &["kopia na miejscu"])
}
