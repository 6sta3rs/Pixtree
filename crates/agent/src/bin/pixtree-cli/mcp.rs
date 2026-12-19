//! Serwer MCP po stdio: JSON-RPC 2.0, jedna wiadomość na wiersz. Na stdout trafia wyłącznie protokół.
//! Agent może czytać skan i PROPONOWAĆ zmiany. Niczego nie usuwa, nie przenosi i nie wykonuje.
use crate::{ops, query};
use px_agent::{clean, Access};
use px_core::{data_dir, fmt_size, store, Tree, ROOT};
use px_scan::Progress;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::time::{Duration, Instant};

const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const INSTRUCTIONS: &str = "pixtree analyses disk usage on this Windows PC. Start with list_drives; if a drive has no recent scan call scan, then use tree, find, file_types and largest_files, which read the saved scan instantly. You cannot delete, move or execute anything: call propose_changes with a reason, and the user approves or rejects the proposal in the pixtree window. Check the decision with proposal_status.";
const WAIT: u64 = 45; // niektórzy klienci (Codex) zrywają wywołanie po 60 s
const MAX_PENDING: usize = 20;

/// Wspólne z wątkiem czytającym stdin.
#[derive(Default)]
struct Shared {
    eof: AtomicBool,
    cancelled: Mutex<Vec<Value>>,
}
impl Shared {
    fn take(&self, id: &Value) -> bool {
        let mut c = self.cancelled.lock().unwrap();
        let n = c.len();
        c.retain(|x| x != id);
        c.len() < n
    }
}
/// Skan w tle: wywołanie może skończyć czekanie wcześniej, a następne `scan` odbiera wynik.
struct Job {
    root: String,
    p: Arc<Progress>,
    h: std::thread::JoinHandle<Result<Arc<Tree>, String>>,
}
#[derive(Default)]
struct Server {
    who: Option<String>,
    store: query::Store,
    job: Option<Job>,
    mine: Vec<String>,
    sh: Arc<Shared>,
}

/// Tekst dla agenta i, gdy ma być inny, dla dziennika w oknie.
struct Bad(String, Option<String>);
impl From<String> for Bad {
    fn from(s: String) -> Self {
        Bad(s, None)
    }
}
impl From<&str> for Bad {
    fn from(s: &str) -> Self {
        Bad(s.into(), None)
    }
}

fn send(v: &Value) {
    let mut o = std::io::stdout().lock();
    let _ = o.write_all((v.to_string() + "\n").as_bytes()).and_then(|_| o.flush());
}
fn err(id: Value, code: i64, msg: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": msg } })
}
fn ok(id: Value, r: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": r })
}

pub fn run() -> i32 {
    let mut s = Server::default();
    let (tx, rx) = mpsc::channel();
    let sh = s.sh.clone();
    std::thread::spawn(move || {
        let mut r = std::io::stdin().lock();
        let mut b = vec![];
        while {
            b.clear();
            r.read_until(b'\n', &mut b).is_ok_and(|n| n > 0)
        } {
            if b.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let Ok(v) = serde_json::from_slice::<Value>(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b)) else {
                send(&err(Value::Null, -32700, "Parse error: each line must be one JSON-RPC message"));
                continue;
            };
            // te dwie wiadomości muszą działać także w trakcie skanu
            if v["method"] == "ping" && v["jsonrpc"] == "2.0" && id_ok(&v["id"]) {
                send(&ok(v["id"].clone(), json!({})));
                continue;
            }
            if v["method"] == "notifications/cancelled" {
                let mut c = sh.cancelled.lock().unwrap();
                if c.len() >= 100 {
                    c.remove(0);
                }
                c.push(v["params"]["requestId"].clone());
                continue;
            }
            if tx.send(v).is_err() {
                break;
            }
        }
        sh.eof.store(true, Ordering::Relaxed);
    });
    for v in rx {
        if let Some(r) = s.message(v) {
            send(&r)
        }
    }
    // klient się rozłączył: przerwij skan, ale pozwól skończyć trwający zapis
    if let Some(j) = s.job {
        j.p.cancel.store(true, Ordering::Relaxed);
        let _ = j.h.join();
    }
    0
}
fn id_ok(id: &Value) -> bool {
    id.is_string() || id.is_number()
}

impl Server {
    fn message(&mut self, v: Value) -> Option<Value> {
        match v {
            Value::Array(a) if a.is_empty() => Some(err(Value::Null, -32600, "Invalid request: empty batch")),
            Value::Array(a) => {
                let r: Vec<Value> = a.into_iter().filter_map(|x| self.single(x)).collect();
                (!r.is_empty()).then(|| r.into())
            }
            v => self.single(v),
        }
    }
    fn single(&mut self, v: Value) -> Option<Value> {
        let id = v.get("id").cloned();
        let Some(m) = v["method"].as_str().filter(|_| v["jsonrpc"] == "2.0") else {
            return Some(err(
                id.filter(id_ok).unwrap_or_default(),
                -32600,
                "Invalid request: expected jsonrpc \"2.0\" and a method",
            ));
        };
        let id = id?; // powiadomienie, także nieznane: bez odpowiedzi
        if !id_ok(&id) {
            return Some(err(Value::Null, -32600, "Invalid request: id must be a string or a number"));
        }
        if self.sh.take(&id) {
            return None;
        }
        Some(match m {
            "initialize" if self.who.is_some() => err(id, -32600, "Already initialized"),
            "initialize" => {
                let p = &v["params"];
                let Some(want) = p["protocolVersion"].as_str() else {
                    return Some(err(id, -32602, "Invalid params: protocolVersion is required"));
                };
                let who = clean(p["clientInfo"]["name"].as_str().unwrap_or(""), 64);
                let who = if who.is_empty() { "nieznany agent".into() } else { who };
                px_agent::log(&who, "połączono", false);
                self.who = Some(who);
                ok(
                    id,
                    json!({ "protocolVersion": VERSIONS.iter().find(|x| **x == want).unwrap_or(&VERSIONS[0]), "capabilities": { "tools": {} },
                    "serverInfo": { "name": "pixtree", "title": "pixtree", "version": env!("CARGO_PKG_VERSION") }, "instructions": INSTRUCTIONS }),
                )
            }
            "ping" => ok(id, json!({})),
            "tools/list" | "tools/call" if self.who.is_none() => {
                err(id, -32002, "Not initialized: send initialize first")
            }
            "tools/list" => ok(id, json!({ "tools": tools() })),
            "tools/call" => return self.call(id, &v["params"]),
            _ => err(id, -32601, &format!("Method not found: {}", clean(m, 80))),
        })
    }
    fn call(&mut self, id: Value, p: &Value) -> Option<Value> {
        let who = self.who.clone().unwrap_or_default();
        let Some(name) = p["name"].as_str() else {
            return Some(err(id, -32602, "Invalid params: tool name is required"));
        };
        let none = json!({});
        let a = p.get("arguments").filter(|a| !a.is_null()).unwrap_or(&none);
        let show = clean(name, 60);
        let Some(tool) = tools().as_array().unwrap().iter().find(|t| t["name"] == name).cloned() else {
            let low = name.to_lowercase();
            if [
                "delete", "remove", "move", "execut", "run", "apply", "rename", "copy", "trash", "recycle", "erase",
                "clean", "unlink", "write", "rm", "mv",
            ]
            .iter()
            .any(|w| low.contains(w))
            {
                px_agent::log(&who, &format!("{show}: odmowa, agent nie może zmieniać plików"), true);
                return Some(ok(id, text(format!("Refused: there is no tool '{show}'. Agents cannot delete, move or execute anything in pixtree. Use propose_changes (reason + list of changes); the user will approve or reject it in the pixtree window."), true)));
            }
            px_agent::log(&who, &format!("{show}: nieznane narzędzie"), true);
            return Some(err(id, -32602, &format!("Unknown tool: {show}")));
        };
        let planning = matches!(name, "plan_show" | "plan_check" | "propose_changes");
        let c = px_agent::config();
        let no = if c.access == Access::Off {
            Some(("Agent access to pixtree is turned off.", "dostęp wyłączony"))
        } else if c.blocked.iter().any(|b| b.trim().to_lowercase() == who.to_lowercase()) {
            Some(("The user has blocked this agent in pixtree.", "agent zablokowany"))
        } else if c.paused {
            Some(("The user has paused agent access to pixtree.", "dostęp wstrzymany"))
        } else if planning && c.access == Access::SearchOnly {
            Some(("Agents may only search in pixtree; plans and proposals are turned off.", "dozwolone tylko szukanie"))
        } else {
            None
        };
        if let Some((en, pl)) = no {
            px_agent::log(&who, &format!("{show}: odmowa, {pl}"), true);
            return Some(ok(
                id,
                text(
                    format!("{en} Only the user can change this, in pixtree settings. Do not retry; tell the user."),
                    true,
                ),
            ));
        }
        let r = check(a, &tool["inputSchema"], "").map_err(Bad::from).and_then(|_| match name {
            "scan" => self.scan(&id, a, &p["_meta"]["progressToken"]),
            _ => self.tool(name, a, &who).map(Some),
        });
        let (v, bad) = match r {
            Ok(None) => return None, // klient anulował wywołanie: protokół nie chce odpowiedzi
            Ok(Some((v, detail))) => {
                px_agent::log(&who, &format!("{name}: {detail}"), false);
                (v.to_string(), false)
            }
            Err(Bad(e, pl)) => {
                px_agent::log(&who, &format!("{name}: błąd: {}", pl.as_ref().unwrap_or(&e)), true);
                (e, true)
            }
        };
        let mut r = text(v, bad);
        // decyzje użytkownika dochodzą do agenta same, przy najbliższym pytaniu
        self.mine.retain(|i| {
            let Some(c) = px_agent::closed(i) else { return true };
            if name != "proposal_status" {
                r["content"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({ "type": "text", "text": format!("User decision on proposal {i}: {}", c.outcome) }));
            }
            false
        });
        Some(ok(id, r))
    }

    /// Wynik dla agenta i krótki opis do dziennika.
    fn tool(&mut self, name: &str, a: &Value, who: &str) -> Result<(Value, String), Bad> {
        let s = |k: &str| a[k].as_str().unwrap_or("").trim();
        let n = |k: &str, d: u64| a[k].as_u64().unwrap_or(d) as usize;
        Ok(match name {
            "list_drives" => (json!({ "drives": query::drives() }), "lista dysków".into()),
            "tree" => {
                let (t, id, p) = self.at(s("path"))?;
                (query::tree(&t, id, n("limit", 30), n("depth", 1), 200), p)
            }
            "find" => {
                let (t, id, _) = self.at(s("path"))?;
                let v = query::find(&t, id, s("query"), n("limit", 50))?;
                let d = format!("{} (trafień: {})", s("query"), v["matches"]);
                (v, d)
            }
            "file_types" => {
                let (t, id, p) = self.at(s("path"))?;
                (query::types(&t, id, n("limit", 30)), p)
            }
            "largest_files" => {
                let (t, id, p) = self.at(s("path"))?;
                (query::largest(&t, id, n("limit", 30)), p)
            }
            "plan_show" => {
                let f = data_dir().join("plan.filemap");
                let plan = if f.exists() { px_plan::Plan::load(&f)? } else { Default::default() };
                let d = format!("{} operacji", plan.ops.len());
                (ops::plan_json(&plan, &mut self.store, n("limit", 100)), d)
            }
            "plan_check" => {
                let c = ops::parse(&a["operations"], &mut self.store)?;
                let d = format!("{} operacji, problemów: {}", c.items.len(), c.problems.len());
                (
                    json!({ "ok": !c.blocked(), "operations": c.items.len(), "bytes": c.bytes(), "size": fmt_size(c.bytes()), "problems": c.problems_json() }),
                    d,
                )
            }
            "propose_changes" => {
                let reason = clean(s("reason"), 500);
                if reason.is_empty() {
                    return Err("reason must not be empty: the user reads it before deciding".into());
                }
                let pending = px_agent::proposals().iter().filter(|p| p.who == who).count();
                if pending >= MAX_PENDING {
                    return Err(format!("{pending} of your proposals are still waiting for the user. Wait for decisions before adding more.").into());
                }
                let c = ops::parse(&a["changes"], &mut self.store)?;
                if c.blocked() {
                    return Err(Bad(
                        format!(
                            "Nothing was proposed. Fix these problems and send the whole list again:\n{}",
                            c.problems_json()
                        ),
                        Some(format!("odrzucono, błędów: {}", c.problems.iter().filter(|p| p.error).count())),
                    ));
                }
                let p = px_agent::Proposal {
                    id: px_agent::new_id(),
                    who: who.into(),
                    reason,
                    when: px_agent::now(),
                    items: c.items.clone(),
                };
                px_agent::submit(&p)?;
                self.mine.push(p.id.clone());
                let d = format!(
                    "{} {}, {}",
                    p.items.len(),
                    px_core::plural(p.items.len() as u64, "zmiana", "zmiany", "zmian"),
                    fmt_size(c.bytes())
                );
                (
                    json!({ "id": p.id, "status": "waiting_for_user", "changes": p.items.len(), "bytes": c.bytes(), "size": fmt_size(c.bytes()), "warnings": c.problems_json(),
                    "note": "Nothing has been changed on disk. The user decides in the pixtree window; check with proposal_status." }),
                    d,
                )
            }
            "proposal_status" => {
                let wait = |p: &px_agent::Proposal| json!({ "id": p.id, "status": "waiting_for_user", "reason": p.reason, "changes": p.items.len(), "created": p.when });
                let done = |c: &px_agent::Closed| json!({ "id": c.id, "status": "decided", "outcome": c.outcome, "decided": c.when });
                let all = px_agent::proposals();
                let id = s("id");
                let v = if !id.is_empty() {
                    // decyzja powstaje przed zniknięciem propozycji, więc sprawdzamy ją na końcu
                    match (all.iter().find(|p| p.id == id), px_agent::closed(id)) {
                        (_, Some(c)) => done(&c),
                        (Some(p), _) => wait(p),
                        _ => return Err(format!("No proposal with id '{}'", clean(id, 64)).into()),
                    }
                } else {
                    json!({ "waiting": all.iter().filter(|p| p.who == who).map(wait).collect::<Vec<_>>(),
                        "decided": px_agent::recent_closed(who, 10).iter().map(done).collect::<Vec<_>>() })
                };
                (v, if id.is_empty() { "moje propozycje".into() } else { id.into() })
            }
            _ => unreachable!("narzędzie z listy bez obsługi: {name}"),
        })
    }
    /// Skan obejmujący `path`; bez ścieżki najnowszy.
    fn at(&mut self, path: &str) -> Result<(Arc<Tree>, px_core::Id, String), Bad> {
        if path.is_empty() {
            let t = self
                .store
                .newest()
                .ok_or("There is no saved scan yet. Call list_drives, then scan with a root such as \"C:\\\".")?;
            let r = t.root.clone();
            return Ok((t, ROOT, r));
        }
        let p = ops::drive_path(path)?;
        let t = self
            .store
            .covering(&p)
            .ok_or_else(|| format!("No saved scan covers {p}. Call scan with root \"{}\" first.", &p[..3]))?;
        let id = t.find(&p).ok_or_else(|| {
            format!(
                "{p} is not in the scan of {} made {} ago. Check the path or call scan again.",
                t.root,
                query::age(&t)
            )
        })?;
        Ok((t, id, p))
    }
    fn scan(&mut self, id: &Value, a: &Value, token: &Value) -> Result<Option<(Value, String)>, Bad> {
        let root = ops::drive_path(a["root"].as_str().unwrap_or(""))?;
        if let Some(j) = &self.job {
            if !j.h.is_finished() && px_core::norm(&j.root) != px_core::norm(&root) {
                return Err(
                    format!("A scan of {} is still running. Wait for it: call scan with that root.", j.root).into()
                );
            }
            if px_core::norm(&j.root) != px_core::norm(&root) {
                self.job = None;
            } // porzucony, gotowy wynik jest już w pliku
        }
        if self.job.is_none() {
            if !std::path::Path::new(&root).is_dir() {
                return Err(format!("{root} is not an existing folder or drive").into());
            }
            let p = Arc::new(Progress::default());
            let (q, r) = (p.clone(), root.clone());
            self.job = Some(Job {
                root: root.clone(),
                p,
                h: std::thread::spawn(move || {
                    let t = query::scan(&r, &q)?;
                    t.save(&store::snapshot_path(&r))
                        .map_err(|e| format!("The scan finished but could not be saved: {e}"))?;
                    Ok(Arc::new(t))
                }),
            });
        }
        let j = self.job.as_ref().unwrap();
        let (end, mut told) =
            (Instant::now() + Duration::from_secs(a["wait_seconds"].as_u64().unwrap_or(WAIT)), Instant::now());
        while !j.h.is_finished() {
            if self.sh.take(id) || self.sh.eof.load(Ordering::Relaxed) {
                j.p.cancel.store(true, Ordering::Relaxed);
                let _ = self.job.take().unwrap().h.join();
                return Ok(None);
            }
            let (files, bytes) = (j.p.files.load(Ordering::Relaxed), j.p.bytes.load(Ordering::Relaxed));
            if Instant::now() >= end {
                return Ok(Some((
                    json!({ "status": "running", "root": j.root, "files_so_far": files, "size_so_far": fmt_size(bytes), "note": "The scan continues in the background. Call scan again with the same root to wait for the result." }),
                    format!("{root} (trwa)"),
                )));
            }
            if !token.is_null() && told.elapsed() > Duration::from_secs(1) {
                told = Instant::now();
                send(
                    &json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": { "progressToken": token, "progress": files, "message": format!("{files} files, {}", fmt_size(bytes)) } }),
                );
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let t = self.job.take().unwrap().h.join().map_err(|_| "The scan failed unexpectedly")??;
        self.store.put(&store::snapshot_path(&root), t.clone());
        let mut v = query::summary(&t);
        v["status"] = "done".into();
        Ok(Some((
            v,
            format!("{root} ({} plików, {})", px_core::fmt_num(t.get(ROOT).files as u64), fmt_size(t.get(ROOT).size)),
        )))
    }
}
fn text(s: String, bad: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": s }], "isError": bad })
}

/// Sprawdza argumenty według schematu, który widzi agent: typy, wymagane pola, zakresy, nieznane nazwy.
fn check(v: &Value, sc: &Value, at: &str) -> Result<(), String> {
    let here = if at.is_empty() { "arguments" } else { at };
    let bad = |m: String| Err(format!("Invalid {here}: {m}"));
    match sc["type"].as_str().unwrap_or("") {
        "object" => {
            let Some(o) = v.as_object() else { return bad("expected an object".into()) };
            for r in sc["required"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                if !o.contains_key(r) {
                    return bad(format!("'{r}' is required"));
                }
            }
            for (k, x) in o {
                let Some(p) = sc["properties"].get(k) else { return bad(format!("unknown field '{}'", clean(k, 40))) };
                check(x, p, &if at.is_empty() { k.clone() } else { format!("{at}.{k}") })?;
            }
        }
        "array" => {
            let Some(a) = v.as_array() else { return bad("expected an array".into()) };
            if a.is_empty() || a.len() as u64 > sc["maxItems"].as_u64().unwrap_or(u64::MAX) {
                return bad(format!("expected 1 to {} items, got {}", sc["maxItems"], a.len()));
            }
            for (i, x) in a.iter().enumerate() {
                check(x, &sc["items"], &format!("{at}[{i}]"))?
            }
        }
        "integer" => match v.as_u64() {
            Some(n) if n >= sc["minimum"].as_u64().unwrap_or(0) && n <= sc["maximum"].as_u64().unwrap_or(u64::MAX) => {}
            _ => return bad(format!("expected an integer from {} to {}", sc["minimum"], sc["maximum"])),
        },
        _ => {
            let Some(s) = v.as_str() else { return bad("expected a string".into()) };
            if let Some(e) = sc["enum"].as_array() {
                if !e.contains(v) {
                    return bad(format!("'{}' is not one of {}", clean(s, 40), sc["enum"]));
                }
            }
        }
    }
    Ok(())
}

fn tools() -> Value {
    let st = |d: &str| json!({ "type": "string", "description": d });
    let int = |d: &str, min: u64, max: u64, def: u64| json!({ "type": "integer", "minimum": min, "maximum": max, "default": def, "description": d });
    let path = || st("Absolute folder path, e.g. \"C:\\\\Users\\\\me\". Omit to use the whole most recent scan.");
    let changes = || {
        json!({ "type": "array", "minItems": 1, "maxItems": ops::MAX, "items": { "type": "object", "required": ["action", "path"], "additionalProperties": false, "properties": {
        "action": { "type": "string", "enum": ["move", "copy", "rename", "delete", "new_folder"], "description": "delete means: to the Recycle Bin, once the user approves" },
        "path": st("Absolute path of the existing file or folder; for new_folder the folder to create"),
        "destination": st("Required for move, copy and rename. move/copy: full path the item will have afterwards (including its own name). rename: the new name, or a full path in the same folder"),
        "why": st("Short reason for this one item, shown to the user next to it") } } })
    };
    let t = |name: &str, title: &str, d: &str, props: Value, req: &[&str], ro: bool| {
        json!({ "name": name, "title": title, "description": d,
        "inputSchema": { "type": "object", "properties": props, "required": req, "additionalProperties": false },
        "annotations": { "readOnlyHint": ro, "destructiveHint": false, "openWorldHint": false } })
    };
    json!([
        t("list_drives", "List drives", "List drives with total and free space, hardware model, and how long ago each was last scanned (null = never).", json!({}), &[], true),
        t("scan", "Scan a drive or folder", "Scan a drive (\"C:\\\") or folder and save the result for the other tools. Only needed when there is no scan or it is too old. A whole drive may take from seconds to a few minutes: if status is \"running\", call scan again with the same root. Returns totals and the largest items. Only reads the disk.",
            json!({ "root": st("Drive root such as \"C:\\\\\" or an absolute folder path"), "wait_seconds": int("How long to wait before returning status \"running\"", 0, 600, WAIT) }), &["root"], true),
        t("tree", "Folder contents by size", "List what is inside a folder, largest first, from the saved scan. Use depth > 1 to see nested folders. Items that did not fit are summed up in an \"omitted\" entry.",
            json!({ "path": path(), "limit": int("Items per folder", 1, 200, 30), "depth": int("Levels to show", 1, 6, 1) }), &[], true),
        t("find", "Find files and folders", "Search names in the saved scan, largest first, with the total size of all matches. Query terms are combined with AND, separated by spaces: a plain word (exact folder name if one exists, otherwise part of a name), *.mp4, >1GB, <10MB, ext:zip, dir:, file:. Example: \"file: *.iso >500MB\". A size alone matches files; for folders use \"dir: >1GB\". A matching folder is returned as one item, without its contents.",
            json!({ "query": st("Search query"), "path": path(), "limit": int("Maximum results", 1, 500, 50) }), &["query"], true),
        t("file_types", "Space by file type", "Total size and file count per file extension, largest first.", json!({ "path": path(), "limit": int("Maximum rows", 1, 200, 30) }), &[], true),
        t("largest_files", "Largest files", "The largest single files.", json!({ "path": path(), "limit": int("Maximum results", 1, 500, 30) }), &[], true),
        t("plan_show", "Show the current plan", "Show the user's current change plan (moves, renames, deletions not executed yet) and the problems found in it.", json!({ "limit": int("Maximum operations to list", 1, 1000, 100) }), &[], true),
        t("plan_check", "Check operations", "Check a list of changes without proposing or storing anything: missing sources, protected paths, conflicts, not enough space.", json!({ "operations": changes() }), &["operations"], true),
        t("propose_changes", "Propose changes to the user", "The only way to get files deleted, moved, copied or renamed. Stores a proposal that the user sees in the pixtree window and approves or rejects; nothing on disk changes when you call this. Protected system paths and nonexistent sources are refused, and then nothing is stored. Explain the reason in the user's language.",
            json!({ "reason": st("Why these changes make sense, one or two sentences for the user"), "changes": changes() }), &["reason", "changes"], false),
        t("proposal_status", "Check proposal decisions", "Whether the user has decided on a proposal and what the outcome was. Without id: all your waiting and recently decided proposals.", json!({ "id": st("Proposal id returned by propose_changes") }), &[], true),
    ])
}
