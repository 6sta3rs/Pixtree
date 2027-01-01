use super::*;
#[test]
fn round_trip() {
    let mut b = Builder::new(4);
    let a = b.push(ROOT, "Ąę", 0, 0, 5, DIR);
    let x = b.push(a, "x", 7, 8, 9, 0);
    b.node_mut(x).rec = 1234;
    let g = b.push(a, "gone", 70, 80, 9, 0);
    let mut t = b.finish("C:\\");
    t.remove(g);
    (t.journal, t.dirs) = ((9, -5), vec![(5, ROOT), (7, a), (8, g)]);
    t.denied.push("C:\\z".into());
    (t.scanned_at, t.serial) = (77, 0xAB);
    let p = std::env::temp_dir().join(format!("pxt-{}.scan", std::process::id()));
    t.save(&p).unwrap();
    let u = Tree::load(&p).unwrap();
    assert_eq!((u.get(ROOT).size, u.get(ROOT).files, u.nodes.len(), u.scanned_at, &u.denied), (7, 1, 3, 77, &t.denied));
    assert_eq!(
        (u.serial, u.journal, u.dirs.len(), u.dirs[1].0, u.path(u.dirs[1].1)),
        (0xAB, (9, -5), 2, 7, "C:\\Ąę".into())
    );
    assert_eq!(u.get(u.find("C:\\ąę\\x").unwrap()).rec, 1234);
    std::fs::write(&p, b"PXTREE05zepsute").unwrap();
    assert!(Tree::load(&p).is_err());
    std::fs::remove_file(p).unwrap();
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pixtree-store-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
/// Drzewo z tyloma plikami po 1 B, a więc o takim rozmiarze.
fn tree(files: usize) -> Tree {
    let mut b = Builder::new(files);
    for i in 0..files {
        b.push(ROOT, &format!("plik {i}"), 1, 1, 0, 0);
    }
    b.finish("C:\\")
}
#[test]
fn older_tree_never_replaces_newer() {
    let d = dir("kolejnosc");
    let p = d.join("C.scan");
    let size = || Tree::load(&p).unwrap().get(ROOT).size;
    // po każdym usunięciu osobny wątek zapisuje swoją kopię, a wątki ruszają w dowolnej kolejności
    let mut t = tree(20_000);
    let copies: Vec<Tree> = (1..=8)
        .map(|i| {
            t.remove(i);
            t.clone()
        })
        .collect();
    std::thread::scope(|s| {
        for c in copies.iter().rev() {
            s.spawn(|| c.save(&p).unwrap());
        }
    });
    assert_eq!(size(), 20_000 - 8);
    // nowy skan wygrywa także z usunięciem, które w starym drzewie zaszło później
    let mut new = tree(5);
    new.stamp();
    new.save(&p).unwrap();
    t.remove(9);
    t.save(&p).unwrap();
    t.graft(&[], &[]).save(&p).unwrap();
    assert_eq!(size(), 5);
    new.remove(1);
    new.graft(&[], &[]).save(&p).unwrap();
    assert_eq!(size(), 4);
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn no_temporary_files_left() {
    let d = dir("tmp");
    let left = || {
        let mut v: Vec<_> =
            std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    };
    std::fs::create_dir_all(d.join("C.scan/zajęte")).unwrap(); // folder pod nazwą skanu: zmiana nazwy się nie uda
    assert!(tree(3).save(&d.join("C.scan")).is_err());
    assert_eq!(left(), ["C.scan"]);

    for n in ["C.12.tmp", "D_ŻÓŁĆ.7.tmp", "obcy.tmp", "a b.7.tmp", "C.x.tmp"] {
        std::fs::write(d.join(n), "x").unwrap()
    }
    clean(&d, 60); // świeże mogą należeć do innego procesu
    assert_eq!(left().len(), 6);
    let live = std::fs::OpenOptions::new().write(true).share_mode(0).open(d.join("C.12.tmp")).unwrap();
    clean(&d, 0);
    assert_eq!(left(), ["C.12.tmp", "C.scan", "C.x.tmp", "a b.7.tmp", "obcy.tmp"]);
    drop(live);
    clean(&d, 0);
    assert_eq!(left().len(), 4);
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn reads_previous_format() {
    let d = dir("stary");
    let p = d.join("C.scan");
    let mut t = tree(1);
    t.journal = (9, 5);
    t.save(&p).unwrap();
    // poprzedni format to ten sam plik bez numeru rekordu na końcu nagłówka każdego węzła
    let mut b = std::fs::read(&p).unwrap();
    b[7] = b'4';
    let name = b.windows(6).position(|w| w == b"plik 0").unwrap();
    b.drain(name - 4..name);
    std::fs::write(&p, b).unwrap();
    let u = Tree::load(&p).unwrap();
    assert_eq!((u.get(ROOT).size, u.get(1).rec, u.journal), (1, 0, (0, 0)));
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn old_scans_get_the_new_extension() {
    let d = dir("nazwy");
    let at = |n: &str| d.join(n);
    let size = |n: &str| Tree::load(&at(n)).unwrap().get(ROOT).size;
    let later = || std::thread::sleep(std::time::Duration::from_millis(30));
    tree(1).save(&at("C.pxt")).unwrap();
    std::fs::write(at("archiwum.pxt"), b"\x28\xb5\x2f\xfd zstd").unwrap();
    // D: skan po zmianie jest nowszy; E: starsza wersja programu zapisała jeszcze jeden
    tree(2).save(&at("D.pxt")).unwrap();
    tree(4).save(&at("E.scan")).unwrap();
    later();
    tree(3).save(&at("D.scan")).unwrap();
    tree(5).save(&at("E.pxt")).unwrap();
    rename_old(&d);
    rename_old(&d);
    assert_eq!((size("C.scan"), size("D.scan"), size("E.scan")), (1, 3, 5));
    let mut v: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name()).collect();
    v.sort();
    assert_eq!(v, ["C.scan", "D.scan", "E.scan", "archiwum.pxt"]);
    std::fs::remove_dir_all(d).unwrap();
}
