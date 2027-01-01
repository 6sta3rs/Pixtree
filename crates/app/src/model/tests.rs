//! Testy nakładki planu i przykładowe drzewa dla innych testów.
use super::*;
use px_core::{Builder, DIR, ROOT};
use px_plan::{Kind, Op, Plan};
use std::{collections::HashSet, sync::Arc};

pub fn two() -> (Vec<String>, Trees) {
    let mut b = Builder::new(8);
    let a = b.push(ROOT, "A", 0, 0, 0, DIR);
    let p = b.push(a, "proj", 0, 0, 0, DIR);
    b.push(p, "film.mp4", 100, 100, 0, 0);
    let nm = b.push(p, "node_modules", 0, 0, 0, DIR);
    b.push(nm, "x.js", 40, 40, 0, 0);
    b.push(a, "inne", 7, 7, 0, 0);
    let c = b.finish("C:\\");
    let mut b = Builder::new(4);
    let v = b.push(ROOT, "Dane", 0, 0, 0, DIR);
    b.push(v, "stare", 10, 10, 0, 0);
    (vec!["C:\\".into(), "D:\\".into()], vec![Some(Arc::new(c)), Some(Arc::new(b.finish("D:\\")))])
}
pub fn op(kind: Kind, src: &str, dst: &str) -> Op {
    Op { kind, src: src.into(), dst: dst.into(), task: String::new() }
}
/// Folder danych testów jest wspólny dla całego procesu, więc testy, które go czytają, idą po kolei.
pub fn home() -> (std::sync::MutexGuard<'static, ()>, std::path::PathBuf) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let g = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let home = std::env::temp_dir().join("pixtree-test-app");
    std::env::set_var("PIXTREE_HOME", &home);
    std::fs::create_dir_all(&home).unwrap();
    (g, home)
}
/// Program bez okna: pusty folder danych i dwa wczytane drzewa z `two`.
pub fn app() -> (std::sync::MutexGuard<'static, ()>, crate::state::App) {
    let (g, home) = home();
    for f in ["plany.json", "plan.filemap", "okno.json", "uwagi.json"] {
        let _ = std::fs::remove_file(home.join(f));
    }
    std::fs::write(home.join("okno.json"), r#"{"update_check":false}"#).unwrap();
    let cc = eframe::CreationContext::_new_kittest(Default::default());
    let mut a = crate::state::App::new(&cc, vec![], None);
    a.trees = two().1;
    (g, a)
}
#[test]
fn overlay_moves_sizes_between_disks() {
    let (roots, trees) = two();
    let plan = Plan {
        ops: vec![
            op(Kind::Move, "C:\\A\\proj", "D:\\dane\\Nowy\\proj"),
            op(Kind::Delete, "C:\\A\\proj\\node_modules", ""),
            op(Kind::NewDir, "D:\\Pusty", ""),
        ],
        tasks: vec![],
    };
    let ov = Overlay::build(&plan, &roots, &trees);
    let cx = Cx { trees: &trees, ov: &ov, plan: &plan };
    assert_eq!(ov.sum, [Sum { out: 100, del: 40, inn: 0 }, Sum { out: 0, del: 0, inn: 100 }]);
    assert_eq!(ov.part[&(0, ROOT)], Part { mv: 100, rm: 40, files: 2 });
    assert_eq!(ov.free_after(0, 1000), (1100, 1140));
    assert_eq!(ov.free_after(1, 1000).0, 900);
    assert_eq!(cx.size((1, RKey::Real(ROOT)), false).0, 110);
    assert_eq!(cx.size((0, RKey::Real(ROOT)), true).0, 7);
    let p = cx.at("D:\\Dane\\Nowy\\proj").unwrap();
    assert_eq!(cx.size(p, false), (100, 1));
    assert_eq!(cx.kids(p, false).len(), 1, "usuwane node_modules nie jedzie na D:");
    let film = trees[0].as_ref().unwrap().find("C:\\A\\proj\\film.mp4").unwrap();
    assert_eq!(cx.path((1, RKey::Ghost(0, film))), "D:\\dane\\Nowy\\proj\\film.mp4");
    assert_eq!(cx.parent((1, RKey::Ghost(0, film))), Some(p));
    assert_eq!(cx.parent(cx.parent(p).unwrap()), cx.at("D:\\Dane"));
    let mut open = HashSet::new();
    open.insert((1, RKey::Real(ROOT)));
    open.insert(cx.at("D:\\Dane").unwrap());
    open.insert(cx.parent(p).unwrap());
    let rows = flatten(
        &cx,
        &[(1, RKey::Real(ROOT))],
        &Spec {
            open: &open,
            full: &HashSet::new(),
            sort: Sort::Size,
            asc: false,
            now: false,
            after: false,
            hits: None,
        },
    );
    let names: Vec<_> = rows.iter().map(|r| cx.name(r.key)).collect();
    assert_eq!(names, ["D:", "Dane", "Nowy", "proj", "stare", "Pusty"]);
    assert_eq!(rows.iter().map(|r| r.depth).collect::<Vec<_>>(), [0, 1, 2, 3, 2, 1]);
    assert_eq!(rows[3].mask, 1 << 1 | 1 << 2);
}
#[test]
fn folder_without_scan_does_not_take_over() {
    let (mut roots, mut trees) = two();
    roots.push("C:\\A".into());
    trees.push(None);
    assert_eq!(disk_of(&roots, &trees, "C:\\A\\proj"), Some(0));
    let plan = Plan { ops: vec![op(Kind::Delete, "C:\\A\\proj", "")], tasks: vec![] };
    assert_eq!(Overlay::build(&plan, &roots, &trees).sum[0].del, 140);
    trees[2] = trees[0].clone();
    assert_eq!(disk_of(&roots, &trees, "C:\\A\\proj"), Some(2));
}
