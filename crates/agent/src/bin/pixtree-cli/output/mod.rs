//! Wyniki w konsoli, po ludzku.
mod tree;

use px_core::{data_dir, fmt_dec, fmt_num, tr, trf, trn};
use serde_json::Value;
use std::io::Write;
use tree::{num, s, show_rows, show_tree};

pub(crate) fn test_name(t: &str) -> &str {
    match t {
        "SeqRead" => tr!("odczyt ciągły", "sequential read"),
        "SeqWrite" => tr!("zapis ciągły", "sequential write"),
        "Rand1M" => tr!("odczyt losowy 1 MB", "random read 1 MB"),
        "Rand64K" => tr!("odczyt losowy 64 KB", "random read 64 KB"),
        "Rand4K" => tr!("odczyt losowy 4 KB", "random read 4 KB"),
        _ => tr!("zapis losowy 4 KB", "random write 4 KB"),
    }
}
pub(crate) fn show(cmd: &str, v: &Value) {
    let rows = || v["results"].as_array().into_iter().flatten();
    match cmd {
        "uwagi" => {
            let v = v.as_array().map_or(&[][..], |x| &x[..]);
            if v.is_empty() {
                out!("{}", tr!("Brak uwag.", "No notes."))
            }
            for n in v {
                out!("{}  [{}]\n  {}", s(&n["path"]), s(&n["id"]), s(&n["text"]));
                if !s(&n["answer"]).is_empty() {
                    out!("  {} {}", "agent:", s(&n["answer"]))
                }
            }
        }
        "dyski" => {
            for d in v.as_array().into_iter().flatten() {
                let hw = [&d["label"], &d["fs"], &d["bus"], &d["model"]]
                    .map(s)
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                let line = trf!(
                    "{:<4} wolne {:>9} z {:>9}  zajęte {:>3}%  {hw}",
                    "{:<4} free {:>9} of {:>9}  used {:>3}%  {hw}",
                    s(&d["root"]),
                    s(&d["free"]),
                    s(&d["total"]),
                    d["used_percent"]
                );
                out!("{line}");
            }
        }
        "skan" => {
            show_tree(v);
            let kind = if v["fast"] == true { tr!("szybki", "fast") } else { tr!("zwykły", "normal") };
            let denied = if v["denied_folders"] != 0 {
                trf!(", folderów bez dostępu: {}", ", folders without access: {}", v["denied_folders"])
            } else {
                String::new()
            };
            let secs = fmt_dec(v["seconds"].to_string());
            out!("{}", trf!("Skan {}: {} s{}", "Scan ({}): {} s{}", kind, secs, denied));
            if v["saved"].is_string() {
                out!("{}", trf!("Zapisano: {}", "Saved: {}", s(&v["saved"])))
            }
        }
        "drzewo" => show_tree(v),
        "szukaj" => {
            show_rows(v);
            let m = v["matches"].as_u64().unwrap_or(0);
            let shown = if v["shown"] != v["matches"] {
                trf!(", pokazano {} (więcej: -n)", ", showing {} (more: -n)", v["shown"])
            } else {
                String::new()
            };
            let word = trn!(m, "trafienie", "trafienia", "trafień"; "match", "matches");
            out!("{}", trf!("{} {word}, razem {}{shown}", "{} {word}, total {}{shown}", fmt_num(m), s(&v["size"])));
        }
        "typy" => {
            for r in rows() {
                out!(
                    "{:>10}  {:>11}  {}",
                    s(&r["size"]),
                    num(&r["files"]),
                    if s(&r["ext"]).is_empty() { tr!("(bez rozszerzenia)", "(no extension)") } else { s(&r["ext"]) }
                )
            }
        }
        "najwieksze" => show_rows(v),
        "duplikaty" => {
            for g in rows() {
                let p = g["paths"].as_array().unwrap();
                let line =
                    trf!("{} × {}, do odzyskania {}", "{} × {}, can free {}", p.len(), s(&g["size"]), s(&g["wasted"]));
                out!("{line}");
                for x in p {
                    out!("    {}", s(x))
                }
            }
            let g = v["groups"].as_u64().unwrap_or(0);
            let word = trn!(g, "grupa", "grupy", "grup"; "group", "groups");
            out!("{}", trf!("{} {word}, do odzyskania {}", "{} {word}, can free {}", fmt_num(g), s(&v["wasted"])));
        }
        "plan" => {
            let o = v["operations"].as_u64().unwrap_or(0);
            out!("{} {}", fmt_num(o), trn!(o, "operacja", "operacje", "operacji"; "operation", "operations"));
            for (k, l) in [
                ("move", tr!("przeniesienie", "move")),
                ("copy", tr!("kopiowanie", "copy")),
                ("rename", tr!("zmiana nazwy", "rename")),
                ("delete", tr!("usunięcie", "delete")),
                ("new_folder", tr!("nowy folder", "new folder")),
            ] {
                let x = &v["summary"][k];
                if x["operations"] != 0 {
                    out!(
                        "  {l}: {}{}",
                        x["operations"],
                        if x["bytes"] != 0 { format!(", {}", s(&x["size"])) } else { String::new() }
                    )
                }
            }
            let p = v["problems"].as_array().unwrap();
            for x in p {
                out!(
                    "{}: {}{}",
                    if x["level"] == "error" { tr!("BŁĄD", "ERROR") } else { tr!("Uwaga", "Warning") },
                    x["item"]
                        .as_u64()
                        .and_then(|i| Some(format!("{}: ", s(&v["items"].get(i as usize)?["path"]))))
                        .unwrap_or_default(),
                    s(&x["problem"])
                )
            }
            if p.is_empty() {
                out!("{}", tr!("Bez uwag.", "No problems."))
            }
            out!(
                "{}",
                tr!(
                    "Niczego nie wykonano. Plan uruchamia się w oknie pixtree.",
                    "Nothing was run. A plan is run in the pixtree window."
                )
            );
        }
        "csv" => out!("{}", trf!("Zapisano {} wierszy: {}", "Saved {} rows: {}", num(&v["rows"]), s(&v["file"]))),
        _ => {
            for r in rows() {
                out!(
                    "{:<20} {:>9}",
                    test_name(s(&r["test"])),
                    r["mb_per_s"]
                        .as_f64()
                        .map_or(tr!("pominięto", "skipped").into(), |m| fmt_dec(format!("{m:.1} MB/s")))
                );
            }
            if let Some(a) = v["access_ms"].as_f64() {
                out!("{:<20} {:>9}", tr!("czas dostępu", "access time"), fmt_dec(format!("{a:.2} ms")))
            }
        }
    }
    if cmd == "skan" && v["saved"].is_null() {
        let dir = data_dir().display().to_string();
        eprintln!(
            "{}",
            trf!(
                "Wynik nie został zapisany (--zapisz). Folder danych: {}",
                "The result was not saved (--save). Data folder: {}",
                dir
            )
        )
    }
}
