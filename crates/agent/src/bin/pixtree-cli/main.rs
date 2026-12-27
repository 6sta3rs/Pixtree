//! Konsolowa wersja pixtree i serwer MCP dla agentów.
/// Jak println!, ale zamknięty odbiorca (`| head`) nie kończy programu błędem.
macro_rules! out { ($($a:tt)*) => { if writeln!(std::io::stdout(), $($a)*).is_err() { std::process::exit(0) } } }

mod args;
mod commands;
mod help;
mod mcp;
mod ops;
mod output;
mod query;
mod scanning;

use args::Fail;
use px_core::{data_dir, lang, trf};
use serde_json::Value;
use std::io::Write;

/// Język jak w oknie: pole `lang` w okno.json (0 system, 1 polski, 2 angielski), bez niego język Windows.
fn set_language() {
    let file = std::fs::read(data_dir().join("okno.json")).ok();
    let choice = file.and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|v| v["lang"].as_u64());
    lang::set(choice.and_then(|n| n.try_into().ok()).unwrap_or(lang::SYSTEM));
}

/// Samo słowo `help` albo `pomoc` to polecenie tylko na początku: dalej może być szukaną nazwą.
fn wants_help(v: &[String]) -> bool {
    v.first().is_none_or(|a| matches!(a.as_str(), "pomoc" | "help"))
        || v.iter().any(|a| matches!(a.as_str(), "--help" | "-h" | "/?"))
}

fn main() {
    set_language();
    let mut v: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if wants_help(&v) {
        out!("{}", help::help());
        std::process::exit(if v.is_empty() { 2 } else { 0 });
    }
    let cmd = v.remove(0);
    std::process::exit(match commands::run(&cmd, v) {
        Ok(c) => c,
        Err(Fail::Error(e)) => {
            eprintln!("{}", trf!("Błąd: {e}", "Error: {e}"));
            1
        }
        Err(Fail::Usage(e)) => {
            eprintln!("{}", trf!("{e}\nPomoc: pixtree-cli --help", "{e}\nHelp: pixtree-cli --help"));
            2
        }
    });
}
