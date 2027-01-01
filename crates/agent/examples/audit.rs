//! Pomiar etapów na prawdziwym dysku (tylko czyta): PIXTREE_PERF=1 cargo run --release -p px-agent --example audit -- C:\
use px_core::*;
use px_tools::*;
use std::{hint::black_box, time::Instant};
fn time<T>(n: &str, f: impl FnOnce() -> T) -> T {
    let s = Instant::now();
    let r = f();
    println!("{n:36} {:9.1} ms", s.elapsed().as_secs_f64() * 1e3);
    black_box(r)
}
fn main() {
    let root = std::env::args().nth(1).unwrap_or("C:\\".into());
    let p = px_scan::Progress::default();
    let t = time("SKAN zwykły", || px_scan::scan(&root, px_scan::Mode::Normal, &p).unwrap());
    println!("    {} węzłów, {} plików, folderów z numerem {}", t.nodes.len(), t.get(ROOT).files, t.dirs.len());
    let f = std::env::temp_dir().join(format!("pixtree-audit-{}.scan", std::process::id()));
    time("ZAPIS skanu", || t.save(&f).unwrap());
    println!("    {} MB", std::fs::metadata(&f).unwrap().len() >> 20);
    let l = time("WCZYTANIE skanu", || Tree::load(&f).unwrap());
    time("WCZYTANIE skanu, drugi raz", || Tree::load(&f).unwrap());
    let _ = std::fs::remove_file(&f);
    assert_eq!(l.get(ROOT).size, t.get(ROOT).size);
    let u = time("ODŚWIEŻENIE z dziennika", || px_scan::update(&t, &p).unwrap().unwrap());
    time("ODŚWIEŻENIE drugi raz", || px_scan::update(&u, &p).unwrap().unwrap());
    time("clone drzewa", || t.clone());
    for q in ["node_modules", "*.mp4", ">1GB", "e"] {
        let v = time(&format!("szukaj {q}"), || search(&t, q).unwrap());
        println!("    {} trafień", v.len())
    }
    time("typy plików", || types(&t, ROOT));
    time("największe 500", || largest(&t, ROOT, 500));
    time("treemapa 1430x750", || treemap(&t, ROOT, Rect { x: 0., y: 0., w: 1430., h: 750. }, 4.0));
    time("ścieżki wszystkich folderów", || {
        (0..t.nodes.len() as Id).filter(|&i| t.get(i).is_dir()).map(|i| t.path(i).len()).sum::<usize>()
    });
}
