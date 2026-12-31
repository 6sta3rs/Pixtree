//! Panele pływające nad ekranem.
mod agents;
mod chat;
mod chat_empty;
mod import;
mod plan;
mod plans;
mod talk;

pub(crate) use agents::agent_name;
pub use agents::agents;
pub(crate) use plan::{pinned, plan_panel, PLAN_W};
pub(crate) use {chat::chat, chat::chat_width, import::import_box, plans::plans_popup};

use crate::icons::Ic;
use crate::widgets::*;
use px_plan::Kind;

/// Ikona i kolor zmiany na listach propozycji i planu.
fn look(k: Kind) -> (Ic, eframe::egui::Color32) {
    match k {
        Kind::Delete => (Ic::Cross, RM),
        Kind::Rename => (Ic::Edit, RN),
        Kind::NewDir => (Ic::Plus, AD),
        _ => (Ic::Move, MV),
    }
}
/// Ostatni człon ścieżki, a dla całego dysku jego litera.
fn leaf(p: &str) -> &str {
    let p = p.trim_end_matches('\\');
    p.rsplit('\\').next().unwrap_or(p)
}
/// Ile pozycji się nie zmieściło i ile z nich to usunięcia: tych nie wolno przemilczeć.
fn more(n: usize, del: usize) -> String {
    let l = trf!("i {n} więcej", "and {n} more");
    if del == 0 {
        return l;
    }
    l + &trf!(
        ", w tym {del} {}",
        ", {del} {} among them",
        trn!(del as u64, "usunięcie", "usunięcia", "usunięć"; "deletion", "deletions")
    )
}
