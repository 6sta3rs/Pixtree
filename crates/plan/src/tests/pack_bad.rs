//! Wrogie i zepsute archiwa: nic nie powstaje poza rozpakowanym folderem, a po błędzie nie zostaje nic.
use super::{pack::ok, *};

struct Item<'a> {
    kind: tar::EntryType,
    name: &'a str,
    to: &'a str,
    /// rozmiar z nagłówka, gdy inny niż treści
    size: Option<u64>,
    body: &'a [u8],
}
fn file<'a>(name: &'a str, body: &'a [u8]) -> Item<'a> {
    Item { kind: tar::EntryType::Regular, name, to: "", size: None, body }
}
fn link<'a>(name: &'a str, to: &'a str) -> Item<'a> {
    Item { kind: tar::EntryType::Symlink, name, to, size: None, body: b"" }
}
fn raw(items: &[Item]) -> Vec<u8> {
    let mut t = tar::Builder::new(vec![]);
    for i in items {
        let mut x = vec![("path", i.name.as_bytes())];
        if !i.to.is_empty() {
            x.push(("linkpath", i.to.as_bytes()))
        }
        t.append_pax_extensions(x).unwrap();
        let mut h = tar::Header::new_ustar();
        h.set_entry_type(i.kind);
        h.set_size(i.size.unwrap_or(i.body.len() as u64));
        h.set_mode(0o644);
        h.set_path("file").unwrap();
        h.set_cksum();
        t.append(&h, i.body).unwrap()
    }
    t.into_inner().unwrap()
}
fn archive(t: &T, tar: &[u8]) -> String {
    let mut z = zstd::bulk::Compressor::new(3).unwrap();
    z.include_checksum(true).unwrap();
    let b: Vec<u8> = tar.chunks(8 << 20).flat_map(|b| z.compress(b).unwrap()).collect();
    put(&t.c("in\\x.pxt"), b);
    t.c("in\\x.pxt")
}
/// Po rozpakowaniu w folderze testu jest tylko archiwum i to, co wymieniono.
fn only(t: &T, more: &[&str]) {
    let at = |d: &str| {
        let mut v: Vec<_> = fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        v.sort();
        v
    };
    assert_eq!(at(&t.0), ["in"]);
    let mut want = vec!["x.pxt"];
    want.extend(more);
    want.sort();
    assert_eq!(at(&t.c("in")), want)
}
#[test]
fn unsafe_names_are_refused() {
    let t = tmp();
    let long = "a".repeat(256);
    for n in [
        "../out.txt",
        "ok/../../out.txt",
        "C:/Windows/Temp/x",
        "/abs.txt",
        "//srv/share/x",
        "a:stream",
        "..\\up.txt",
        "a\\b",
        "dot.",
        "space ",
        "ok/dot./x",
        "x*",
        "x?",
        "x\"",
        "x<",
        "x>",
        "x|",
        "x\u{1}",
        "a//b",
        "./a",
        "a/./b",
        "",
        "/",
        "CON",
        "nul.txt",
        "ok/com1",
        "LPT¹.log",
        "aux .x",
        "CONOUT$",
        &long,
    ] {
        for i in [file(n, b"x"), link(n, "ok")] {
            let e = unpack(&archive(&t, &raw(&[file("ok/fine.txt", b"x"), i])), &Exec::default()).unwrap_err().unwrap();
            assert!(e.contains("niebezpieczną nazwę"), "{n:?}: {e}");
            only(&t, &[])
        }
    }
}
#[test]
fn duplicates_and_odd_items_are_refused() {
    let t = tmp();
    let odd = |kind| Item { kind, name: "d/y", to: "d/x", size: None, body: b"" };
    for (items, msg) in [
        (vec![file("d/x", b"1"), file("d/x", b"2")], "dwa razy"),
        (vec![file("d/x", b"1"), file("D/X", b"2")], "dwa razy"),
        (vec![file("d/x", b"1"), file("d/x/y", b"2")], "d"),
        (vec![file("d/x", b"1"), odd(tar::EntryType::Link)], "nieobsługiwany"),
        (vec![file("d/x", b"1"), odd(tar::EntryType::Char)], "nieobsługiwany"),
        (vec![file("d/x", b"1"), odd(tar::EntryType::GNUSparse)], "nieobsługiwany"),
    ] {
        let e = unpack(&archive(&t, &raw(&items)), &Exec::default()).unwrap_err().unwrap();
        assert!(e.contains(msg), "{msg}: {e}");
        only(&t, &[])
    }
}
/// Dowiązanie na zewnątrz jest pomijane i wymienione w wyniku. Plik nigdy nie jest zapisywany przez dowiązanie.
#[test]
fn links_cannot_lead_outside() {
    let t = tmp();
    let out = t.0.replace('\\', "/");
    for to in ["../..", "../../x", "/x", "C:/Windows", "..\\..", "//srv/x", &out, "../x.pxt", "in/../../../x"] {
        let u = unpack(&archive(&t, &raw(&[file("d/a", b"a"), link("d/l", to)])), &Exec::default()).unwrap();
        assert_eq!((u.links, there(&t.c("in\\d\\l"))), (vec!["d\\l".to_string()], false), "{to}");
        only(&t, &["d"]);
        fs::remove_dir_all(t.c("in\\d")).unwrap()
    }
    // plik „przez” dowiązanie ląduje w zwykłym folderze, a dowiązanie już się nie mieści
    let u = unpack(&archive(&t, &raw(&[link("d/l", "../.."), file("d/l/zły.txt", b"x")])), &Exec::default()).unwrap();
    assert!(get(&t.c("in\\d\\l\\zły.txt")) == "x" && u.links.len() == 1);
    only(&t, &["d"])
}
/// Mały plik, który obiecuje więcej danych niż wolnego miejsca, pada przed zapisaniem czegokolwiek.
#[test]
fn size_bomb_stops_before_writing() {
    let t = tmp();
    let free = sys::free_space(&vp(&t.0)).unwrap();
    let big = Item { size: Some(free + (1 << 30)), ..file("d/bomba", b"") };
    let e = unpack(&archive(&t, &raw(&[big])), &Exec::default()).unwrap_err().unwrap();
    assert!(e.contains("za mało miejsca"), "{e}");
    only(&t, &[]);
    // rozmiary, które razem przepełniają licznik
    let v = [Item { size: Some(u64::MAX - 5000), ..file("a", b"") }];
    assert!(unpack(&archive(&t, &raw(&v)), &Exec::default()).is_err());
    // ramka, która obiecuje więcej niż 8 MB, i ogromne rozszerzenie nazwy nie trafiają do pamięci
    put(&t.c("in\\x.pxt"), zstd::bulk::compress(&vec![0; 20 << 20], 3).unwrap());
    assert!(unpack(&t.c("in\\x.pxt"), &Exec::default()).unwrap_err().unwrap().contains("uszkodzone"));
    let long = "n".repeat(3 << 20);
    assert!(unpack(&archive(&t, &raw(&[file(&long, b"x")])), &Exec::default()).is_err());
    only(&t, &[])
}
#[test]
fn damaged_and_cut_archives_are_refused() {
    let t = tmp();
    let s = t.c("in\\d");
    for i in 0..30 {
        put(&format!("{s}\\{i}"), vec![i as u8; 700_000])
    }
    let a = ok(pack(&s, &Exec::default())).path;
    let whole = fs::read(&a).unwrap();
    fs::remove_dir_all(&s).unwrap();
    fs::remove_file(&a).unwrap();
    let no = |b: &[u8], what: &str| {
        put(&t.c("in\\x.pxt"), b);
        let e = unpack(&t.c("in\\x.pxt"), &Exec::default()).unwrap_err().unwrap();
        assert!(e.contains("uszkodzone"), "{what}: {e}");
        only(&t, &[])
    };
    for at in [0, 10, whole.len() / 2, whole.len() - 2] {
        let mut b = whole.clone();
        b[at] ^= 1;
        no(&b, &format!("bajt {at}"))
    }
    let first = zstd::zstd_safe::find_frame_compressed_size(&whole).unwrap();
    for n in [0, 3, first, first + 7, whole.len() - 1] {
        no(&whole[..n], &format!("ucięte do {n}"))
    }
    no(&[&whole[..], b"smieci"].concat(), "dopisek");
    // ucięte równo na granicy ramki i pliku, bez końcowych bloków
    let tar = raw(&[file("d/x", b"x")]);
    let a = archive(&t, &tar[..tar.len() - 1024]);
    assert!(unpack(&a, &Exec::default()).unwrap_err().unwrap().contains("uszkodzone"));
    only(&t, &[])
}
/// Znacznik pobrania z sieci przechodzi na rozpakowane pliki, a kilka elementów na wierzchu dostaje wspólny folder.
#[test]
fn mark_of_the_web_is_kept() {
    let t = tmp();
    let a = archive(&t, &raw(&[file("a.exe", b"x"), file("b/c", b"y")]));
    fs::write(format!("{a}:Zone.Identifier"), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    let u = unpack(&a, &Exec::default()).unwrap();
    assert_eq!((u.path.as_str(), u.files), (&*t.c("in\\x"), 2));
    for f in ["a.exe", "b\\c"] {
        assert!(get(&format!("{}\\{f}:Zone.Identifier", u.path)).contains("ZoneId=3"))
    }
    only(&t, &["x"])
}
/// Bardzo małe ramki są poprawne, puste nie: archiwum z samych pustych kosztowałoby czas i nic nie dawało.
#[test]
fn tiny_frames_are_fine_and_empty_ones_are_not() {
    let t = tmp();
    let z = |b: &[u8]| zstd::bulk::compress(b, 3).unwrap();
    let tiny: Vec<u8> = raw(&[file("d/a", b"x")]).chunks(3).flat_map(z).collect();
    archive(&t, b"");
    put(&t.c("in\\x.pxt"), &tiny);
    assert_eq!(unpack(&t.c("in\\x.pxt"), &Exec::default()).unwrap().files, 1);
    only(&t, &["d"]);
    fs::remove_dir_all(t.c("in\\d")).unwrap();
    put(&t.c("in\\x.pxt"), [&tiny[..], &z(b"")].concat());
    assert!(unpack(&t.c("in\\x.pxt"), &Exec::default()).unwrap_err().unwrap().contains("uszkodzone"));
    only(&t, &[])
}
/// Pod dowiązaniem z archiwum nic nie powstaje: ścieżka sprawdzona według nazw prowadziłaby stamtąd gdzie indziej.
#[test]
fn nothing_is_made_below_a_link() {
    let t = tmp();
    fs::create_dir_all(t.c("victim")).unwrap();
    let a = archive(
        &t,
        &raw(&[
            file("top/e/keep", b"x"),
            file("top/a/b/c/keep", b"x"),
            file("top/victim/keep", b"x"),
            link("top/a/b/c/d", "../../../e"),
            link("top/a/b/c/d/x", "../../../../victim"),
            link("top/a/b/c/d/new/y", "../../../../../e"),
            // powrót przez coś, co samo może być dowiązaniem
            link("top/z", "a/../victim"),
        ]),
    );
    // zwykły użytkownik nie ma prawa do dowiązań, więc pierwsze z nich stawia test
    let part = t.c("in\\x.pixtree-part\\top");
    when("dowiązania", move || junction(&format!("{part}\\a\\b\\c\\d"), &format!("{part}\\e")));
    let u = unpack(&a, &Exec::default()).unwrap();
    unhook();
    for l in ["top\\a\\b\\c\\d\\x", "top\\a\\b\\c\\d\\new\\y", "top\\z"] {
        assert!(u.links.contains(&l.to_string()), "{l}: {:?}", u.links)
    }
    let names = |d: String| fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name()).collect::<Vec<_>>();
    assert_eq!((names(t.c("in\\top\\e")), names(t.c("victim")).len()), (vec!["keep".into()], 0));
}
/// Nazwy i dowiązania nie zapełnią pamięci ani nie zajmą dysku na długo, a Stop działa także przy samych dowiązaniach.
#[test]
fn name_bombs_are_refused() {
    let t = tmp();
    let (long, deep) = (vec!["a".repeat(250); 140].join("/"), vec!["a"; 1001].join("/"));
    for n in [&long, &deep] {
        for i in [file(n, b"x"), link(n, "a"), Item { kind: tar::EntryType::Directory, ..file(n, b"") }] {
            let e = unpack(&archive(&t, &raw(&[i])), &Exec::default()).unwrap_err().unwrap();
            assert!(e.contains("za długa") && e.len() < 1000, "{e}");
            only(&t, &[])
        }
    }
    let u = unpack(&archive(&t, &raw(&[file("d/a", b"x"), link("d/l", &long)])), &Exec::default()).unwrap();
    assert_eq!(u.links, ["d\\l"]);
    fs::remove_dir_all(t.c("in\\d")).unwrap();
    let (names, to) = ((0..100).map(|i| format!("d/{i}")).collect::<Vec<_>>(), "a".repeat(30_000));
    let v: Vec<Item> = names.iter().map(|n| link(n, &to)).collect();
    let e = unpack(&archive(&t, &raw(&v)), &Exec::default()).unwrap_err().unwrap();
    assert!(e.contains("za dużo folderów i dowiązań"), "{e}");
    only(&t, &[]);
    let p = Arc::new(Exec::default());
    let p2 = p.clone();
    when("dowiązania", move || p2.stop.store(true, Relaxed));
    let r = unpack(&archive(&t, &raw(&[file("d/a", b"x"), link("d/l", "a")])), &p);
    unhook();
    assert_eq!(r, Err(None));
    only(&t, &[])
}
/// Nazwy na wierzchu, które są podobne, ale dla Windows różne, wracają obie. Pominięte dowiązanie nie udaje folderu.
#[test]
fn one_item_on_top_is_really_one() {
    let t = tmp();
    let a = archive(&t, &raw(&[file("\u{212A}/a.txt", b"1"), file("k/b.txt", b"2")]));
    let u = unpack(&a, &Exec::default()).unwrap();
    assert_eq!((u.path.as_str(), u.files), (&*t.c("in\\x"), 2));
    assert_eq!((get(&t.c("in\\x\\\u{212A}\\a.txt")), get(&t.c("in\\x\\k\\b.txt"))), ("1".into(), "2".into()));
    only(&t, &["x"]);
    fs::remove_dir_all(t.c("in\\x")).unwrap();
    let u = unpack(&archive(&t, &raw(&[link("l", "../y")])), &Exec::default()).unwrap();
    assert_eq!((u.path.as_str(), u.links), (&*t.c("in\\x"), vec!["l".to_string()]));
    only(&t, &["x"])
}
