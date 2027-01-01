//! Lista planów: brakujące pliki przy imporcie oraz zgodność plan.filemap z kopią otwartego planu.
use super::library::*;
use px_plan::{Kind, Op, Plan};

fn op(kind: Kind, src: &str, dst: &str) -> Op {
    Op { kind, src: src.into(), dst: dst.into(), task: String::new() }
}
fn plan(ops: Vec<Op>) -> Plan {
    Plan { ops, tasks: vec![] }
}

#[test]
fn missing_skips_what_the_plan_makes_itself() {
    let p = plan(vec![
        op(Kind::Move, "C:\\a", "D:\\x\\a"),
        op(Kind::Rename, "D:\\x\\a", "D:\\x\\b"),
        op(Kind::Delete, "C:\\gone", ""),
        op(Kind::NewDir, "D:\\n", ""),
        op(Kind::Move, "D:\\x\\b\\f", "D:\\n\\f"),
        op(Kind::Rename, "d:/N/F", "D:\\n\\g"),
        op(Kind::Delete, "D:\\n\\nic", ""),
        op(Kind::Delete, "D:\\x\\b\\nie-ma", ""),
    ]);
    // na dysku: C:\a i C:\a\f. Plik po dwóch przenosinach i zmianie nazwy folderu dalej jest „tym samym” plikiem;
    // w nowym folderze jest tylko to, co plan tam włożył.
    let disk = |s: &str| ["c:\\a", "c:\\a\\f"].contains(&s.to_lowercase().as_str());
    assert_eq!(missing(&p, disk), vec![2, 6, 7]);
    // wielkość liter i ukośniki nie mają znaczenia
    let q = plan(vec![op(Kind::Move, "c:\\A", "D:\\X\\A\\"), op(Kind::Delete, "d:/x/a/F", "")]);
    assert!(missing(&q, disk).is_empty());
}
#[test]
fn missing_source_takes_its_followers_along() {
    let p = plan(vec![
        op(Kind::Move, "C:\\gone", "D:\\x"),
        op(Kind::Rename, "D:\\x", "D:\\y"),
        op(Kind::Delete, "D:\\y\\f", ""),
        op(Kind::Copy, "C:\\ok", "D:\\x"),
        op(Kind::Delete, "C:\\ok", ""),
    ]);
    // bez źródła nie powstanie D:\x, więc zmiana jego nazwy i usunięcie pliku w środku też odpadają;
    // późniejsza kopia w to samo miejsce jest już w porządku
    assert_eq!(missing(&p, |s| s == "C:\\ok"), vec![0, 1, 2]);
    assert!(missing(&Plan::default(), |_| false).is_empty());
    // folder, z którego plan chciał coś najpierw zabrać, nie może zniknąć bez tego
    let q = plan(vec![
        op(Kind::Delete, "C:\\old", ""),
        op(Kind::Delete, "C:\\other", ""),
        op(Kind::Move, "C:\\old\\keep", "D:\\keep"),
    ]);
    assert_eq!(missing(&q, |s| ["C:\\old", "C:\\other"].contains(&s)), vec![0, 2]);
}
#[test]
fn routes_and_names() {
    let r = |ops: Vec<Op>| route(&plan(ops));
    assert_eq!(r(vec![op(Kind::Move, "C:\\a", "D:\\x\\a")]), "C: → D:");
    assert_eq!(r(vec![op(Kind::Delete, "c:\\gone", ""), op(Kind::Rename, "C:\\a", "C:\\b")]), "C:");
    assert_eq!(
        r(vec![op(Kind::Move, "C:\\a", "D:\\a"), op(Kind::Copy, "E:\\b", "d:\\b"), op(Kind::Move, "C:\\c", "E:\\c")]),
        "C:, E: → D:, E:"
    );
    assert_eq!(r(vec![]), "");
    assert_eq!(name_of(std::path::Path::new("C:\\x\\pixtree-plan-C-na-D.filemap")), "pixtree-plan-C-na-D");
}
#[test]
fn new_plans_get_different_flags() {
    let mut l = Library::default();
    let ids: Vec<String> = (0..10).map(|_| l.add("A", 1)).collect();
    let mut uniq = ids.clone();
    uniq.sort();
    uniq.dedup();
    assert_eq!(uniq.len(), 10, "ta sama sekunda nie daje tego samego id");
    let mut colors: Vec<u8> = l.list.iter().rev().take(8).map(|e| e.color).collect();
    colors.sort();
    assert_eq!(colors, (0..8).collect::<Vec<u8>>(), "pierwsze osiem planów ma osiem różnych flag");
    assert!(l.list.iter().all(|e| e.color < 8));
    assert_eq!(l.list[0].id, ids[9], "najnowszy plan jest pierwszy");
}
/// Jeden test na pliki: folder danych jest wspólny dla całego procesu (ten sam co w `trees_after_execution`).
#[test]
fn open_plan_and_its_copy_stay_in_sync() {
    let (_g, home) = crate::model::tests::home();
    let main = home.join("plan.filemap");
    let _ = std::fs::remove_dir_all(home.join("plany"));
    for f in ["plany.json", "plany.json.bad", "plan.filemap"] {
        let _ = std::fs::remove_file(home.join(f));
    }
    let text = |p: &std::path::Path| std::fs::read_to_string(p).unwrap();
    let a = plan(vec![op(Kind::Move, "C:\\a", "D:\\a")]);
    let b = plan(vec![op(Kind::Delete, "E:\\b", ""), op(Kind::Delete, "E:\\c", "")]);

    // pusty plan bez wpisu nie tworzy wpisu; pierwsza zmiana tworzy „Mój plan”
    let mut l = Library::load();
    l.store(&Plan::default(), &main, "Mój plan", 5).unwrap();
    assert!(l.active.is_none() && l.list.is_empty() && text(&main).is_empty());
    l.store(&a, &main, "Mój plan", 10).unwrap();
    let ia = l.active.clone().unwrap();
    assert_eq!(text(&main), text(&file(&ia)));
    let e = l.current().unwrap();
    assert_eq!((e.name.as_str(), e.when, e.ops, e.route.as_str()), ("Mój plan", 10, 1, "C: → D:"));
    assert!(l.in_sync(&a, &main) && !l.in_sync(&b, &main));

    // przejście na drugi plan: plan.filemap to teraz B, a kopia A zostaje nietknięta
    let ib = l.add("Drugi", 20);
    l.active = Some(ib.clone());
    l.store(&b, &main, "Mój plan", 20).unwrap();
    assert_eq!(
        (Plan::load(&main).unwrap(), Plan::load(&file(&ib)).unwrap(), Plan::load(&file(&ia)).unwrap()),
        (b.clone(), b.clone(), a.clone())
    );

    // lista wraca z dysku; liczby zmian i dyski liczą się z plików
    let mut l = Library::load();
    assert_eq!((l.active.as_deref(), l.list.len(), l.list[0].name.as_str()), (Some(ib.as_str()), 2, "Drugi"));
    l.refresh();
    assert_eq!((l.get(&ia).unwrap().ops, l.get(&ib).unwrap().ops, l.get(&ib).unwrap().route.as_str()), (1, 2, "E:"));

    // przerwane wykonanie zostawia w plan.filemap resztę planu: ona jest ważniejsza niż kopia
    let rest = plan(b.ops[1..].to_vec());
    rest.save(&main).unwrap();
    assert_eq!(l.startup(&main).0, rest);
    assert!(!l.in_sync(&rest, &main));
    l.store(&rest, &main, "Mój plan", 30).unwrap();
    assert!(l.in_sync(&rest, &main) && Plan::load(&file(&ib)).unwrap() == rest);
    // brak albo uszkodzony plan.filemap: wraca kopia otwartego planu, a nie pusty plan
    std::fs::write(&main, [0xff, 0xff, 0xff]).unwrap();
    assert_eq!(l.startup(&main).0, rest);
    std::fs::remove_file(&main).unwrap();
    assert_eq!(l.startup(&main).0, rest);
    assert!(!l.in_sync(&rest, &main));

    // oba pliki uszkodzone: start jest pusty, ale z błędem, a ich treść zostaje w `.bad`
    std::fs::write(&main, "move \"C:\\a\" -> \"D:\\aux\"").unwrap();
    std::fs::write(file(&ib), "zepsute").unwrap();
    let (p, e) = l.startup(&main);
    assert!(p.ops.is_empty() && e.is_some());
    assert!(text(&main.with_extension("filemap.bad")).contains("aux"));
    assert_eq!(text(&file(&ib).with_extension("filemap.bad")), "zepsute");
    l.store(&rest, &main, "Mój plan", 35).unwrap();

    // otwartego planu nie da się usunąć spod siebie; po zamknięciu znika razem z plikiem, drugi zostaje
    l.remove(&ib);
    assert!(l.get(&ib).is_some() && file(&ib).exists());
    l.active = None;
    l.store(&Plan::default(), &main, "Mój plan", 40).unwrap();
    assert!(l.active.is_none() && text(&main).is_empty(), "zamknięty plan czyści plan.filemap");
    l.remove(&ib);
    l.remove("..\\plan");
    l.save().unwrap();
    assert!(!file(&ib).exists() && file(&ia).exists() && main.exists());
    let l = Library::load();
    assert_eq!((l.list.len(), l.list[0].id.as_str(), Plan::load(&file(&ia)).unwrap()), (1, ia.as_str(), a.clone()));
    assert_eq!(l.startup(&main).0, Plan::default(), "bez otwartego planu start jest pusty");

    // wskazanie na plan, którego nie ma na liście, nie robi pliku-sieroty
    let mut l = Library { active: Some("p-nie-ma".into()), ..l };
    l.store(&Plan::default(), &main, "Mój plan", 50).unwrap();
    assert!(l.active.is_none() && !file("p-nie-ma").exists());

    // uszkodzona lista: pusta, ale stary plik zostaje jako .bad, a pliki planów nietknięte
    std::fs::write(home.join("plany.json"), "{zepsute").unwrap();
    assert!(Library::load().list.is_empty() && home.join("plany.json.bad").exists() && file(&ia).exists());
    let _ = std::fs::remove_dir_all(home.join("plany"));
    for f in ["plany.json", "plany.json.bad", "plan.filemap"] {
        let _ = std::fs::remove_file(home.join(f));
    }
}
