//! Czat bez rozmowy: gotowe pytania albo podłączenie AI.
use crate::commands::AiCmd;
use crate::{commands::*, icons::Ic, state::*, widgets::*};
use eframe::egui::{self, Rect, Sense, Ui};

/// Pytania na jedno kliknięcie.
pub(super) fn starters(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter();
    t(
        p,
        r.left(),
        r.top() + 10.0,
        tr!("Wybierz pytanie albo napisz własne", "Pick a question or write your own"),
        DIM,
        12.0,
    );
    let mut y = r.top() + 28.0;
    for q in [
        tr!("Co mogę tu bezpiecznie usunąć?", "What can I safely delete here?"),
        tr!("Co przenieść na inny dysk?", "What should I move to another drive?"),
        tr!("Dlaczego ten folder jest duży?", "Why is this folder so big?"),
    ] {
        let b = r4(r.left(), y, r.width(), 30.0);
        let re = ui.interact(b, ui.scope_id().with(("starter", y as i32)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, q));
        boxed(p, b, if re.hovered() { SELB } else { BTN }, if re.hovered() { GD } else { EDGE });
        t(p, b.left() + 12.0, b.center().y, q, WH, 12.0);
        if re.clicked() && a.chat_busy.is_none() {
            a.cmds.push(Cmd::Ai(AiCmd::Ask(q.into())))
        }
        y += 36.0
    }
    let l = tr!("AI tylko proponuje. O każdej zmianie decydujesz Ty.", "AI only suggests. You decide on every change.");
    t(p, r.left(), y + 10.0, l, DIM, 11.0);
}
/// Nie ma żadnego AI: co można podłączyć i dwa przyciski. `full`: razem z opisem. Zwraca y pod przyciskami.
pub(super) fn connect(a: &mut App, ui: &Ui, r: Rect, full: bool) -> f32 {
    let p = ui.painter();
    let mut y = r.top();
    if full {
        let l = tr!("Czat używa programu AI, który już masz.", "The chat uses an AI program you already have.");
        tb(p, r.left(), y + 10.0, l, WH, 12.0);
        y += 36.0;
        for (n, s) in [
            (
                tr!("Claude, ChatGPT albo Gemini", "Claude, ChatGPT or Gemini"),
                tr!("program Claude Code, Codex lub Gemini CLI", "the program Claude Code, Codex or Gemini CLI"),
            ),
            ("LM Studio", tr!("działa na tym komputerze, bez konta", "runs on this computer, no account")),
            (tr!("Klucz API", "API key"), tr!("płacisz dostawcy za użycie", "you pay the provider for use")),
        ] {
            ic(p, Ic::Agent, r.left() + 7.0, y + 4.0, DIM, 1.0);
            t(p, r.left() + 24.0, y, n, WH, 12.0);
            t(p, r.left() + 24.0, y + 16.0, s, DIM, 11.0);
            y += 40.0
        }
    }
    let w = (r.width() - 8.0) / 2.0;
    if button(ui, r4(r.left(), y, w, 26.0), tr!("Połącz AI…", "Connect AI…"), None, St::Primary) {
        a.cmds.push(Cmd::Settings(5))
    }
    let again = tr!("Sprawdź ponownie", "Check again");
    if button(ui, r4(r.left() + w + 8.0, y, w, 26.0), again, Some(Ic::Refresh), St::Plain) {
        a.cmds.push(Cmd::Ai(AiCmd::Detect))
    }
    y + 38.0
}
