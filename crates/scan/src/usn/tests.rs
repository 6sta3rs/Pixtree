use super::*;
use crate::{scan, Mode};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
fn list(t: &Tree) -> Vec<(String, u64, u64)> {
    let mut v = vec![];
    t.walk(ROOT, &mut |i, n| {
        v.push((t.path(i), n.size, n.alloc));
        true
    });
    v.sort();
    v
}
#[test]
fn refresh_equals_full_scan() {
    let dir = std::env::temp_dir().join(format!("pixtree-usn-{}", std::process::id()));
    for i in 0..5 {
        fs::create_dir_all(dir.join(format!("a{i}/b"))).unwrap();
        fs::write(dir.join(format!("a{i}/b/plik")), vec![1; 9000]).unwrap()
    }
    fs::hard_link(dir.join("a1/b/plik"), dir.join("a1/b/link")).unwrap();
    let root = dir.to_str().unwrap();
    let t = scan(root, Mode::Normal, &Progress::default()).unwrap();
    if t.journal.0 == 0 {
        fs::remove_dir_all(&dir).unwrap();
        return eprintln!("brak dziennika na tym dysku");
    }
    let same = update(&t, &Progress::default()).unwrap().unwrap();
    assert_eq!(list(&same), list(&t));
    fs::write(dir.join("a0/nowy ą.bin"), vec![1; 50_000]).unwrap();
    fs::write(dir.join("a1/b/obok"), vec![1; 7000]).unwrap(); // folder z twardym linkiem czytany od nowa
    fs::remove_file(dir.join("a2/b/plik")).unwrap();
    fs::rename(dir.join("a3/b"), dir.join("a4/przeniesiony")).unwrap();
    fs::create_dir_all(dir.join("nowy/gleboko")).unwrap();
    fs::write(dir.join("nowy/gleboko/x"), vec![1; 20_000]).unwrap();
    fs::remove_dir_all(dir.join("a2")).unwrap();
    let u = update(&same, &Progress::default()).unwrap().unwrap();
    let full = scan(root, Mode::Normal, &Progress::default()).unwrap();
    assert_eq!(list(&u), list(&full));
    assert!(u.find(&format!("{root}\\a4\\przeniesiony\\plik")).is_some() && u.find(&format!("{root}\\a2")).is_none());
    // drugie odświeżenie na odświeżonym drzewie
    fs::write(dir.join("a4/przeniesiony/jeszcze"), vec![1; 30_000]).unwrap();
    let w = update(&u, &Progress::default()).unwrap().unwrap();
    assert_eq!(list(&w), list(&scan(root, Mode::Normal, &Progress::default()).unwrap()));
    // ta sama nazwa, inny folder: zamiana dwóch folderów miejscami i nowy w miejscu starego
    fs::rename(dir.join("a0"), dir.join("t")).unwrap();
    fs::rename(dir.join("a1"), dir.join("a0")).unwrap();
    fs::rename(dir.join("t"), dir.join("a1")).unwrap();
    fs::write(dir.join("nowy/tuz przed"), vec![1; 15_000]).unwrap();
    fs::rename(dir.join("nowy"), dir.join("nowy_old")).unwrap();
    fs::create_dir_all(dir.join("nowy/gleboko")).unwrap();
    fs::write(dir.join("nowy/duzy"), vec![1; 90_000]).unwrap();
    fs::write(dir.join("nowy/gleboko/x"), vec![1; 70_000]).unwrap();
    let w = update(&w, &Progress::default()).unwrap().unwrap();
    assert_eq!(list(&w), list(&scan(root, Mode::Normal, &Progress::default()).unwrap()));
    // zmiana w głębi przeniesionego folderu
    fs::write(dir.join("nowy_old/gleboko/y"), vec![1; 40_000]).unwrap();
    let w = update(&w, &Progress::default()).unwrap().unwrap();
    assert_eq!(list(&w), list(&scan(root, Mode::Normal, &Progress::default()).unwrap()));
    // folder dopisany po wykonaniu planu nie ma numeru rekordu: po zmianie obok jest czytany od nowa
    let g = w.graft(&[], &[(format!("{root}\\przybysz"), &w, w.find(&format!("{root}\\a1")).unwrap())]);
    fs::create_dir_all(dir.join("przybysz/b")).unwrap();
    fs::write(dir.join("przybysz/b/inne"), vec![1; 12_000]).unwrap();
    let w = update(&g, &Progress::default()).unwrap().unwrap();
    assert_eq!(list(&w), list(&scan(root, Mode::Normal, &Progress::default()).unwrap()));
    fs::remove_dir_all(&dir).unwrap();
}
/// Świeży folder testu i jego skan; None, gdy dysk nie ma dziennika.
fn start(name: &str, prepare: impl Fn(&Path)) -> Option<(PathBuf, Tree)> {
    let dir = std::env::temp_dir().join(format!("pixtree-{name}-{}", std::process::id()));
    fs::create_dir_all(dir.join("root")).unwrap();
    prepare(&dir.join("root"));
    let t = full(&dir.join("root"));
    if t.journal.0 == 0 {
        fs::remove_dir_all(&dir).unwrap();
        eprintln!("brak dziennika na tym dysku");
        return None;
    }
    Some((dir, t))
}
fn full(root: &Path) -> Tree {
    scan(root.to_str().unwrap(), Mode::Normal, &Progress::default()).unwrap()
}
#[test]
fn hard_links_like_full_scan() {
    const MB: u64 = 1 << 20;
    let Some((dir, mut t)) = start("linki", |r| {
        for d in ["store", "proj", "inny/x", "obok"] {
            fs::create_dir_all(r.join(d)).unwrap()
        }
        fs::write(r.join("store/f"), vec![1; MB as usize]).unwrap();
    }) else {
        return;
    };
    let r = dir.join("root");
    let same = |t: &mut Tree, what: &str, size: u64| {
        let (u, f) = (update(t, &Progress::default()).unwrap().unwrap(), full(&r));
        assert_eq!(list(&u), list(&f), "{what}");
        assert_eq!(u.get(ROOT).size, size, "{what}");
        // jak po zapisie i wczytaniu: bez skreślonych węzłów
        *t = u.graft(&[], &[]);
    };
    // która z nazw trzyma rozmiar
    let holder = |t: &Tree| (1..t.nodes.len() as Id).find(|&i| t.alive(i) && !t.get(i).is_dir() && t.get(i).size >= MB);

    fs::hard_link(r.join("store/f"), r.join("proj/f")).unwrap();
    same(&mut t, "drugi link z nietkniętego folderu", MB);
    fs::hard_link(r.join("store/f"), r.join("inny/x/f")).unwrap();
    fs::hard_link(r.join("store/f"), r.join("inny/x/a")).unwrap();
    same(&mut t, "kolejne linki", MB);
    for d in ["store", "proj", "inny/x"] {
        fs::write(r.join(d).join("sasiad"), "").unwrap();
        same(&mut t, "folder z linkiem czytany od nowa", MB);
    }
    fs::OpenOptions::new().append(true).open(r.join("proj/f")).unwrap().write_all(&[2; 5000]).unwrap();
    let now = full(&r).get(ROOT).size; // spis drugiej nazwy może jeszcze pokazywać starą długość
    same(&mut t, "dopisane przez jedną z nazw", now);
    for i in 0..6 {
        // nowa nazwa folderu to nowa ranga, więc rozmiar przechodzi między nazwami w obie strony
        let (a, b) = (if i == 0 { "store".into() } else { format!("s{}", i - 1) }, format!("s{i}"));
        fs::rename(r.join(a), r.join(b)).unwrap();
        same(&mut t, "zmiana nazwy folderu", full(&r).get(ROOT).size);
    }
    for _ in 0..3 {
        fs::remove_file(t.path(holder(&t).unwrap())).unwrap();
        same(&mut t, "usunięta nazwa z rozmiarem", full(&r).get(ROOT).size);
        assert!(t.get(ROOT).size >= MB);
    }
    fs::remove_file(t.path(holder(&t).unwrap())).unwrap();
    same(&mut t, "usunięta ostatnia nazwa", 0);
    fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn hard_link_survives_folder_moved_out() {
    // dziennik zna tylko wyniesiony folder, nie pliki w środku; drugi raz folder jest już skreślony w programie,
    // a za trzecim coś się w nim jeszcze zmieniło
    for case in 0..3 {
        let Some((dir, mut t)) = start(&format!("poza{case}"), |r| {
            for d in ["a", "b"] {
                fs::create_dir_all(r.join(d)).unwrap()
            }
            fs::write(r.join("a/f"), vec![1; 50_000]).unwrap();
            fs::hard_link(r.join("a/f"), r.join("b/f")).unwrap();
        }) else {
            return;
        };
        let r = dir.join("root");
        let d = *t.kids(ROOT).iter().find(|&&k| t.get(k).size > 0).unwrap();
        let (path, name) = (t.path(d), t.name(d).to_string());
        if case == 1 {
            t.remove(d)
        }
        if case == 2 {
            fs::write(Path::new(&path).join("nowy"), "x").unwrap()
        }
        fs::rename(path, dir.join(name)).unwrap();
        let u = update(&t, &Progress::default()).unwrap().unwrap();
        assert_eq!((list(&u), u.get(ROOT).size), (list(&full(&r)), 50_000), "{case}");
        fs::remove_dir_all(&dir).unwrap();
    }
}
#[test]
fn overwrite_in_place_changes_date() {
    let Some((dir, t)) = start("nadpis", |r| {
        fs::write(r.join("f"), "stare").unwrap();
        let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        fs::File::options().write(true).open(r.join("f")).unwrap().set_modified(old).unwrap();
    }) else {
        return;
    };
    let date = |t: &Tree| t.get(t.kids(ROOT)[0]).mtime;
    assert_eq!(date(&t), 1_000_000_000);
    fs::File::options().write(true).open(dir.join("root/f")).unwrap().write_all(b"nowe!").unwrap();
    let u = update(&t, &Progress::default()).unwrap().unwrap();
    assert!(date(&u) > 1_700_000_000 && date(&u) == date(&full(&dir.join("root"))));
    fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn missing_root_is_an_error() {
    let Some((dir, t)) = start("brak", |r| fs::write(r.join("f"), "x").unwrap()) else { return };
    let r = dir.join("root");
    fs::rename(&r, dir.join("gdzie indziej")).unwrap();
    assert!(update(&t, &Progress::default()).unwrap().is_err());
    // inny folder pod tą samą ścieżką: dziennik nie wystarczy, trzeba pełnego skanu
    fs::create_dir(&r).unwrap();
    assert!(update(&t, &Progress::default()).is_none());
    fs::remove_dir_all(&dir).unwrap();
}
