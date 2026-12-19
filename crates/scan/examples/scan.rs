//! cargo run --release -p px-scan --example scan -- C:\ [fast [only]]
use px_core::*;
use px_scan::*;
use std::{collections::BTreeMap, sync::atomic::Ordering::Relaxed};

fn run(root: &str, mode: Mode) -> Result<Tree, String> {
    let p = Progress::default();
    let t = std::thread::scope(|s| {
        let h = s.spawn(|| scan(root, mode, &p));
        while !h.is_finished() {
            std::thread::sleep(std::time::Duration::from_millis(500));
            eprintln!(
                "{:>11} plików {:>9}  {}",
                fmt_num(p.files.load(Relaxed)),
                fmt_size(p.bytes.load(Relaxed)),
                p.current.lock().unwrap()
            );
        }
        h.join().unwrap()
    })?;
    let r = t.get(ROOT);
    println!(
        "\n== {mode:?}: {:.2} s, {} plików, {} folderów, rozmiar {} ({}), na dysku {} ({}), bez dostępu {}",
        t.secs,
        fmt_num(r.files as u64),
        fmt_num(t.nodes.iter().filter(|n| n.is_dir()).count() as u64),
        fmt_size(r.size),
        r.size,
        fmt_size(r.alloc),
        r.alloc,
        t.denied.len()
    );
    let mut d: Vec<Id> = (1..t.nodes.len() as Id).filter(|&i| t.get(i).is_dir()).collect();
    d.sort_by_key(|&i| std::cmp::Reverse(t.get(i).alloc));
    for &i in d.iter().take(15) {
        println!(
            "{:>10} {:>10} {:>10}  {}",
            fmt_size(t.get(i).alloc),
            fmt_size(t.get(i).size),
            fmt_num(t.get(i).files as u64),
            t.path(i)
        )
    }
    for x in t.denied.iter().take(8) {
        println!("   brak dostępu: {x}")
    }
    Ok(t)
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let root = a.first().map_or("C:\\", |s| s);
    let t0 = std::time::Instant::now();
    for d in drives() {
        println!("{d:?}\n   zajęte: {} ({})", fmt_size(d.total - d.free), d.total - d.free)
    }
    println!("dyski: {:?}, administrator: {}", t0.elapsed(), is_admin());
    let fast = (a.get(1).map(|s| s.as_str()) == Some("fast")).then(|| run(root, Mode::Fast));
    if let Some(Err(e)) = &fast {
        println!("Fast: {e}")
    }
    if a.len() > 2 {
        return;
    }
    let n = match run(root, Mode::Normal) {
        Ok(t) => t,
        Err(e) => return println!("Normal: {e}"),
    };
    let p = Progress::default();
    let t0 = std::time::Instant::now();
    match update(&n, &p) {
        None => println!("Odświeżenie: trzeba pełnego skanu"),
        Some(Err(e)) => println!("{e}"),
        Some(Ok(u)) => println!(
            "\n== Odświeżenie: {:.2?}, {} plików, {} B",
            t0.elapsed(),
            fmt_num(u.get(ROOT).files as u64),
            u.get(ROOT).size
        ),
    }
    if let Some(Ok(f)) = fast {
        let mut m: BTreeMap<String, [(u64, u64, u32); 2]> = BTreeMap::new();
        for (i, t) in [&f, &n].into_iter().enumerate() {
            for &k in t.kids(ROOT) {
                let x = t.get(k);
                m.entry(t.name(k).into()).or_default()[i] = (x.size, x.alloc, x.files)
            }
        }
        println!("\n== Różnice Fast - Normal (bajty na dysku, bajty rozmiaru, pliki)");
        for (k, [a, b]) in m {
            if a != b {
                println!(
                    "{:>16} {:>16} {:>10}  {k}",
                    a.1 as i64 - b.1 as i64,
                    a.0 as i64 - b.0 as i64,
                    a.2 as i64 - b.2 as i64
                )
            }
        }
    }
}
