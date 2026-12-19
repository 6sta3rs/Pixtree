//! Czas, identyfikatory, teksty od agenta i jego nazwa.
use px_core::tr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
/// Nowy identyfikator, rosnący w czasie i bezpieczny jako nazwa pliku.
pub fn new_id() -> String {
    static N: AtomicU32 = AtomicU32::new(0);
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    format!("p{ms:x}-{:x}-{:x}", std::process::id(), N.fetch_add(1, Ordering::Relaxed))
}
/// Tekst od agenta do pokazania w jednej linii: bez znaków sterujących i odwracających kierunek pisma, najwyżej `max` znaków.
pub fn clean(s: &str, max: usize) -> String {
    let ok = |c: &char| {
        !c.is_control()
            && !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    let s = s.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(ok).collect::<String>();
    let s = s.trim();
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max.saturating_sub(1)).collect::<String>() + "…"
    }
}

/// Nazwa agenta, który się nie przedstawił, w bieżącym języku.
pub fn unknown_agent() -> &'static str {
    tr!("nieznany agent", "unknown agent")
}
/// Czy to ten sam agent: "nieznany agent" zapisany przed zmianą języka to dalej ten sam.
pub fn same_agent(a: &str, b: &str) -> bool {
    fn one(s: &str) -> &str {
        if s == "unknown agent" {
            "nieznany agent"
        } else {
            s
        }
    }
    one(a) == one(b)
}
