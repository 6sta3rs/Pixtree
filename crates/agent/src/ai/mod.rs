//! Modele AI do czatu z uwagami: Twoje subskrypcje (claude, codex, gemini), LM Studio i klucze API.
mod keys;
mod run;
#[cfg(test)]
mod tests;

pub use keys::{delete_key, key, set_key};
use px_core::{tr, trf};
use run::{exec, http, which};
use serde_json::{json, Value};
use std::path::Path;

/// (id, nazwa, adres czatu). Wszyscy poza Anthropic mówią protokołem OpenAI.
pub const PROVIDERS: [(&str, &str, &str); 4] = [
    ("anthropic", "Anthropic", "https://api.anthropic.com/v1/messages"),
    ("openai", "OpenAI", "https://api.openai.com/v1/chat/completions"),
    ("google", "Google", "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"),
    ("openrouter", "OpenRouter", "https://openrouter.ai/api/v1/chat/completions"),
];
const LMS: &str = "http://localhost:1234/v1";
/// Logo przy modelu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logo {
    Claude,
    Gpt,
    Gemini,
    Lms,
    Key,
}
#[derive(Clone, Debug, Default)]
pub struct Status {
    pub claude: Option<String>,
    pub codex: Option<String>,
    pub gemini: Option<String>,
    /// modele wczytane w LM Studio
    pub lms: Vec<String>,
    /// (dostawca, jego modele) dla zapisanych kluczy
    pub keys: Vec<(String, Vec<String>)>,
}
#[derive(Clone, Debug)]
pub struct Model {
    /// np. "claude:sonnet", "codex:", "lms:qwen3", "api:openai:gpt-4.1"
    pub id: String,
    pub name: String,
    pub via: String,
    pub logo: Logo,
}
/// Co jest zainstalowane i zalogowane. Trwa do kilku sekund (where.exe, LM Studio, listy modeli).
pub fn detect() -> Status {
    let lms = http(&format!("{LMS}/models"), &[], None, 2).ok().map(|s| ids(&s)).unwrap_or_default();
    let keys = PROVIDERS.iter().filter_map(|(p, ..)| key(p).map(|k| (p.to_string(), provider_models(p, &k)))).collect();
    Status { claude: which("claude"), codex: which("codex"), gemini: which("gemini"), lms, keys }
}
fn ids(s: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(s).unwrap_or_default();
    let skip = ["embed", "tts", "whisper", "dall", "image", "audio", "moderation", "realtime", "transcri", "search"];
    let mut out: Vec<String> = v["data"]
        .as_array()
        .map(|a| a.iter().filter_map(|m| m["id"].as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    out.retain(|m| !skip.iter().any(|s| m.contains(s)));
    out.truncate(8);
    out
}
fn auth(p: &str, k: &str) -> Vec<String> {
    if p == "anthropic" {
        vec![format!("x-api-key: {k}"), "anthropic-version: 2023-06-01".into()]
    } else {
        vec![format!("Authorization: Bearer {k}")]
    }
}
/// Adres listy modeli dostawcy: z adresu czatu ".../v1/chat/completions" albo ".../v1/messages" robi ".../v1/models".
fn models_url(p: &str) -> Option<String> {
    let chat = PROVIDERS.iter().find(|x| x.0 == p)?.2;
    let base = chat.strip_suffix("/chat/completions").or(chat.strip_suffix("/messages"))?;
    Some(format!("{base}/models"))
}
fn provider_models(p: &str, k: &str) -> Vec<String> {
    let Some(url) = models_url(p) else { return vec![] };
    http(&url, &auth(p, k), None, 10).map(|s| ids(&s)).unwrap_or_default()
}
/// Odpowiedź OpenRouter na pytanie o klucz: dane klucza ma tylko prawdziwy klucz, zły dostaje `error`.
fn key_known(body: &str) -> bool {
    serde_json::from_str::<Value>(body).is_ok_and(|v| v["data"].is_object())
}
/// Sprawdza klucz: zwraca liczbę dostępnych modeli albo błąd dostawcy.
pub fn test_key(p: &str, k: &str) -> Result<usize, String> {
    // lista modeli OpenRouter jest publiczna, więc nic nie mówi o kluczu
    let known = p != "openrouter" || key_known(&http("https://openrouter.ai/api/v1/key", &auth(p, k), None, 10)?);
    let n = if known { provider_models(p, k).len() } else { 0 };
    if n == 0 {
        Err(tr!("Dostawca nie przyjął klucza albo nie ma modeli.", "The provider rejected the key or has no models.")
            .into())
    } else {
        Ok(n)
    }
}
pub fn models(s: &Status) -> Vec<Model> {
    let m = |id: &str, name: &str, via: &str, logo| Model { id: id.into(), name: name.into(), via: via.into(), logo };
    let mut v = vec![];
    if s.claude.is_some() {
        let via = tr!("subskrypcja", "subscription");
        v.push(m("claude:opus", "Claude Opus 5.5", via, Logo::Claude));
        v.push(m("claude:sonnet", "Claude Sonnet 5.5", via, Logo::Claude));
        v.push(m("claude:haiku", "Claude Haiku 5.5", via, Logo::Claude));
    }
    if s.codex.is_some() {
        v.push(m("codex:", "ChatGPT (Codex)", tr!("subskrypcja", "subscription"), Logo::Gpt));
    }
    if s.gemini.is_some() {
        v.push(m("gemini:", "Gemini", tr!("konto Google", "Google account"), Logo::Gemini));
    }
    for x in &s.lms {
        v.push(m(&format!("lms:{x}"), x, tr!("LM Studio, lokalnie", "LM Studio, local"), Logo::Lms));
    }
    for (p, list) in &s.keys {
        let name = PROVIDERS.iter().find(|x| x.0 == p).map_or("", |x| x.1);
        for x in list {
            v.push(m(&format!("api:{p}:{x}"), x, &trf!("klucz {}", "{} key", name), Logo::Key))
        }
    }
    v
}
/// Jedno pytanie do modelu. Dla subskrypcji Claude podpina pixtree przez MCP (tylko narzędzia do czytania).
pub fn ask(model: &str, prompt: &str) -> Result<String, String> {
    let r = ask_raw(model, prompt)?;
    if r.trim().is_empty() {
        return Err(tr!("pusta odpowiedź modelu", "the model returned nothing").into());
    }
    Ok(r)
}
/// Argumenty dla Claude Code. Czat czyta i proponuje, więc nie dostaje żadnych wbudowanych narzędzi (pliki, polecenia, sieć)
/// ani obcych serwerów MCP: tylko narzędzia pixtree do czytania, jeśli `cli` jest na miejscu.
fn claude_args(model: &str, cli: Option<&Path>) -> Vec<String> {
    let mut a: Vec<String> = ["-p", "--model", model, "--output-format", "text", "--tools", "", "--strict-mcp-config"]
        .map(String::from)
        .into();
    if let Some(c) = cli {
        let cfg = json!({ "mcpServers": { "pixtree": { "command": c, "args": ["mcp"] } } });
        let ro = ["tree", "find", "file_types", "largest_files", "plan_show", "list_drives"];
        a.extend(["--mcp-config".into(), cfg.to_string(), "--allowedTools".into()]);
        a.push(ro.map(|t| format!("mcp__pixtree__{t}")).join(","))
    }
    a
}
/// Zasada dla Gemini CLI: żadnych narzędzi. 999 to najwyższy priorytet, więc wygrywa ze zgodami z ustawień użytkownika.
const GEMINI_NO_TOOLS: &str = "[[rule]]\ntoolName = \"*\"\ndecision = \"deny\"\npriority = 999\n";
fn ask_raw(model: &str, prompt: &str) -> Result<String, String> {
    let (kind, rest) = model.split_once(':').unwrap_or((model, ""));
    let need = |w: Option<String>, n: &str| w.ok_or_else(|| trf!("Nie znalazłem programu {}", "Cannot find {}", n));
    match kind {
        "claude" => {
            let cli = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("pixtree-cli.exe")));
            let a = claude_args(rest, cli.as_deref().filter(|c| c.exists()));
            exec(&need(which("claude"), "claude")?, &a, prompt)
        }
        "codex" => {
            let f = std::env::temp_dir().join(format!("pixtree-codex-{}.txt", crate::new_id()));
            let a = ["exec", "--skip-git-repo-check", "--sandbox", "read-only", "-o", &f.display().to_string(), "-"]
                .map(String::from)
                .to_vec();
            let r = exec(&need(which("codex"), "codex")?, &a, prompt);
            let out = std::fs::read_to_string(&f).ok();
            let _ = std::fs::remove_file(&f);
            r.map(|so| out.filter(|s| !s.trim().is_empty()).unwrap_or(so))
        }
        "gemini" => {
            let exe = need(which("gemini"), "gemini")?;
            let f = std::env::temp_dir().join(format!("pixtree-gemini-{}.toml", crate::new_id()));
            std::fs::write(&f, GEMINI_NO_TOOLS).map_err(|e| e.to_string())?;
            let a = ["-p", "Answer the text above.", "--policy", &f.display().to_string()].map(String::from);
            let r = exec(&exe, &a, prompt);
            let _ = std::fs::remove_file(&f);
            r
        }
        "lms" => chat_openai(&format!("{LMS}/chat/completions"), &[], rest, prompt),
        "api" => {
            let unknown = || tr!("Nieznany model", "Unknown model").to_string();
            let (p, m) = rest.split_once(':').ok_or_else(unknown)?;
            let k = key(p).ok_or(tr!("Brak klucza API", "No API key"))?;
            let url = PROVIDERS.iter().find(|x| x.0 == p).ok_or_else(unknown)?.2;
            if p == "anthropic" {
                // w limicie mieści się też myślenie modelu; więcej wymagałoby odpowiedzi strumieniem
                let b = json!({ "model": m, "max_tokens": 16000, "messages": [{ "role": "user", "content": prompt }] });
                answer(&http(url, &auth(p, &k), Some(&b.to_string()), 300)?)
            } else {
                chat_openai(url, &auth(p, &k), m, prompt)
            }
        }
        _ => Err(tr!("Nieznany model", "Unknown model").into()),
    }
}
fn chat_openai(url: &str, h: &[String], model: &str, prompt: &str) -> Result<String, String> {
    let b = json!({ "model": model, "messages": [{ "role": "user", "content": prompt }] });
    answer(&http(url, h, Some(&b.to_string()), 300)?)
}
/// Tekst odpowiedzi z JSON-u dostawcy (protokół OpenAI albo Anthropic), a gdy go nie ma, błąd dostawcy.
/// Niedokończona odpowiedź też jest błędem: urwana lista zmian wyglądałaby na całą.
fn answer(body: &str) -> Result<String, String> {
    let r: Value = serde_json::from_str(body).map_err(|_| {
        // np. strona HTML od proxy zamiast JSON-u
        trf!("Niezrozumiała odpowiedź: {}", "Unreadable reply: {}", body.chars().take(200).collect::<String>())
    })?;
    let c = &r["choices"][0];
    match c["finish_reason"].as_str().or(r["stop_reason"].as_str()) {
        Some("length" | "max_tokens" | "model_context_window_exceeded") => {
            return Err(tr!(
                "Odpowiedź modelu była za długa i urwała się. Poproś o mniej zmian naraz.",
                "The model's answer was too long and got cut off. Ask for fewer changes at a time."
            )
            .into())
        }
        Some("content_filter" | "refusal") => {
            return Err(tr!("Model odmówił dokończenia odpowiedzi.", "The model declined to finish the answer.").into())
        }
        _ => {}
    }
    // Anthropic odsyła listę bloków; przed tekstem bywa np. blok "thinking"
    let blocks = r["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "text");
    let text = match c["message"]["content"].as_str() {
        Some(t) if c["error"].is_null() => t.to_string(),
        _ => blocks.filter_map(|b| b["text"].as_str()).collect(),
    };
    match text.trim() {
        t if !t.is_empty() => Ok(t.to_string()),
        _ => Err(r["error"]["message"]
            .as_str()
            .or(r["error"].as_str())
            .or(c["error"]["message"].as_str())
            .unwrap_or(tr!("pusta odpowiedź modelu", "the model returned nothing"))
            .chars()
            .take(300)
            .collect()),
    }
}
