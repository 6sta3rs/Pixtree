//! Zakładka AI: połączenia (subskrypcje, LM Studio, klucze API), model czatu i okno klucza.
use super::*;
use crate::commands::AiCmd;
use crate::menu::{act, Menu};
use eframe::egui::{self, pos2, Color32, Margin, Order, Painter, Sense, TextEdit, Ui};
use px_agent::ai::{self, Logo, PROVIDERS};

/// Rysuje połączenia i wybór modelu; zwraca y, od którego idą ustawienia agentów MCP.
pub(super) fn section(a: &mut App, ui: &Ui, p: &Painter, x: f32, e: f32, mut y: f32) -> f32 {
    if a.ai.is_none() {
        a.cmds.push(Cmd::Ai(AiCmd::Detect))
    }
    tb(p, x, y, tr!("Połączenia z AI", "AI connections"), WH, 15.0);
    t(p, x, y + 20.0, tr!("Czat z uwagami używa jednego z nich.", "The notes chat uses one of them."), DIM, 12.0);
    if button(ui, r4(e - 110.0, y - 10.0, 110.0, 24.0), tr!("Sprawdź", "Check"), Some(Ic::Refresh), St::Plain) {
        a.cmds.push(Cmd::Ai(AiCmd::Detect))
    }
    y += 40.0;
    let s = a.ai.clone().unwrap_or_default();
    let wait = a.ai.is_none() || a.ai_checking;
    let found = |o: &Option<String>| {
        if wait {
            (tr!("sprawdzam…", "checking…").to_string(), DIM)
        } else if o.is_some() {
            (tr!("zainstalowane", "installed").into(), AD)
        } else {
            (tr!("nie zainstalowane", "not installed").into(), DIM)
        }
    };
    let keys: Vec<String> = s.keys.iter().map(|k| k.0.clone()).collect();
    let cards: [(Logo, &str, String, (String, Color32), String); 5] = [
        (
            Logo::Claude,
            "Claude",
            tr!("Twoja subskrypcja (Claude Code)", "Your subscription (Claude Code)").into(),
            found(&s.claude),
            "Opus 5.5 · Sonnet 5.5 · Haiku 5.5".into(),
        ),
        (
            Logo::Gpt,
            "ChatGPT",
            tr!("Twoja subskrypcja (Codex)", "Your subscription (Codex)").into(),
            found(&s.codex),
            tr!("model z Twojego planu", "your plan's model").into(),
        ),
        (
            Logo::Gemini,
            "Gemini",
            tr!("Konto Google (Gemini CLI)", "Google account (Gemini CLI)").into(),
            found(&s.gemini),
            "npm i -g @google/gemini-cli".into(),
        ),
        (
            Logo::Lms,
            "LM Studio",
            tr!("Lokalnie, localhost:1234", "Local, localhost:1234").into(),
            if wait {
                (tr!("sprawdzam…", "checking…").into(), DIM)
            } else if s.lms.is_empty() {
                (tr!("serwer nie działa", "server not running").into(), DIM)
            } else {
                (trf!("modele: {}", "models: {}", s.lms.len()), AD)
            },
            tr!("nic nie wychodzi z komputera", "nothing leaves your computer").into(),
        ),
        (
            Logo::Key,
            tr!("Klucz API", "API key"),
            "Anthropic, OpenAI, Google, OpenRouter".into(),
            if keys.is_empty() { (tr!("brak kluczy", "no keys").into(), DIM) } else { (keys.join(", "), AD) },
            tr!("płacisz za zużycie u dostawcy", "you pay the provider per use").into(),
        ),
    ];
    let cw = ((e - x - 16.0) / 2.0).floor();
    for (i, (l, n, sub, (st, c), more)) in cards.into_iter().enumerate() {
        let r = r4(x + (i % 2) as f32 * (cw + 16.0), y + (i / 2) as f32 * 82.0, cw, 70.0);
        boxed(p, r, CARD, EDGE);
        logo(p, l, r.left() + 12.0, r.top() + 12.0, 28.0);
        let nx = tb(p, r.left() + 50.0, r.top() + 18.0, n, WH, 13.0);
        tm(p, nx + 10.0, r.top() + 18.0, &sub, DIM, 12.0, r.right() - nx - 20.0);
        fill(p, r4(r.left() + 50.0, r.top() + 37.0, 7.0, 7.0), c);
        t(p, r.left() + 64.0, r.top() + 41.0, &st, c, 12.0);
        tm(p, r.left() + 64.0, r.top() + 58.0, &more, DIM, 11.0, r.width() - 200.0);
        if l == Logo::Key {
            if button(
                ui,
                r4(r.right() - 124.0, r.top() + 38.0, 112.0, 24.0),
                tr!("Dodaj klucz…", "Add key…"),
                None,
                St::Plain,
            ) {
                a.cmds.push(Cmd::Ai(AiCmd::KeyOpen))
            }
            if let Some(k) = keys.first() {
                if button(
                    ui,
                    r4(r.right() - 232.0, r.top() + 38.0, 100.0, 24.0),
                    tr!("Usuń klucz", "Remove key"),
                    None,
                    St::Plain,
                ) {
                    a.cmds.push(Cmd::Ai(AiCmd::KeyDelete(k.clone())))
                }
            }
        }
    }
    y += 3.0 * 82.0 + 8.0;
    tb(p, x, y, tr!("Model w czacie", "Chat model"), WH, 15.0);
    let mb = r4(x, y + 18.0, 420.0, 28.0);
    let re = ui.interact(mb, ui.scope_id().with("aim"), Sense::click());
    re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, tr!("Model w czacie", "Chat model")));
    boxed(p, mb, BG, if re.hovered() { WH } else { EDGE2 });
    if let Some(m) = a.chat_model() {
        logo(p, m.logo, mb.left() + 5.0, mb.top() + 4.0, 20.0);
        let nx = tb(p, mb.left() + 32.0, mb.center().y, &m.name, WH, 12.0);
        t(p, nx + 12.0, mb.center().y, &m.via, DIM, 12.0);
    } else {
        t(p, mb.left() + 10.0, mb.center().y, tr!("brak dostępnych modeli", "no models available"), DIM, 12.0);
    }
    ic(p, Ic::Caret, mb.right() - 14.0, mb.center().y, TX, 1.0);
    if re.clicked() {
        let items = ai::models(&s)
            .into_iter()
            .map(|m| crate::menu::note(act(Ic::Agent, &m.name, "", Cmd::Ai(AiCmd::Model(m.id))), &m.via))
            .collect();
        a.menu = Some(Menu::new(pos2(mb.left(), mb.bottom() + 2.0), items))
    }
    t(
        p,
        mb.right() + 16.0,
        mb.center().y,
        tr!("Zmiany od AI zawsze trafiają najpierw do propozycji.", "AI changes always arrive as proposals first."),
        DIM,
        12.0,
    );
    key_dialog(a, ui);
    y + 70.0
}
fn key_dialog(a: &mut App, ui: &Ui) {
    let Some(k) = &mut a.key_dlg else { return };
    let full = ui.ctx().content_rect();
    let (w, h) = (560.0, 300.0);
    let r = r4(full.center().x - w / 2.0, 200.0, w, h);
    let mut cmd = None;
    egui::Area::new(egui::Id::unique("klucz")).order(Order::Foreground).fixed_pos(full.min).constrain(false).show(
        ui.ctx(),
        |ui| {
            ui.allocate_space(full.size());
            // Tab i mysz nie wychodzą poza okno, Esc obsługuje `window::keys`
            ui.ctx().memory_mut(|m| m.set_modal_layer(ui.layer_id()));
            ui.interact(full, ui.scope_id().with("dim"), Sense::CLICK);
            let p = ui.painter().clone();
            p.rect_filled(full, 0.0, Color32::from_black_alpha(140));
            p.rect(r, 4.0, CARD, egui::Stroke::new(1.0, WH), egui::StrokeKind::Inside);
            tb(&p, r.left() + 16.0, r.top() + 22.0, tr!("Dodaj klucz API", "Add an API key"), WH, 14.0);
            t(&p, r.left() + 16.0, r.top() + 56.0, tr!("Dostawca", "Provider"), DIM, 11.0);
            for (i, (_, n, _)) in PROVIDERS.iter().enumerate() {
                let b = r4(r.left() + 16.0 + i as f32 * 132.0, r.top() + 68.0, 124.0, 28.0);
                if button(ui, b, n, None, if k.prov == i { St::Primary } else { St::Plain }) {
                    k.prov = i;
                    k.test = None
                }
            }
            t(&p, r.left() + 16.0, r.top() + 112.0, tr!("Klucz", "Key"), DIM, 11.0);
            let f = r4(r.left() + 16.0, r.top() + 124.0, w - 32.0, 28.0);
            boxed(&p, f, BG, WH);
            ui.put(
                f.shrink2(egui::vec2(10.0, 6.0)),
                TextEdit::singleline(&mut k.key)
                    .password(true)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::ZERO)
                    .font(egui::FontId::monospace(12.0))
                    .text_color(WH),
            )
            .accessible_name(tr!("Klucz API", "API key"));
            ic(&p, Ic::Lock, r.left() + 22.0, r.top() + 172.0, DIM, 1.0);
            t(
                &p,
                r.left() + 36.0,
                r.top() + 172.0,
                tr!(
                    "Klucz trafia do Menedżera poświadczeń Windows, nie do pliku.",
                    "The key goes to Windows Credential Manager, not a file."
                ),
                DIM,
                12.0,
            );
            let (msg, c) = match (&k.test, k.busy) {
                (_, true) => (tr!("Sprawdzam…", "Checking…").to_string(), DIM),
                (Some(Ok(n)), _) => (trf!("Połączono. Dostępne modele: {}", "Connected. Models available: {}", n), AD),
                (Some(Err(e)), _) => (e.clone(), RM),
                (None, _) => (String::new(), DIM),
            };
            tm(&p, r.left() + 16.0, r.top() + 204.0, &msg, c, 12.0, w - 32.0);
            let by = r.bottom() - 46.0;
            if button(ui, r4(r.left() + 16.0, by, 120.0, 30.0), tr!("Sprawdź", "Check"), Some(Ic::Refresh), St::Plain)
                && !k.key.trim().is_empty()
            {
                cmd = Some(AiCmd::KeyTest)
            }
            if button(ui, r4(r.right() - 236.0, by, 100.0, 30.0), tr!("Anuluj", "Cancel"), None, St::Plain) {
                cmd = Some(AiCmd::KeyClose)
            }
            if button(ui, r4(r.right() - 128.0, by, 112.0, 30.0), tr!("Zapisz", "Save"), Some(Ic::Check), St::Primary)
                && !k.key.trim().is_empty()
            {
                cmd = Some(AiCmd::KeySave)
            }
        },
    );
    if let Some(c) = cmd {
        a.cmds.push(Cmd::Ai(c))
    }
}
