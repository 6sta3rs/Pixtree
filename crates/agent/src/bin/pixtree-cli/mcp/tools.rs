//! Obsługa narzędzi czytających skan i składających propozycje.
use super::{Bad, Server, MAX_PENDING};
use crate::{ops, query};
use px_agent::clean;
use px_core::{data_dir, fmt_size, tr, trf, trn, Tree, ROOT};
use serde_json::{json, Value};
use std::sync::Arc;

impl Server {
    /// Wynik dla agenta i krótki opis do dziennika.
    pub(super) fn tool(&mut self, name: &str, a: &Value, who: &str) -> Result<(Value, String), Bad> {
        let s = |k: &str| a[k].as_str().unwrap_or("").trim();
        let n = |k: &str, d: u64| a[k].as_u64().unwrap_or(d) as usize;
        Ok(match name {
            "list_drives" => (json!({ "drives": query::drives() }), tr!("lista dysków", "drive list").into()),
            "tree" => {
                let (t, id, p) = self.at(s("path"))?;
                (query::tree(&t, id, n("limit", 30), n("depth", 1), 200), p)
            }
            "find" => {
                let (t, id, _) = self.at(s("path"))?;
                let v = query::find(&t, id, s("query"), n("limit", 50))?;
                let d = trf!("{} (trafień: {})", "{} (matches: {})", s("query"), v["matches"]);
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
                let d = trf!("{} operacji", "{} operations", plan.ops.len());
                (ops::plan_json(&plan, &mut self.store, n("limit", 100))?, d)
            }
            "plan_check" => {
                let c = ops::parse(&a["operations"], &mut self.store)?;
                let d =
                    trf!("{} operacji, problemów: {}", "{} operations, problems: {}", c.items.len(), c.problems.len());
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
                let pending = px_agent::proposals().iter().filter(|p| px_agent::same_agent(&p.who, who)).count();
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
                        Some(trf!(
                            "odrzucono, błędów: {}",
                            "rejected, errors: {}",
                            c.problems.iter().filter(|p| p.error).count()
                        )),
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
                let word = trn!(p.items.len() as u64, "zmiana", "zmiany", "zmian"; "change", "changes");
                let d = format!("{} {word}, {}", p.items.len(), fmt_size(c.bytes()));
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
                    json!({ "waiting": all.iter().filter(|p| px_agent::same_agent(&p.who, who)).map(wait).collect::<Vec<_>>(),
                        "decided": px_agent::recent_closed(who, 10).iter().map(done).collect::<Vec<_>>() })
                };
                (v, if id.is_empty() { tr!("moje propozycje", "my proposals").into() } else { id.into() })
            }
            "list_notes" => {
                let v = px_agent::notes();
                let d = trf!("uwagi: {}", "notes: {}", v.len());
                // język odpowiedzi i nazw z zakładki Język w oknie (okno.json), jak w czacie pixtree
                let set: Value = std::fs::read(px_core::data_dir().join("okno.json"))
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or_default();
                let n = |k: &str, d: u64| set[k].as_u64().unwrap_or(d) as u8;
                let (en, naming) = px_agent::chat_langs(n("ai_lang", 0), n("ai_names", 3), px_core::lang::en());
                (
                    json!({ "notes": v, "waiting": v.iter().filter(|n| n.answer.is_empty()).count(),
                        "reply_language": if en { "English" } else { "Polish" }, "naming": naming }),
                    d,
                )
            }
            "answer_note" => {
                let n = px_agent::answer_note(s("id"), s("answer"))?;
                (json!({ "id": n.id, "path": n.path, "answer": n.answer }), n.path)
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
}
