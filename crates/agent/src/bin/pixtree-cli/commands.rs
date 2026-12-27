//! Polecenia: z argumentów do wyniku w JSON.
use crate::{
    args::{args, full, usage, Res},
    mcp, ops, output, query,
    scanning::{open, scan, with_progress, STOP},
};
use px_core::{fmt_size, store, tr, trf, Id};
use serde_json::json;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::Ordering;

pub(crate) fn run(cmd: &str, v: Vec<String>) -> Res {
    let typed = cmd;
    // (nazwa, dozwolone opcje, najmniej i najwięcej argumentów)
    let (cmd, opts, min, max): (_, &[&str], _, _) = match cmd {
        "dyski" | "drives" => ("dyski", &[], 0, 0),
        "skan" | "scan" => ("skan", &["--szybki", "--zapisz"], 1, 1),
        "drzewo" | "tree" => ("drzewo", &["-n", "--glebokosc"], 1, 1),
        "szukaj" | "find" => ("szukaj", &["-n", "--w"], 1, usize::MAX),
        "typy" | "types" => ("typy", &["-n"], 0, 1),
        "najwieksze" | "największe" | "largest" => ("najwieksze", &["-n"], 0, 1),
        "duplikaty" | "dups" => ("duplikaty", &["-n", "--min"], 1, 1),
        "plan" => ("plan", &["-n"], 1, 1),
        "csv" => ("csv", &[], 2, 2),
        "test" | "bench" => ("test", &["--pelny"], 1, 1),
        "uwagi" | "notes" => ("uwagi", &[], 0, 0),
        "mcp" => ("mcp", &[], 0, 0),
        x => return usage(trf!("Nieznane polecenie: {x}", "Unknown command: {x}")),
    };
    let a = args(v, opts)?;
    if a.pos.len() < min {
        return usage(trf!("Polecenie {cmd}: za mało argumentów", "Command {typed}: not enough arguments"));
    }
    if a.pos.len() > max {
        return usage(trf!(
            "Polecenie {cmd}: za dużo argumentów (ścieżkę ze spacją weź w cudzysłów)",
            "Command {typed}: too many arguments (quote a path with spaces)"
        ));
    }
    let path = a.pos.first().map(String::as_str);
    let n = a.n.unwrap_or(30);
    let value = match cmd {
        "mcp" => return Ok(mcp::run()),
        "dyski" => query::drives(),
        "uwagi" => serde_json::to_value(px_agent::notes()).unwrap_or_default(),
        "skan" => {
            let root = full(path.unwrap())?;
            let t = scan(&root, a.fast)?;
            let mut v = query::summary(&t);
            if a.save {
                let p = store::snapshot_path(&root);
                t.save(&p).map_err(|e| trf!("Nie udało się zapisać skanu: {e}", "Could not save the scan: {e}"))?;
                v["saved"] = p.to_string_lossy().into();
            }
            v
        }
        "drzewo" => {
            let (t, id) = open(path)?;
            query::tree(&t, id, n, a.depth, usize::MAX)
        }
        "szukaj" => {
            let (t, id) = open(a.within.as_deref())?;
            query::find(&t, id, &a.pos.join(" "), n)?
        }
        "typy" => {
            let (t, id) = open(path)?;
            query::types(&t, id, n)
        }
        "najwieksze" => {
            let (t, id) = open(path)?;
            query::largest(&t, id, n)
        }
        "duplikaty" => {
            let (t, id) = open(path)?;
            let p = px_tools::DupProgress::default();
            let line = || {
                trf!(
                    "Porównuję pliki: {} z {}",
                    "Comparing files: {} of {}",
                    fmt_size(p.done.load(Ordering::Relaxed)),
                    fmt_size(p.total.load(Ordering::Relaxed))
                )
            };
            let g = with_progress(&p.cancel, line, || px_tools::duplicates(&t, id, a.min, &p));
            if STOP.load(Ordering::Relaxed) {
                return Err(tr!("przerwano", "cancelled").to_string().into());
            }
            let waste = |g: &Vec<Id>| t.get(g[0]).size * (g.len() as u64 - 1);
            let all: u64 = g.iter().map(waste).sum();
            json!({ "scan": query::head(&t), "groups": g.len(), "wasted_bytes": all, "wasted": fmt_size(all), "results": g.iter().take(n).map(|g| json!({
                "bytes": t.get(g[0]).size, "size": fmt_size(t.get(g[0]).size), "wasted_bytes": waste(g), "wasted": fmt_size(waste(g)), "paths": g.iter().map(|&i| t.path(i)).collect::<Vec<_>>() })).collect::<Vec<_>>() })
        }
        "plan" => {
            let f = Path::new(path.unwrap());
            ops::plan_json(&px_plan::Plan::load(f)?, &mut query::Store::default(), a.n.unwrap_or(usize::MAX))?
        }
        "csv" => {
            if Path::new(&a.pos[1]).exists() {
                return Err(trf!(
                    "Plik już istnieje, podaj inną nazwę: {}",
                    "The file already exists, give another name: {}",
                    a.pos[1]
                )
                .into());
            }
            let (t, id) = open(path)?;
            let rows = px_tools::export_csv(&t, id, Path::new(&a.pos[1]))?;
            json!({ "scan": query::head(&t), "rows": rows, "file": a.pos[1] })
        }
        _ => {
            let root = full(path.unwrap())?;
            if px_core::norm(&root).len() != 2 {
                return usage(tr!("Podaj cały dysk, np. C:", "Give a whole drive, e.g. C:"));
            }
            let p = px_tools::BenchProgress::default();
            let r = with_progress(
                &p.cancel,
                || {
                    trf!(
                        "Test {root}: {}",
                        "Testing {root}: {}",
                        output::test_name(&format!(
                            "{:?}",
                            px_tools::TESTS[(p.step.load(Ordering::Relaxed) as usize).min(5)]
                        ))
                    )
                },
                || px_tools::bench(&root, !a.full, &p),
            )?;
            json!({ "root": root, "access_ms": r.access_ms, "results": px_tools::TESTS.iter().zip(r.mbs).map(|(t, m)| json!({ "test": format!("{t:?}"), "mb_per_s": m })).collect::<Vec<_>>() })
        }
    };
    let code = (cmd == "plan" && value["errors"] != 0) as i32;
    if a.json {
        out!("{value}");
        return Ok(code);
    }
    output::show(cmd, &value);
    Ok(code)
}
