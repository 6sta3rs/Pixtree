//! Wiadomości JSON-RPC: powitanie, lista narzędzi i przekazanie wywołania.
use super::{err, id_ok, ok, schema::tools, Server, INSTRUCTIONS, VERSIONS};
use px_agent::clean;
use px_core::tr;
use serde_json::{json, Value};

impl Server {
    pub(super) fn message(&mut self, v: Value) -> Option<Value> {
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
                let who = if who.is_empty() { px_agent::unknown_agent().into() } else { who };
                px_agent::log(&who, tr!("połączono", "connected"), false);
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
}
