//! cargo run --release -p px-tools --example perf -- <wiztree.csv>     czasy na prawdziwych danych
//! cargo run --release -p px-tools --example perf -- bench D:\ [full]  test dysku
//! cargo run --release -p px-tools --example perf -- dups C:\Folder    duplikaty w folderze
use px_core::*;
use px_tools::*;
use std::{collections::HashMap, hint::black_box, path::Path, time::Instant};

fn load(p: &str) -> Tree {
    let s = std::fs::read_to_string(p).expect("csv");
    let mut b = Builder::new(3_600_000);
    let mut dirs: HashMap<&str, Id> = HashMap::new();
    for l in s.lines().skip(2) {
        let Some((path, rest)) = l.strip_prefix('"').and_then(|l| l.split_once("\",")) else { continue };
        let mut c = rest.split(',').map(|x| x.parse::<u64>().unwrap_or(0));
        let (size, alloc) = (c.next().unwrap_or(0), c.next().unwrap_or(0));
        let dir = path.ends_with('\\');
        let q = path.trim_end_matches('\\');
        let Some((par, name)) = q.rsplit_once('\\') else {
            dirs.insert(q, ROOT);
            continue;
        };
        let par = dirs.get(par).copied().unwrap_or(ROOT);
        let id = if dir { b.push(par, name, 0, 0, 0, DIR) } else { b.push(par, name, size, alloc, 1_766_000_000, 0) };
        if dir {
            dirs.insert(q, id);
        }
    }
    b.finish("C:\\")
}
fn disk(dir: &Path, b: &mut Builder, p: Id) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let Ok(m) = e.metadata() else { continue };
        let fl = if m.is_symlink() {
            DIR | LINK
        } else if m.is_dir() {
            DIR
        } else {
            0
        };
        let id = b.push(p, &e.file_name().to_string_lossy(), if fl == 0 { m.len() } else { 0 }, 0, 0, fl);
        if fl == DIR {
            disk(&e.path(), b, id)
        }
    }
}
fn time<T>(n: &str, mut f: impl FnMut() -> T) -> T {
    let mut v: Vec<f64> = (0..9)
        .map(|_| {
            let s = Instant::now();
            black_box(f());
            s.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    let first = v[0];
    v.sort_by(f64::total_cmp);
    println!("{n:28} mediana {:7.2} ms, pierwszy {first:7.2}, najgorszy {:7.2}", v[4], v[8]);
    f()
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.iter().map(|s| s.as_str()).collect::<Vec<_>>()[..] {
        ["bench", root, ref o @ ..] => {
            let (p, s) = (BenchProgress::default(), Instant::now());
            let r = bench(root, o.is_empty(), &p);
            println!(
                "{root} {:.1} s, próbek {}, zapisano {}",
                s.elapsed().as_secs_f32(),
                p.samples.lock().unwrap().len(),
                fmt_size(p.written.into_inner())
            );
            match r {
                Ok(r) => {
                    for (t, v) in TESTS.iter().zip(r.mbs) {
                        println!("{:12} {:9.2} MB/s", format!("{t:?}"), v.unwrap_or(0.0))
                    }
                    println!("dostęp 64 KB {:.2} ms", r.access_ms.unwrap_or(0.0));
                }
                Err(e) => println!("{e}"),
            }
        }
        ["dups", root] => {
            let mut b = Builder::new(1000);
            disk(Path::new(root), &mut b, ROOT);
            let (t, p, s) = (b.finish(root), DupProgress::default(), Instant::now());
            let g = duplicates(&t, ROOT, 1, &p);
            let w: u64 = g.iter().map(|g| t.get(g[0]).size * (g.len() as u64 - 1)).sum();
            println!(
                "{} plików {}, grup {}, strata {}, {:.2} s, postęp {}/{}",
                t.get(ROOT).files,
                fmt_size(t.get(ROOT).size),
                g.len(),
                fmt_size(w),
                s.elapsed().as_secs_f32(),
                p.done.into_inner(),
                p.total.into_inner()
            );
        }
        [csv] => {
            let t = load(csv);
            println!("{} węzłów, {} plików, {}", t.nodes.len(), t.get(ROOT).files, fmt_size(t.get(ROOT).size));
            for q in ["node_modules", "readme", "łąka", "*.mp4", ">1GB", "ext:zip", "e", "file:"] {
                let v = time(&format!("search {q}"), || search(&t, q).unwrap());
                println!(
                    "    {} trafień, {}, na dysku {}",
                    v.len(),
                    fmt_size(v.iter().map(|&i| t.get(i).size).sum()),
                    fmt_size(v.iter().map(|&i| t.get(i).alloc).sum())
                );
            }
            let v = time("types", || types(&t, ROOT));
            println!(
                "    {} typów: {:?}",
                v.len(),
                v.iter().take(6).map(|r| (&r.ext, fmt_size(r.size))).collect::<Vec<_>>()
            );
            let v = time("largest 1000", || largest(&t, ROOT, 1000));
            println!("    {}", t.path(v[0]));
            for min in [1., 2., 3., 4., 6.] {
                let v = time(&format!("treemap 1430x750 min {min}"), || {
                    treemap(&t, ROOT, Rect { x: 0., y: 0., w: 1430., h: 750. }, min)
                });
                println!(
                    "    {} kafelków, {} z paskiem, {} drobnicy",
                    v.len(),
                    v.iter().filter(|t| t.header).count(),
                    v.iter().filter(|t| t.rest).count()
                );
            }
            let out = std::env::temp_dir().join(format!("pixtree-test-perf-{}.csv", std::process::id()));
            let s = Instant::now();
            println!("export {:?} wierszy, {:.2} s", export_csv(&t, ROOT, &out), s.elapsed().as_secs_f32());
            let _ = std::fs::remove_file(out);
        }
        _ => println!("perf <wiztree.csv> | bench <dysk> [full] | dups <folder>"),
    }
}
