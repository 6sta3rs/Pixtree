//! Zmiany podane przez agenta: czytanie, sprawdzanie ścieżek i rozmiary. Niczego nie wykonuje.
use crate::query::{self, Store};
use px_agent::{clean, Item};
use px_core::{data_dir, fmt_size, inside, norm, Tree, ROOT};
use px_plan::{Issue, Kind, Level, Op, Plan};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

pub const MAX: usize = 1000;

/// Ścieżka od agenta -> "C:\\folder\\plik". Tylko zwykłe ścieżki z literą dysku: adres sieciowy kazałby Windows
/// zalogować się do obcego serwera, a "..", "\\\\?\\" czy kropka na końcu omijałyby ochronę folderów systemowych.
pub fn drive_path(p: &str) -> Result<String, String> {
    let s = p.trim().replace('/', "\\");
    let show = clean(p, 200);
    let b = s.as_bytes();
    if b.len() < 2 || !b[0].is_ascii_alphabetic() || b[1] != b':' || (b.len() > 2 && b[2] != b'\\') {
        return Err(format!("'{show}': expected an absolute path with a drive letter, such as C:\\folder"));
    }
    let parts: Vec<&str> = s[2..].split('\\').filter(|c| !c.is_empty()).collect();
    for c in &parts {
        if c.ends_with(['.', ' '])
            || c.starts_with(' ')
            || c.contains(['<', '>', ':', '"', '|', '?', '*'])
            || clean(c, usize::MAX) != **c
        {
            return Err(format!("'{show}': '{}' is not a valid file or folder name", clean(c, 60)));
        }
    }
    Ok(format!("{}:\\{}", (b[0] as char).to_ascii_uppercase(), parts.join("\\")))
}
/// Powód odmowy zmiany `path` (usunięcie, przeniesienie, zapis w środku): system, cały dysk albo pliki pixtree.
fn refuse(path: &str) -> Option<String> {
    let exe = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf()));
    let own: Vec<String> =
        [Some(data_dir()), exe].into_iter().flatten().map(|p| p.to_string_lossy().into_owned()).collect();
    px_plan::protected(path, &own)
}

fn dir_of(p: &str) -> &str {
    p.rsplit_once('\\').map_or("", |x| x.0)
}

pub struct Problem {
    pub item: Option<usize>,
    pub error: bool,
    pub text: String,
}
#[derive(Default)]
pub struct Checked {
    pub items: Vec<Item>,
    pub problems: Vec<Problem>,
}
impl Checked {
    pub fn blocked(&self) -> bool {
        self.problems.iter().any(|p| p.error)
    }
    /// Usuwane i przenoszone bajty.
    pub fn bytes(&self) -> u64 {
        self.items.iter().map(|i| i.size).sum()
    }
    /// Najwyżej 50, błędy najpierw.
    pub fn problems_json(&self) -> Value {
        let mut v: Vec<_> = self.problems.iter().collect();
        v.sort_by_key(|p| !p.error);
        v.iter().take(50).map(|p| json!({ "item": p.item, "path": p.item.and_then(|i| Some(&self.items.get(i)?.op.src)), "level": if p.error { "error" } else { "warning" }, "problem": p.text })).collect()
    }
}
pub fn problem(i: &Issue) -> Problem {
    Problem {
        item: i.op,
        error: i.level == Level::Error,
        text: if i.text.is_empty() { i.title.clone() } else { format!("{}: {}", i.title, i.text) },
    }
}

/// Zapisane skany potrzebne do sprawdzenia tych operacji.
pub fn trees(ops: &[Op], store: &mut Store) -> Vec<Arc<Tree>> {
    let mut v: Vec<Arc<Tree>> = vec![];
    for p in ops.iter().flat_map(|o| [&o.src, &o.dst]).filter(|p| !p.is_empty()) {
        if !v.iter().any(|t| inside(p, &t.root)) {
            v.extend(store.covering(p))
        }
    }
    v
}

/// `v` przeszło już sprawdzenie według schematu z tools/list.
pub fn parse(v: &Value, store: &mut Store) -> Result<Checked, String> {
    let mut c = Checked::default();
    for (i, x) in v.as_array().into_iter().flatten().enumerate() {
        let s = |k: &str| x[k].as_str().unwrap_or("").trim();
        let mut bad = |text: String| c.problems.push(Problem { item: Some(i), error: true, text });
        let kind = match s("action") {
            "move" => Kind::Move,
            "copy" => Kind::Copy,
            "rename" => Kind::Rename,
            "delete" => Kind::Delete,
            _ => Kind::NewDir,
        };
        let src = drive_path(s("path")).unwrap_or_else(|e| {
            bad(e);
            String::new()
        });
        let mut dst = String::new();
        let d = s("destination");
        if matches!(kind, Kind::Delete | Kind::NewDir) {
            if !d.is_empty() {
                bad("destination is not allowed for this action".into())
            }
        } else if d.is_empty() {
            bad("destination is required for this action".into())
        } else if !src.is_empty() {
            let full = if kind == Kind::Rename && !d.contains(['\\', '/', ':']) {
                Path::new(&src).with_file_name(d).to_string_lossy().into_owned()
            } else {
                d.into()
            };
            dst = drive_path(&full).unwrap_or_else(|e| {
                bad(e);
                String::new()
            });
        }
        // kopiowanie nie rusza źródła, więc wolno kopiować także z chronionych miejsc
        if !src.is_empty() && kind != Kind::Copy {
            if let Some(r) = refuse(&src) {
                bad(format!("protected: {r}"))
            }
        }
        if !src.is_empty() && kind != Kind::NewDir && std::fs::symlink_metadata(&src).is_err() {
            bad("no such file or folder on disk".into())
        }
        if !dst.is_empty() {
            if kind == Kind::Rename && norm(dir_of(&dst)) != norm(dir_of(&src)) {
                bad("rename must stay in the same folder; use move".into())
            }
            if let Some(r) = refuse(&dst) {
                bad(format!("destination is protected: {r}"))
            }
        }
        c.items.push(Item { op: Op { kind, src, dst, task: String::new() }, size: 0, why: clean(s("why"), 300) });
    }
    if c.blocked() {
        return Ok(c);
    }

    let ops: Vec<Op> = c.items.iter().map(|i| i.op.clone()).collect();
    let t = trees(&ops, store);
    let gone: HashMap<String, usize> =
        ops.iter().enumerate().filter(|(_, o)| o.kind == Kind::Delete).map(|(i, o)| (norm(&o.src), i)).collect();
    for (i, o) in ops.iter().enumerate() {
        // inaczej te same bajty policzyłyby się dwa razy
        if let Some(j) = Path::new(&o.src).ancestors().skip(1).find_map(|a| gone.get(&norm(&a.to_string_lossy()))) {
            c.problems.push(Problem {
                item: Some(i),
                error: true,
                text: format!("this is inside the folder deleted by item {j}"),
            });
        }
        if o.kind == Kind::NewDir {
            continue;
        }
        c.items[i].size = match t.iter().find_map(|t| Some(t.get(t.find(&o.src)?).size)) {
            Some(b) => b,
            None => {
                // powstało po skanie albo skanu nie ma: policz na żywo
                c.problems.push(Problem {
                    item: Some(i),
                    error: false,
                    text: "not in the saved scan, measured directly".into(),
                });
                match std::fs::symlink_metadata(&o.src) {
                    Ok(m) if m.is_dir() => query::scan(&o.src, &Default::default()).map_or(0, |t| t.get(ROOT).size),
                    m => m.map_or(0, |m| m.len()),
                }
            }
        };
    }
    let r: Vec<&Tree> = t.iter().map(|t| &**t).collect();
    let issues = Plan { ops, tasks: vec![] }.validate(&r);
    c.problems.extend(issues.iter().map(problem));
    Ok(c)
}

pub fn plan_json(p: &Plan, store: &mut Store, limit: usize) -> Value {
    let t = trees(&p.ops, store);
    let r: Vec<&Tree> = t.iter().map(|t| &**t).collect();
    let issues = p.validate(&r);
    let size = |o: &Op| r.iter().find_map(|t| Some(t.get(t.find(&o.src)?).size));
    let sum = |k: Kind| {
        let b: u64 = p.ops.iter().filter(|o| o.kind == k).filter_map(size).sum();
        json!({ "operations": p.ops.iter().filter(|o| o.kind == k).count(), "bytes": b, "size": fmt_size(b) })
    };
    json!({
        "operations": p.ops.len(),
        "summary": { "move": sum(Kind::Move), "copy": sum(Kind::Copy), "rename": sum(Kind::Rename), "delete": sum(Kind::Delete), "new_folder": sum(Kind::NewDir) },
        "tasks": p.tasks.iter().map(|(i, t)| json!({ "id": i, "title": t })).collect::<Vec<_>>(),
        "errors": issues.iter().filter(|i| i.level == Level::Error).count(),
        "problems": issues.iter().take(limit).map(|i| { let p = problem(i); json!({ "item": p.item, "level": if p.error { "error" } else { "warning" }, "problem": p.text }) }).collect::<Vec<_>>(),
        "shown": p.ops.len().min(limit),
        "items": p.ops.iter().take(limit).map(|o| {
            let mut v = json!({ "action": match o.kind { Kind::Move => "move", Kind::Copy => "copy", Kind::Rename => "rename", Kind::Delete => "delete", Kind::NewDir => "new_folder" }, "path": o.src });
            if !o.dst.is_empty() { v["destination"] = o.dst.clone().into() }
            if !o.task.is_empty() { v["task"] = o.task.clone().into() }
            if let Some(b) = size(o) { v["bytes"] = b.into(); v["size"] = fmt_size(b).into() }
            v
        }).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn paths_that_could_bypass_protection() {
        for p in [
            "",
            "x",
            "C:x",
            "\\\\srv\\share",
            "\\\\?\\C:\\Windows",
            "\\Windows",
            "C:\\a\\..\\Windows",
            "C:\\Windows.",
            "C:\\Windows \\x",
            "C:\\a:b",
            "C:\\a*",
            "C:\\a\u{202e}b",
            "1:\\a",
        ] {
            assert!(drive_path(p).is_err(), "{p}");
        }
        assert_eq!(drive_path("c:/Ala ma\\\\kota/").unwrap(), "C:\\Ala ma\\kota");
        assert_eq!(drive_path("d:").unwrap(), "D:\\");
        let home = std::env::temp_dir().join(format!("px-agent-ops-{}", std::process::id()));
        std::env::set_var("PIXTREE_HOME", &home);
        assert!(
            refuse("C:\\").is_some()
                && refuse(&data_dir().to_string_lossy()).is_some()
                && refuse(&data_dir().parent().unwrap().to_string_lossy()).is_some()
        );
        std::fs::remove_dir_all(home).unwrap();
    }
}
