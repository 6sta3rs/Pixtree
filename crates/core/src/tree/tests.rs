use super::*;
#[test]
fn graft_adds_moved_folder() {
    let (mut c, a, _) = sample();
    let d = sample().0;
    let mut g = d.graft(
        &["C:\\A\\Pusty".into()],
        &[("C:\\a\\nowy\\A2".into(), &c, a), ("C:\\x2".into(), &c, c.find("C:\\x").unwrap())],
    );
    assert_eq!((g.get(ROOT).size, g.get(ROOT).files), (112 + 107 + 5, 6));
    assert!(g.find("C:\\A\\nowy\\A2\\Sub\\duży.bin").is_some() && g.find("C:\\A\\Pusty").is_some());
    assert_eq!(g.get(g.find("C:\\A").unwrap()).size, 214);
    c.remove(a);
    g = c.graft(&[], &[]);
    assert_eq!(g.get(ROOT).size, 5);
}
fn sample() -> (Tree, Id, Id) {
    let mut b = Builder::new(8);
    let f = b.push(99, "duży.bin", 100, 128, 1, 0); // rodzic ustawiony później
    let a = b.push(ROOT, "A", 0, 0, 0, DIR);
    let s = b.push(a, "Sub", 0, 0, 0, DIR);
    b.set_parent(f, s);
    b.push(a, "mały", 7, 8, 1, 0);
    b.push(ROOT, "x", 5, 8, 1, 0);
    (b.finish("C:\\"), a, f)
}
#[test]
fn sums_paths_remove() {
    let (mut t, a, f) = sample();
    assert_eq!((t.get(ROOT).size, t.get(ROOT).files, t.get(a).size), (112, 3, 107));
    assert_eq!(t.path(f), "C:\\A\\Sub\\duży.bin");
    assert_eq!(t.find("c:/a/SUB/DUŻY.bin"), Some(f));
    assert_eq!(t.find("C:\\"), Some(ROOT));
    assert_eq!(t.kids(ROOT)[0], a);
    t.remove(f);
    assert_eq!((t.get(ROOT).size, t.get(a).files), (12, 1));
    assert_eq!(t.find("C:\\A\\Sub\\duży.bin"), None);
    t.remove(a);
    assert_eq!(t.get(ROOT).size, 5);
    t.restore(a);
    t.restore(f);
    assert_eq!((t.get(ROOT).size, t.get(ROOT).files), (112, 3));
}
#[test]
fn loop_in_data_does_not_hang() {
    let mut b = Builder::new(2);
    let x = b.push(2, "x", 1, 1, 0, DIR);
    b.push(x, "y", 1, 1, 0, DIR);
    assert_eq!(b.finish("C:\\").get(ROOT).size, 0);
}
