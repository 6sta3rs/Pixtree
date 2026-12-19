use super::{query::glob, *};
use crate::Cat;
use px_core::{Builder, Tree, DIR, LINK, ROOT};
fn tree() -> Tree {
    let mut b = Builder::new(16);
    let w = b.push(ROOT, "Web", 0, 0, 0, DIR);
    let nm = b.push(w, "node_modules", 0, 0, 0, DIR);
    let inner = b.push(nm, "node_modules", 0, 0, 0, DIR);
    b.push(inner, "a.JS", 100, 100, 0, 0);
    b.push(w, "my-node_modules.txt", 7, 7, 0, 0);
    b.push(w, "Żółć Łąka.MP4", 3 << 30, 0, 0, 0);
    b.push(w, "klip.mp4", 5 << 20, 0, 0, 0);
    let old = b.push(ROOT, "stare", 0, 0, 0, DIR);
    b.push(old, "x.mp4", 9 << 30, 0, 0, 0);
    let l = b.push(ROOT, "Link", 0, 0, 0, DIR | LINK);
    b.push(l, "nie-wchodz.mp4", 4 << 30, 0, 0, 0);
    let mut t = b.finish("C:\\");
    t.remove(old);
    t
}
fn s(t: &Tree, q: &str) -> Vec<String> {
    search(t, q).unwrap().into_iter().map(|i| t.path(i)[3..].to_string()).collect()
}
#[test]
fn queries() {
    let t = tree();
    let none: [&str; 0] = [];
    assert_eq!(s(&t, "NODE_modules"), ["Web\\node_modules"]);
    assert_eq!(s(&t, "file:node_modules"), ["Web\\my-node_modules.txt"]);
    assert_eq!(s(&t, "node_modules >1GB"), none);
    assert_eq!(s(&t, "node_mod"), ["Web\\node_modules", "Web\\my-node_modules.txt"]);
    assert_eq!(s(&t, "ŁĄKA"), ["Web\\Żółć Łąka.MP4"]);
    assert_eq!(s(&t, "*.mp4"), ["Web\\Żółć Łąka.MP4", "Web\\klip.mp4"]);
    assert_eq!(s(&t, "ż??ć* > 1,5 GB"), ["Web\\Żółć Łąka.MP4"]);
    assert_eq!(s(&t, "ż??ć > 1,5 GB"), none);
    assert_eq!(s(&t, "ż?ł* > 1,5 GB"), ["Web\\Żółć Łąka.MP4"]);
    assert_eq!(s(&t, "ext:.mp4,js <10MB"), ["Web\\klip.mp4", "Web\\node_modules\\node_modules\\a.JS"]);
    assert_eq!(s(&t, ">=5MB"), ["Web\\Żółć Łąka.MP4", "Web\\klip.mp4"]);
    assert_eq!(s(&t, "dir: >1GB"), ["Link", "Web"]);
    assert_eq!(s(&t, "stare"), none);
    assert_eq!(s(&t, "  "), none);
    for q in [">", ">abc", "<0", "ext:", "size:1", "dir: file:", "C:\\Web", "a/b", "dir: ext:zip", ">1.2.3GB"] {
        assert!(search(&t, q).is_err(), "{q}")
    }
}
#[test]
fn globs() {
    assert!(
        glob("*", "")
            && glob("a*b*c", "axxbyyc")
            && glob("*.tar.*", "x.tar.tar.gz")
            && glob("?", "ż")
            && glob("*?ż", "aaż")
    );
    assert!(!glob("a*b", "abc") && !glob("??", "ż") && !glob("", "a"));
}
#[test]
fn types_largest_category() {
    let t = tree();
    let r = types(&t, ROOT);
    assert_eq!(r.iter().map(|x| (x.ext.as_str(), x.files)).collect::<Vec<_>>(), [("mp4", 2), ("js", 1), ("txt", 1)]);
    assert_eq!((r[0].cat, r[0].size), (Cat::Video, (3 << 30) + (5 << 20)));
    let l: Vec<_> = largest(&t, ROOT, 2).into_iter().map(|i| t.name(i)).collect();
    assert_eq!(l, ["Żółć Łąka.MP4", "klip.mp4"]);
    assert_eq!((largest(&t, ROOT, usize::MAX).len(), largest(&t, ROOT, 0).len()), (4, 0));
    for (n, c) in [
        ("a.MP4", Cat::Video),
        ("x.ts", Cat::Code),
        ("pagefile.sys", Cat::System),
        ("a.node", Cat::App),
        ("d.vhdx", Cat::Data),
        (".zip", Cat::Other),
        ("a", Cat::Other),
        ("a.żż", Cat::Other),
        ("a.Rar", Cat::Archive),
    ] {
        assert_eq!(category(n), c, "{n}")
    }
    let all: Vec<_> = CATS.iter().flat_map(|c| c.1.split(' ')).collect();
    assert_eq!(
        all.len(),
        all.iter().collect::<std::collections::HashSet<_>>().len(),
        "rozszerzenie w dwóch kategoriach"
    );
}
