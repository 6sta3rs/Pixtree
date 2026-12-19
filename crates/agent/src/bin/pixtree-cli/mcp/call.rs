//! Wywołanie narzędzia: zgoda użytkownika, sprawdzenie argumentów i odpowiedź.
use super::{
    err, ok,
    schema::{check, tools},
    text, Bad, Server,
};
use px_agent::{clean, Access};
use px_core::{tr, trf};
use serde_json::{json, Value};

impl Server {
    pub(super) fn call(&mut self, id: Value, p: &Value) -> Option<Value> {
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
                px_agent::log(
                    &who,
                    &trf!(
                        "{show}: odmowa, agent nie może zmieniać plików",
                        "{show}: refused, an agent cannot change files"
                    ),
                    true,
                );
                return Some(ok(id, text(format!("Refused: there is no tool '{show}'. Agents cannot delete, move or execute anything in pixtree. Use propose_changes (reason + list of changes); the user will approve or reject it in the pixtree window."), true)));
            }
            px_agent::log(&who, &trf!("{show}: nieznane narzędzie", "{show}: unknown tool"), true);
            return Some(err(id, -32602, &format!("Unknown tool: {show}")));
        };
        let planning = matches!(name, "plan_show" | "plan_check" | "propose_changes" | "answer_note");
        let c = px_agent::config();
        let no = if c.access == Access::Off {
            Some(("Agent access to pixtree is turned off.", tr!("dostęp wyłączony", "access turned off")))
        } else if c.blocked.iter().any(|b| px_agent::same_agent(&b.trim().to_lowercase(), &who.to_lowercase())) {
            Some(("The user has blocked this agent in pixtree.", tr!("agent zablokowany", "agent blocked")))
        } else if c.paused {
            Some(("The user has paused agent access to pixtree.", tr!("dostęp wstrzymany", "access paused")))
        } else if planning && c.access == Access::SearchOnly {
            Some((
                "Agents may only search in pixtree; plans and proposals are turned off.",
                tr!("dozwolone tylko szukanie", "only search allowed"),
            ))
        } else {
            None
        };
        if let Some((en, pl)) = no {
            px_agent::log(&who, &trf!("{show}: odmowa, {pl}", "{show}: refused, {pl}"), true);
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
                px_agent::log(&who, &trf!("{name}: błąd: {}", "{name}: error: {}", pl.as_ref().unwrap_or(&e)), true);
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
}
