use super::*;

#[test]
fn validate_finds_problems() {
    let t = tmp();
    for f in ["a\\1", "b\\1", "c\\1", "e\\1", "e\\y\\1", "plik"] {
        put(&t.c(f), "x")
    }
    let e = |ops: Vec<Op>| errors(&plan(ops)).join(",");
    assert_eq!(e(vec![op(Move, &t.c("brak"), &t.d("x"))]), "Nie ma źródła");
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c("b"))]), "Cel już istnieje");
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c("a\\w"))]), "Cel leży w przenoszonym folderze");
    assert_eq!(
        e(vec![op(Move, &t.c("a"), &t.c("n")), op(Copy, &t.c("b"), &t.c("N"))]),
        "Ten sam cel dwa razy,Ten sam cel dwa razy"
    );
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c("a"))]), "");
    assert_eq!(
        e(vec![op(Delete, &t.c("a"), ""), op(Move, &t.c("A"), &t.c("z"))]),
        "Dwie operacje na tym samym elemencie,Dwie operacje na tym samym elemencie"
    );
    let both = "Cel leży w usuwanym folderze,Cel leży w usuwanym folderze";
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c("b\\a")), op(Delete, &t.c("b"), "")]), both);
    assert_eq!(
        e(vec![op(Move, &t.c("a"), &t.c("b")), op(Move, &t.c("b"), &t.c("a"))]),
        "Operacje zależą od siebie nawzajem,Operacje zależą od siebie nawzajem"
    );
    assert_eq!(e(vec![op(Move, &t.c("e"), &t.c("f")), op(Move, &t.c("a"), &t.c("f\\y"))]), "Cel już istnieje");
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c("x|y"))]), "Nieprawidłowa ścieżka");
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c(&"d".repeat(256)))]), "Nieprawidłowa ścieżka");
    assert_eq!(e(vec![op(Move, &t.c("a"), "Q:\\a")]), "Nie ma dysku docelowego");
    assert_eq!(
        e(vec![op(Delete, "C:\\Windows\\notepad.exe", ""), op(Move, &t.c("a"), "C:\\Program Files\\a")]),
        "Miejsce chronione,Miejsce chronione"
    );
    // poprawne: łańcuch, zamiana miejsc po kolei, zmiana wielkości liter
    assert_eq!(
        e(vec![
            op(Move, &t.c("a"), &t.c("b")),
            op(Move, &t.c("b"), &t.c("n")),
            op(Rename, &t.c("c"), &t.c("C")),
            op(Move, &t.c("e"), &t.c("f")),
            op(Move, &t.c("e\\y"), &t.c("f\\y2"))
        ]),
        ""
    );
    // cel w źródle przez dowiązanie
    junction(&t.c("skrót"), &t.c("a"));
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c("skrót\\w"))]), "Cel leży w przenoszonym folderze");
    assert_eq!(e(vec![op(Move, &t.c("b"), &t.c("skrót\\w")), op(Delete, &t.c("a"), "")]), both);
}
/// Gdy nie wiadomo, o którą operację chodziło, nie rusza żadna: jedną z nich jest usunięcie.
#[test]
fn unclear_pairs_run_neither() {
    let t = tmp();
    for f in ["a\\1", "b\\1"] {
        put(&t.c(f), f)
    }
    let twice = vec![op(Delete, &t.c("a"), ""), op(Move, &t.c("a"), &t.c("a2"))];
    let into = vec![op(Delete, &t.c("a"), ""), op(Move, &t.c("b"), &t.c("a\\b"))];
    for mut ops in [twice, into] {
        for _ in 0..2 {
            let (r, _) = go(ops.clone());
            assert_eq!((r.done, r.failed.len()), (0, 2), "{ops:?}: {:?}", r.failed);
            assert!(there(&t.c("a\\1")) && there(&t.c("b\\1")));
            ops.reverse()
        }
    }
}
#[test]
fn repository_without_a_remote_is_reported() {
    let t = tmp();
    put(&t.c("r\\.git\\config"), "[core]\n");
    put(&t.c("ok\\.git\\config"), "[remote \"origin\"]\n");
    put(&t.c("wt\\.git"), "gitdir: ../r/.git/worktrees/wt\n");
    put(&t.c("r\\.git\\worktrees\\wt\\commondir"), "../..\n");
    let v = plan(["r", "ok", "wt"].iter().map(|p| op(Delete, &t.c(p), "")).collect()).validate(&[]);
    assert_eq!(
        v.iter().filter(|i| i.title == "Repozytorium bez kopii w sieci").map(|i| i.op.unwrap()).collect::<Vec<_>>(),
        [0, 2],
        "{v:?}"
    );
}
#[test]
#[cfg_attr(not(far), ignore = "needs PIXTREE_TEST_FAR")]
fn space_and_slow_disk_are_reported() {
    let (t, f) = (tmp(), far().unwrap());
    put(&t.c("r\\dane"), "x");
    // drzewo udaje ogromny folder
    let mut b = Builder::new(4);
    let r = b.push(0, "r", 0, 0, 0, DIR);
    b.push(r, "dane", 1 << 50, 1 << 50, 0, 0);
    b.push(r, ".git", 0, 0, 0, DIR);
    let tree = b.finish(&t.0);
    let all = plan(vec![op(Move, &t.c("r"), &t.d("r"))]).validate(&[&tree]);
    let has = |s: &str| all.iter().any(|i| i.title.contains(s));
    assert!(has(&format!("Za mało miejsca na {}", &f[..2])), "{all:?}");
    // te dwa zależą od tego, jaki dysk wskazano
    assert!(!sys::disk_kind(&f[..3]).0 || has("dysku zewnętrznym") && has("wolniejszy dysk"), "{all:?}")
}
#[test]
fn unreadable_paths_are_caught() {
    let mut p = plan(vec![op(Move, "C:\\a", "D:\\a"), op(Delete, "C:\\b", "")]);
    assert_eq!(p.check_paths(), Ok(()));
    p.ops[0].dst = "D:\\aux".into();
    assert!(p.check_paths().is_err() && Plan::parse(&p.to_text(), Path::new("C:\\")).is_err());
}
