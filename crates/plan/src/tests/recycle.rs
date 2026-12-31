use super::*;

#[test]
fn recycle_and_undo() {
    let t = tmp();
    put(&t.c("poza\\straznik"), "żyję");
    // Kosza na drugim dysku testy nie ruszają: może być czyjś
    for (i, f) in [t.c("kosz ż"), t.c("kosz 2")].iter().enumerate() {
        put(&format!("{f}\\a\\b.txt"), "treść");
        sys::set_attrs(&vp(&format!("{f}\\a\\b.txt")), 1).unwrap();
        junction(&format!("{f}\\link"), &t.c("poza"));
        if i == 0 {
            let id = recycle(&[f.clone(), format!("{f}\\a")], "Agent: test").ok();
            assert_eq!(id, Some(entry(f).id))
        } else {
            let r = execute(&plan(vec![op(Delete, f, "")]), Opts { hash: false, permanent: false }, &Exec::default());
            assert_eq!((r.done, r.freed), (1, 0), "{:?}", r.failed);
        }
        assert!(!there(f));
        let h = entry(f);
        assert!(h.freed == 0 && h.text.contains('('));
        assert!(matches!(&h.undo, Undo::Steps(v) if matches!(&v[..], [Step::Bin(p, ..)] if p == f)));
        // zajęte miejsce: nic nie nadpisujemy, wpis zostaje do ponowienia
        put(f, "obce");
        assert!(undo(h.id).unwrap_err().contains("coś już jest"));
        assert_eq!(get(f), "obce");
        fs::remove_file(f).unwrap();
        undo(h.id).unwrap();
        assert_eq!(
            (get(&format!("{f}\\a\\b.txt")), get(&format!("{f}\\link\\straznik"))),
            ("treść".into(), "żyję".into())
        );
        assert!(fs::metadata(vp(&format!("{f}\\a\\b.txt"))).unwrap().permissions().readonly());
        assert!(in_bin(f, 0, u64::MAX).is_none());
    }
    // samo dowiązanie: znika link, nie cel
    junction(&t.c("l"), &t.c("poza"));
    recycle(&[t.c("l")], "Ty").ok();
    assert!(!there(&t.c("l")) && there(&t.c("poza\\straznik")));
    undo(entry(&t.c("l")).id).unwrap();
    assert_eq!(delete_forever(&[t.c("l")], "Ty").ok(), None);
    assert!(!there(&t.c("l")) && there(&t.c("poza\\straznik")));
    // plik w użyciu: zostaje w całości
    put(&t.c("uzywany\\1"), "1");
    put(&t.c("uzywany\\2"), "2");
    let l = fs::OpenOptions::new().read(true).share_mode(1).open(t.c("uzywany\\2")).unwrap();
    for e in [recycle(&[t.c("uzywany")], "Ty"), delete_forever(&[t.c("uzywany")], "Ty")] {
        assert!(e.bad().contains("jest używany przez"))
    }
    // częściowe niepowodzenie: wiadomo, co zniknęło, i da się to cofnąć
    put(&t.c("wolny"), "w");
    let r = recycle(&[t.c("uzywany"), t.c("wolny")], "Ty");
    assert!(r.gone == [false, true] && r.err.is_some(), "{r:?}");
    undo(r.id.unwrap()).unwrap();
    assert_eq!(get(&t.c("wolny")), "w");
    drop(l);
    assert!(there(&t.c("uzywany\\1")) && there(&t.c("uzywany\\2")));
    // chronione odrzuca całą prośbę
    assert!(recycle(&[t.c("uzywany"), "C:\\Windows\\System32".into()], "Ty").bad().contains("systemu"));
    assert!(there(&t.c("uzywany")));
}
/// Plik większy niż Kosz (rzadki, więc nie zajmuje miejsca). Sama powłoka usunęłaby go na zawsze, więc nie wolno jej o to prosić.
#[test]
fn too_big_for_bin() {
    let t = tmp();
    let f = t.c("ogromny");
    fs::write(&f, "x").unwrap();
    assert!(std::process::Command::new("fsutil").args(["sparse", "setflag", &f]).output().unwrap().status.success());
    fs::File::options().write(true).open(&f).unwrap().set_len(2 << 40).unwrap();
    let e = recycle(&[f.clone()], "Ty").bad();
    assert!(e.contains("nie zmieści się w Koszu"), "{e}");
    assert!(there(&f));
}
/// Liczy się wolne miejsce w Koszu, nie cała pojemność.
#[test]
fn bin_room_counts_used() {
    let has = |r: Option<String>, s: &str| assert!(r.as_ref().is_some_and(|r| r.contains(s)), "{r:?}");
    assert_eq!(run::refuse(40, 100, Some(50)), None);
    has(run::refuse(60, 100, Some(50)), "Opróżnij Kosz");
    has(run::refuse(1, 100, None), "nie mogę sprawdzić");
    has(run::refuse(100, 100, Some(0)), "Usuń na stałe");
    let t = tmp();
    put(&t.c("x"), vec![1u8; 5 << 20]);
    let v = sys::volume(&vp(&t.0)).unwrap();
    let was = sys::bin_used(&v).unwrap();
    let id = recycle(&[t.c("x")], "Ty").ok().unwrap();
    let is = sys::bin_used(&v).unwrap();
    undo(id).unwrap();
    assert!(is >= was + (5 << 20), "{was} {is}");
}
/// Długie ścieżki w środku: w całości do Kosza i z powrotem, albo odmowa; nigdy na stałe.
#[test]
fn recycle_deep_folder() {
    let t = tmp();
    let s = t.c("gleboki");
    let deep = (0..20).fold(s.clone(), |a, i| format!("{a}\\bardzo długa nazwa folderu {i}"));
    put(&format!("{deep}\\x"), "x");
    recycle(&[s.clone()], "Ty").ok();
    assert!(!there(&s));
    undo(entry(&s).id).unwrap();
    assert_eq!(get(&format!("{deep}\\x")), "x");
    assert!(recycle(&[deep.clone()], "Ty").bad().contains("za długa dla Kosza") && there(&deep));
    delete_forever(&[deep.clone()], "Ty").ok();
    assert!(!there(&deep) && there(&s));
}
/// Ta sama ścieżka usunięta dwa razy: wraca wersja z cofanego wpisu.
#[test]
fn restores_its_own_version() {
    let t = tmp();
    put(&t.c("x"), "pierwsza");
    let a = recycle(&[t.c("x")], "Ty").ok().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(3100));
    put(&t.c("x"), "druga");
    let b = recycle(&[t.c("x")], "Ty").ok().unwrap();
    undo(a).unwrap();
    assert_eq!(get(&t.c("x")), "pierwsza");
    fs::remove_file(t.c("x")).unwrap();
    undo(b).unwrap();
    assert_eq!(get(&t.c("x")), "druga");
}
