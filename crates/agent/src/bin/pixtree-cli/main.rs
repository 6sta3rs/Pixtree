//! Konsolowa wersja pixtree i serwer MCP dla agentów.
mod mcp;
mod ops;
mod query;

use px_core::{data_dir, fmt_num, fmt_size, plural, store, Id, Tree, ROOT};
use serde_json::{json, Value};
use std::io::{IsTerminal, Write};
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;

const HELP: &str = "pixtree-cli: miejsce na dysku w konsoli i dla agentów

Użycie: pixtree-cli <polecenie> [opcje]

  dyski                                lista dysków                         (drives)
  skan <dysk|folder> [--szybki] [--zapisz]   skan; --zapisz zachowuje wynik (scan, --fast, --save)
  drzewo <ścieżka> [-n N] [--glebokosc G]    zawartość od największej       (tree, --depth)
  szukaj <zapytanie> [--w <folder>] [-n N]   *.mp4  >1GB  <10MB  ext:zip  dir:  file:   (find, --in)
  typy [ścieżka] [-n N]                miejsce według typu pliku            (types)
  najwieksze [ścieżka] [-n N]          największe pliki                     (largest)
  duplikaty <ścieżka> [--min 1MB]      identyczne pliki                     (dups)
  plan <plik>                          sprawdza plan, niczego nie wykonuje  (plan)
  csv <dysk|folder> <plik.csv>         eksport                              (csv)
  test <dysk> [--pelny]                szybkość dysku, zapisuje plik próbny (bench, --full)
  mcp                                  serwer MCP dla agentów (stdio)

  --json    wynik dla programów        --help    ta pomoc

Polecenia czytają zapisany skan, jeśli jest (podają jego wiek), a inaczej skanują.
Zapytanie ze znakiem < lub > weź w cudzysłów.
Kod wyjścia: 0 dobrze, 1 błąd albo plan z błędami, 2 złe polecenie.";

/// Jak println!, ale zamknięty odbiorca (`| head`) nie kończy programu błędem.
macro_rules! out { ($($a:tt)*) => { if writeln!(std::io::stdout(), $($a)*).is_err() { std::process::exit(0) } } }

static STOP: AtomicBool = AtomicBool::new(false);
/// Ctrl+C prosi o przerwanie, żeby test dysku zdążył usunąć plik próbny; drugie kończy od razu.
fn catch_ctrl_c() {
    extern "system" fn h(_: u32) -> i32 {
        !STOP.swap(true, Ordering::Relaxed) as i32
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleCtrlHandler(h: extern "system" fn(u32) -> i32, add: i32) -> i32;
    }
    unsafe { SetConsoleCtrlHandler(h, 1) };
}
/// Uruchamia `work` w tle i co chwilę pokazuje postęp na stderr. `cancel` dostaje Ctrl+C.
fn with_progress<T: Send>(cancel: &AtomicBool, line: impl Fn() -> String, work: impl FnOnce() -> T + Send) -> T {
    catch_ctrl_c();
    let tty = std::io::stderr().is_terminal();
    std::thread::scope(|s| {
        let h = s.spawn(work);
        let mut i = 0u32;
        while !h.is_finished() {
            std::thread::sleep(Duration::from_millis(20));
            if STOP.load(Ordering::Relaxed) {
                cancel.store(true, Ordering::Relaxed)
            }
            i += 1;
            if i % if tty { 10 } else { 250 } == 0 {
                if tty {
                    eprint!("\r\x1b[K{}", line())
                } else {
                    eprintln!("{}", line())
                }
            }
        }
        if tty {
            eprint!("\r\x1b[K")
        }
        h.join().unwrap_or_else(|_| {
            eprintln!("Błąd programu");
            std::process::exit(1)
        })
    })
}

struct Args {
    pos: Vec<String>,
    json: bool,
    n: Option<usize>,
    depth: usize,
    within: Option<String>,
    min: u64,
    fast: bool,
    save: bool,
    full: bool,
}
enum Fail {
    Usage(String),
    Error(String),
}
impl From<String> for Fail {
    fn from(s: String) -> Self {
        Fail::Error(s)
    }
}
type Res = Result<i32, Fail>;
fn usage<T>(s: impl Into<String>) -> Result<T, Fail> {
    Err(Fail::Usage(s.into()))
}

/// "1MB", "1,5 gb", "4096"
fn size_arg(s: &str) -> Option<u64> {
    let t = s.trim().to_uppercase().replace(',', ".");
    let i = t.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(t.len());
    let k = match t[i..].trim() {
        "" | "B" => 0,
        "KB" | "K" => 1,
        "MB" | "M" => 2,
        "GB" | "G" => 3,
        "TB" | "T" => 4,
        _ => return None,
    };
    Some((t[..i].parse::<f64>().ok()? * 1024f64.powi(k)) as u64)
}
fn args(v: Vec<String>, allowed: &[&str]) -> Result<Args, Fail> {
    let mut a = Args {
        pos: vec![],
        json: false,
        n: None,
        depth: 1,
        within: None,
        min: 1 << 20,
        fast: false,
        save: false,
        full: false,
    };
    let mut it = v.into_iter();
    while let Some(x) = it.next() {
        let key = match x.as_str() {
            "--fast" => "--szybki",
            "--save" => "--zapisz",
            "--depth" => "--glebokosc",
            "--in" => "--w",
            "--full" => "--pelny",
            k => k,
        }
        .to_string();
        if !key.starts_with('-') || key.len() < 2 {
            a.pos.push(x);
            continue;
        }
        if key != "--json" && !allowed.contains(&key.as_str()) {
            return usage(format!("Nieznana opcja: {x}"));
        }
        let mut val = || it.next().ok_or_else(|| Fail::Usage(format!("Opcja {x} wymaga wartości")));
        let num = |s: String| {
            s.parse::<usize>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| Fail::Usage(format!("Opcja {x} wymaga liczby większej od zera")))
        };
        match key.as_str() {
            "--json" => a.json = true,
            "-n" => a.n = Some(num(val()?)?),
            "--glebokosc" => a.depth = num(val()?)?,
            "--w" => a.within = Some(val()?),
            "--min" => {
                let s = val()?;
                a.min = size_arg(&s).ok_or_else(|| Fail::Usage(format!("Nie rozumiem rozmiaru: {s}")))?
            }
            "--szybki" => a.fast = true,
            "--zapisz" => a.save = true,
            _ => a.full = true,
        }
    }
    Ok(a)
}

/// Ścieżka użytkownika jako pełna, bez wymagania, żeby istniała. "C:" to cały dysk, nie bieżący folder na nim.
fn full(p: &str) -> Result<String, Fail> {
    let p = if p.len() == 2 && p.ends_with(':') { format!("{p}\\") } else { p.into() };
    let s = std::path::absolute(&p).map_err(|e| format!("{p}: {e}"))?.to_string_lossy().into_owned();
    Ok(if px_core::norm(&s).len() == 2 { s.to_uppercase() } else { s.trim_end_matches('\\').into() })
}
fn scan(root: &str, fast: bool) -> Result<Tree, Fail> {
    if !Path::new(root).is_dir() {
        return Err(format!("Nie ma takiego folderu: {root}").into());
    }
    let p = px_scan::Progress::default();
    let line = || {
        format!(
            "Skanuję {root}: {} plików, {}",
            fmt_num(p.files.load(Ordering::Relaxed)),
            fmt_size(p.bytes.load(Ordering::Relaxed))
        )
    };
    let r = with_progress(&p.cancel, line, || {
        if fast {
            px_scan::scan(root, px_scan::Mode::Fast, &p)
        } else {
            query::scan(root, &p)
        }
    });
    Ok(r?)
}
/// Zapisany skan obejmujący `path` albo nowy. Wiek zapisu idzie na stderr, żeby nie mieszać się z wynikiem.
fn open(path: Option<&str>) -> Result<(Arc<Tree>, Id), Fail> {
    let mut st = query::Store::default();
    let path = path.map(full).transpose()?;
    let saved = match &path {
        Some(p) => st.covering(p),
        None => st.newest(),
    };
    if let Some(t) = saved {
        let id = match &path {
            Some(p) => t.find(p),
            None => Some(ROOT),
        };
        match id {
            Some(id) => {
                eprintln!("Zapisany skan {} sprzed {}", t.root, query::age(&t));
                return Ok((t, id));
            }
            None => eprintln!("Tego folderu nie ma w zapisanym skanie, skanuję go teraz"),
        }
    }
    let root = path.unwrap_or_else(|| std::env::var("SystemDrive").unwrap_or("C:".into()) + "\\");
    Ok((Arc::new(scan(&root, false)?), ROOT))
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn num(v: &Value) -> String {
    fmt_num(v.as_u64().unwrap_or(0))
}
/// "Dysk: 12,0 GB" i dzieci z wcięciem.
fn show_tree(v: &Value) {
    fn kids(v: &Value, ind: usize) {
        for k in v["children"].as_array().into_iter().flatten() {
            let pad = "  ".repeat(ind);
            if k["omitted"].is_u64() {
                out!("{:>10}  {:>11}  {pad}… i {} więcej", s(&k["size"]), "", num(&k["omitted"]));
                continue;
            }
            let dir = k["dir"] == true;
            let extra = if k["denied"] == true {
                "  (brak dostępu)"
            } else if k["link"] == true {
                "  (dowiązanie)"
            } else if k["cloud_only"] == true {
                "  (w chmurze)"
            } else {
                ""
            };
            out!(
                "{:>10}  {:>11}  {pad}{}{}{extra}",
                s(&k["size"]),
                if dir { num(&k["files"]) } else { String::new() },
                s(&k["name"]),
                if dir { "\\" } else { "" }
            );
            kids(k, ind + 1);
        }
    }
    out!("{}  {}, plików: {}", s(&v["path"]), s(&v["size"]), num(&v["files"]));
    out!("{:>10}  {:>11}  nazwa", "rozmiar", "pliki");
    kids(v, 0);
}
fn show_rows(v: &Value) {
    for r in v["results"].as_array().into_iter().flatten() {
        out!("{:>10}  {}{}", s(&r["size"]), s(&r["path"]), if r["dir"] == true { "\\" } else { "" })
    }
}

fn main() {
    let mut v: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if v.is_empty() || v.iter().any(|a| matches!(a.as_str(), "--help" | "-h" | "/?" | "pomoc" | "help")) {
        out!("{HELP}");
        std::process::exit(if v.is_empty() { 2 } else { 0 });
    }
    let cmd = v.remove(0);
    std::process::exit(match run(&cmd, v) {
        Ok(c) => c,
        Err(Fail::Error(e)) => {
            eprintln!("Błąd: {e}");
            1
        }
        Err(Fail::Usage(e)) => {
            eprintln!("{e}\nPomoc: pixtree-cli --help");
            2
        }
    });
}

fn run(cmd: &str, v: Vec<String>) -> Res {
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
        "mcp" => ("mcp", &[], 0, 0),
        x => return usage(format!("Nieznane polecenie: {x}")),
    };
    let a = args(v, opts)?;
    if a.pos.len() < min {
        return usage(format!("Polecenie {cmd}: za mało argumentów"));
    }
    if a.pos.len() > max {
        return usage(format!("Polecenie {cmd}: za dużo argumentów (ścieżkę ze spacją weź w cudzysłów)"));
    }
    let path = a.pos.first().map(String::as_str);
    let n = a.n.unwrap_or(30);
    let value = match cmd {
        "mcp" => return Ok(mcp::run()),
        "dyski" => query::drives(),
        "skan" => {
            let root = full(path.unwrap())?;
            let t = scan(&root, a.fast)?;
            let mut v = query::summary(&t);
            if a.save {
                let p = store::snapshot_path(&root);
                t.save(&p).map_err(|e| format!("Nie udało się zapisać skanu: {e}"))?;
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
                format!(
                    "Porównuję pliki: {} z {}",
                    fmt_size(p.done.load(Ordering::Relaxed)),
                    fmt_size(p.total.load(Ordering::Relaxed))
                )
            };
            let g = with_progress(&p.cancel, line, || px_tools::duplicates(&t, id, a.min, &p));
            if STOP.load(Ordering::Relaxed) {
                return Err("przerwano".to_string().into());
            }
            let waste = |g: &Vec<Id>| t.get(g[0]).size * (g.len() as u64 - 1);
            let all: u64 = g.iter().map(waste).sum();
            json!({ "scan": query::head(&t), "groups": g.len(), "wasted_bytes": all, "wasted": fmt_size(all), "results": g.iter().take(n).map(|g| json!({
                "bytes": t.get(g[0]).size, "size": fmt_size(t.get(g[0]).size), "wasted_bytes": waste(g), "wasted": fmt_size(waste(g)), "paths": g.iter().map(|&i| t.path(i)).collect::<Vec<_>>() })).collect::<Vec<_>>() })
        }
        "plan" => {
            let f = Path::new(path.unwrap());
            ops::plan_json(&px_plan::Plan::load(f)?, &mut query::Store::default(), a.n.unwrap_or(usize::MAX))
        }
        "csv" => {
            if Path::new(&a.pos[1]).exists() {
                return Err(format!("Plik już istnieje, podaj inną nazwę: {}", a.pos[1]).into());
            }
            let (t, id) = open(path)?;
            let rows = px_tools::export_csv(&t, id, Path::new(&a.pos[1]))?;
            json!({ "scan": query::head(&t), "rows": rows, "file": a.pos[1] })
        }
        _ => {
            let root = full(path.unwrap())?;
            if px_core::norm(&root).len() != 2 {
                return usage("Podaj cały dysk, np. C:");
            }
            let p = px_tools::BenchProgress::default();
            let r = with_progress(
                &p.cancel,
                || {
                    format!(
                        "Test {root}: {}",
                        test_name(&format!("{:?}", px_tools::TESTS[(p.step.load(Ordering::Relaxed) as usize).min(5)]))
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
    show(cmd, &value);
    Ok(code)
}

fn test_name(t: &str) -> &str {
    match t {
        "SeqRead" => "odczyt ciągły",
        "SeqWrite" => "zapis ciągły",
        "Rand1M" => "odczyt losowy 1 MB",
        "Rand64K" => "odczyt losowy 64 KB",
        "Rand4K" => "odczyt losowy 4 KB",
        _ => "zapis losowy 4 KB",
    }
}
fn show(cmd: &str, v: &Value) {
    let rows = || v["results"].as_array().into_iter().flatten();
    match cmd {
        "dyski" => {
            for d in v.as_array().into_iter().flatten() {
                let hw = [&d["label"], &d["fs"], &d["bus"], &d["model"]]
                    .map(s)
                    .into_iter()
                    .filter(|x| !x.is_empty())
                    .collect::<Vec<_>>()
                    .join(", ");
                out!(
                    "{:<4} wolne {:>9} z {:>9}  zajęte {:>3}%  {hw}",
                    s(&d["root"]),
                    s(&d["free"]),
                    s(&d["total"]),
                    d["used_percent"]
                );
            }
        }
        "skan" => {
            show_tree(v);
            out!(
                "Skan {}: {} s{}",
                if v["fast"] == true { "szybki" } else { "zwykły" },
                v["seconds"].to_string().replace('.', ","),
                if v["denied_folders"] != 0 {
                    format!(", folderów bez dostępu: {}", v["denied_folders"])
                } else {
                    String::new()
                }
            );
            if v["saved"].is_string() {
                out!("Zapisano: {}", s(&v["saved"]))
            }
        }
        "drzewo" => show_tree(v),
        "szukaj" => {
            show_rows(v);
            let m = v["matches"].as_u64().unwrap_or(0);
            out!(
                "{} {}, razem {}{}",
                fmt_num(m),
                plural(m, "trafienie", "trafienia", "trafień"),
                s(&v["size"]),
                if v["shown"] != v["matches"] {
                    format!(", pokazano {} (więcej: -n)", v["shown"])
                } else {
                    String::new()
                }
            );
        }
        "typy" => {
            for r in rows() {
                out!(
                    "{:>10}  {:>11}  {}",
                    s(&r["size"]),
                    num(&r["files"]),
                    if s(&r["ext"]).is_empty() { "(bez rozszerzenia)" } else { s(&r["ext"]) }
                )
            }
        }
        "najwieksze" => show_rows(v),
        "duplikaty" => {
            for g in rows() {
                let p = g["paths"].as_array().unwrap();
                out!("{} × {}, do odzyskania {}", p.len(), s(&g["size"]), s(&g["wasted"]));
                for x in p {
                    out!("    {}", s(x))
                }
            }
            let g = v["groups"].as_u64().unwrap_or(0);
            out!("{} {}, do odzyskania {}", fmt_num(g), plural(g, "grupa", "grupy", "grup"), s(&v["wasted"]));
        }
        "plan" => {
            let o = v["operations"].as_u64().unwrap_or(0);
            out!("{} {}", fmt_num(o), plural(o, "operacja", "operacje", "operacji"));
            for (k, l) in [
                ("move", "przeniesienie"),
                ("copy", "kopiowanie"),
                ("rename", "zmiana nazwy"),
                ("delete", "usunięcie"),
                ("new_folder", "nowy folder"),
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
                    if x["level"] == "error" { "BŁĄD" } else { "Uwaga" },
                    x["item"]
                        .as_u64()
                        .and_then(|i| Some(format!("{}: ", s(&v["items"].get(i as usize)?["path"]))))
                        .unwrap_or_default(),
                    s(&x["problem"])
                )
            }
            if p.is_empty() {
                out!("Bez uwag.")
            }
            out!("Niczego nie wykonano. Plan uruchamia się w oknie pixtree.");
        }
        "csv" => out!("Zapisano {} wierszy: {}", num(&v["rows"]), s(&v["file"])),
        _ => {
            for r in rows() {
                out!(
                    "{:<20} {:>9}",
                    test_name(s(&r["test"])),
                    r["mb_per_s"].as_f64().map_or("pominięto".into(), |m| format!("{m:.1} MB/s").replace('.', ","))
                );
            }
            if let Some(a) = v["access_ms"].as_f64() {
                out!("{:<20} {:>9}", "czas dostępu", format!("{a:.2} ms").replace('.', ","))
            }
        }
    }
    if cmd == "skan" && v["saved"].is_null() {
        eprintln!("Wynik nie został zapisany (--zapisz). Folder danych: {}", data_dir().display())
    }
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn sizes_and_args() {
        assert_eq!(
            (size_arg("1MB"), size_arg("1,5 kb"), size_arg("7"), size_arg("x"), size_arg("1 łoś")),
            (Some(1 << 20), Some(1536), Some(7), None, None)
        );
        let a = args(["x", "-n", "5", "--depth", "2"].map(String::from).into(), &["-n", "--glebokosc"]).ok().unwrap();
        assert_eq!((a.pos.len(), a.n, a.depth), (1, Some(5), 2));
        assert!(args(vec!["-n".into()], &["-n"]).is_err() && args(vec!["--zle".into()], &[]).is_err());
        assert_eq!(full("c:").ok().unwrap(), "C:\\");
    }
}
