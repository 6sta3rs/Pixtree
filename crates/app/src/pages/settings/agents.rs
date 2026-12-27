//! Zakładka Agenci.
use super::*;
use crate::icons::Ic;
use eframe::egui::{Painter, Ui};

pub(super) fn tab(a: &mut App, ui: &Ui, p: &Painter, x: f32, e: f32, mut y: f32) {
    let opt = options(p, x, e);
    use px_agent::Access::*;
    let c = a.acfg.clone();
    let v = match c.access {
        PlanAndSearch => 0,
        SearchOnly => 1,
        Off => 2,
    };
    let mut n = c.clone();
    if let Some(i) = opt(
        ui,
        &mut y,
        tr!("Agenci przez MCP", "Agents via MCP"),
        tr!("Wykonanie planu zawsze zatwierdzasz Ty", "Only you can approve running the plan"),
        &[tr!("szukanie i plan", "search and plan"), tr!("tylko szukanie", "search only"), tr!("wyłączone", "off")],
        v,
    ) {
        n.access = [PlanAndSearch, SearchOnly, Off][i]
    }
    if let Some(i) = opt(
        ui,
        &mut y,
        tr!("Praca agentów", "Agent activity"),
        tr!("Wstrzymany agent dostaje odmowę", "A paused agent gets refused"),
        &[tr!("włączona", "on"), tr!("wstrzymana", "paused")],
        c.paused as usize,
    ) {
        n.paused = i == 1
    }
    y += 16.0;
    tb(p, x, y, tr!("Jak podłączyć agenta", "How to connect an agent"), WH, 13.0);
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.join("pixtree-cli.exe")))
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let cmd = format!("claude mcp add pixtree -- \"{exe}\" mcp");
    let b = r4(x, y + 18.0, (e - x).min(900.0), 30.0);
    boxed(p, b, PAN, EDGE);
    tm(p, b.left() + 12.0, b.center().y, &cmd, TX, 12.0, b.width() - 120.0);
    if button(ui, r4(b.right() - 92.0, b.top() + 4.0, 86.0, 22.0), tr!("Kopiuj", "Copy"), Some(Ic::Copy), St::Plain) {
        ui.ctx().copy_text(cmd)
    }
    t(
        p,
        x,
        y + 64.0,
        tr!(
            "Ten sam program działa w terminalu: pixtree-cli --help",
            "The same program works in a terminal: pixtree-cli --help"
        ),
        DIM,
        11.0,
    );
    y += 96.0;
    tb(p, x, y, tr!("Zablokowani agenci", "Blocked agents"), WH, 13.0);
    y += 24.0;
    if c.blocked.is_empty() {
        t(p, x, y, tr!("Brak.", "None."), DIM, 12.0);
    }
    for f in &c.blocked {
        t(p, x + 24.0, y, crate::panels::agent_name(f), TX, 12.0);
        if cross(ui, x + 6.0, y, f, &trf!("Odblokuj: {f}", "Unblock: {f}")) {
            a.cmds.push(Cmd::Block(f.clone()))
        }
        y += 22.0
    }
    if n != c {
        match px_agent::set_config(&n) {
            Ok(()) => a.acfg = n,
            Err(e) => a.note(tr!("Agenci", "Agents"), &e, true),
        }
    }
}
