//! Serwer MCP po stdio: JSON-RPC 2.0, jedna wiadomość na wiersz. Na stdout trafia wyłącznie protokół.
//! Agent może czytać skan i PROPONOWAĆ zmiany. Niczego nie usuwa, nie przenosi i nie wykonuje.
mod call;
mod protocol;
mod scan_job;
mod schema;
mod tools;

use crate::query;
use px_core::Tree;
use px_scan::Progress;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};

pub(super) const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
pub(super) const INSTRUCTIONS: &str = "pixtree analyses disk usage on this Windows PC. Start with list_drives; if a drive has no recent scan call scan, then use tree, find, file_types and largest_files, which read the saved scan instantly. You cannot delete, move or execute anything: call propose_changes with a reason, and the user approves or rejects the proposal in the pixtree window. Check the decision with proposal_status. The user can leave notes on folders (e.g. \"bad name, rename to X\"): read them with list_notes, propose the fix, then report with answer_note.";
pub(super) const WAIT: u64 = 45; // niektórzy klienci (Codex) zrywają wywołanie po 60 s
pub(super) const MAX_PENDING: usize = 20;

/// Wspólne z wątkiem czytającym stdin.
#[derive(Default)]
pub(super) struct Shared {
    pub(super) eof: AtomicBool,
    pub(super) cancelled: Mutex<Vec<Value>>,
}
impl Shared {
    pub(super) fn take(&self, id: &Value) -> bool {
        let mut c = self.cancelled.lock().unwrap();
        let n = c.len();
        c.retain(|x| x != id);
        c.len() < n
    }
}
/// Skan w tle: wywołanie może skończyć czekanie wcześniej, a następne `scan` odbiera wynik.
pub(super) struct Job {
    pub(super) root: String,
    pub(super) p: Arc<Progress>,
    pub(super) h: std::thread::JoinHandle<Result<Arc<Tree>, String>>,
}
#[derive(Default)]
pub(super) struct Server {
    pub(super) who: Option<String>,
    pub(super) store: query::Store,
    pub(super) job: Option<Job>,
    pub(super) mine: Vec<String>,
    pub(super) sh: Arc<Shared>,
}

/// Tekst dla agenta i, gdy ma być inny, dla dziennika w oknie.
pub(super) struct Bad(pub(super) String, pub(super) Option<String>);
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

pub(super) fn send(v: &Value) {
    let mut o = std::io::stdout().lock();
    let _ = o.write_all((v.to_string() + "\n").as_bytes()).and_then(|_| o.flush());
}
pub(super) fn err(id: Value, code: i64, msg: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": msg } })
}
pub(super) fn ok(id: Value, r: Value) -> Value {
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

pub(super) fn text(s: String, bad: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": s }], "isError": bad })
}
