use super::*;

#[test]
fn add_remove_state() {
    let mut p = Plan::default();
    for o in [
        op(Move, "C:\\A", "D:\\B"),
        op(Move, "C:\\A\\1", "C:\\A\\2"),
        op(NewDir, "C:\\A\\n", ""),
        op(Rename, "C:\\a\\Ż", "D:\\B\\ź"),
        op(Delete, "C:\\A\\nm", ""),
        op(Copy, "C:\\Q", "D:\\Q"),
        op(Move, "C:\\x", "C:\\A\\wew"),
    ] {
        p.add(o).unwrap()
    }
    let ix = p.index();
    for (q, want) in [
        ("C:\\A\\plik", "D:\\B\\plik"),
        ("c:\\a", "D:\\B"),
        ("C:\\A\\ż\\1", "D:\\B\\ź\\1"),
        ("C:\\Q\\1", "D:\\Q\\1"),
        ("C:\\x\\1", "D:\\B\\wew\\1"),
    ] {
        let s = p.state(q);
        assert_eq!(s, ix.state(q));
        let (State::Move(t, _) | State::Rename(t, _) | State::Copy(t, _)) = s else { panic!("{q}: {s:?}") };
        assert_eq!(t, want);
    }
    assert!(matches!(p.state("C:\\A\\NM\\1"), State::Delete(_)));
    for q in ["C:\\Ab", "C:\\", "C:", "", "D:\\B"] {
        assert_eq!((p.state(q), ix.state(q)), (State::None, State::None))
    }
    p.add(op(Move, "C:\\a", "D:\\C")).unwrap();
    assert_eq!(p.ops.iter().filter(|o| o.src.eq_ignore_ascii_case("C:\\A")).count(), 1);
    p.add(op(Delete, "C:/A/", "")).unwrap();
    assert_eq!(p.ops.iter().map(|o| o.src.as_str()).collect::<Vec<_>>(), ["C:\\a\\Ż", "C:\\Q", "C:\\x", "C:\\A"]);
    p.add(op(Delete, "C:\\A\\b", "")).unwrap();
    assert_eq!(p.ops.len(), 4);
    assert!(
        p.add(op(Move, "C:\\k", "C:\\K\\w")).is_err()
            && p.add(op(Move, "C:\\k", "C:\\k")).is_err()
            && p.add(op(Move, "k", "C:\\k")).is_err()
            && p.add(op(NewDir, "C:\\A\\n", "")).is_err()
    );
    p.remove("c:\\a\\");
    assert_eq!(p.ops.len(), 3);
    // błąd w środku paczki niczego nie zmienia
    let old = p.clone();
    assert!(p.add_many(vec![op(Delete, "C:\\A", ""), op(NewDir, "C:\\A\\n", "")]).is_err() && p == old);
}
#[test]
fn add_many_is_fast() {
    let mut p = Plan::default();
    let t = std::time::Instant::now();
    p.add_many(
        (0..10_000).map(|i| op(Delete, &format!("C:\\Users\\ktos\\Projekty\\{}\\numer {i}", i % 100), "")).collect(),
    )
    .unwrap();
    assert_eq!(p.ops.len(), 10_000);
    p.add(op(Delete, "C:\\Users\\ktos\\Projekty", "")).unwrap();
    assert_eq!(p.ops.len(), 1);
    eprintln!("10 tys. usunięć: {:?}", t.elapsed());
    assert!(t.elapsed().as_secs_f32() < 1.0);
}
#[test]
fn state_is_fast() {
    let p = plan(
        (0..300).map(|i| op(Move, &format!("C:\\Users\\ktos\\Projekty\\numer {i}"), &format!("D:\\P\\{i}"))).collect(),
    );
    let q: Vec<String> =
        (0..30_000).map(|i| format!("C:\\Users\\ktos\\Projekty\\numer {}\\src\\plik{i}.rs", i % 900)).collect();
    let t = std::time::Instant::now();
    assert_eq!(q.iter().filter(|x| p.state(x) != State::None).count(), 10_200);
    let a = t.elapsed();
    let ix = p.index();
    let t = std::time::Instant::now();
    assert_eq!(q.iter().filter(|x| ix.state(x) != State::None).count(), 10_200);
    eprintln!("30 tys. ścieżek, 300 operacji: state {a:?}, index {:?}", t.elapsed());
}
