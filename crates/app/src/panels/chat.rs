//! Czat z AI obok drzewa: model, folder rozmowy, rozmowa i pole pytania.
use super::{chat_empty::*, leaf, talk::talk};
use crate::commands::AiCmd;
use crate::menu::{act, note, Menu};
use crate::{commands::*, icons::Ic, state::*, widgets::*};
use eframe::egui::{self, pos2, Id, Key as K, Margin, Modifiers, Rect, ScrollArea, Sense, TextEdit, Ui, UiBuilder};
use px_core::{fmt_size, norm};

/// najwyżej tyle folderów w menu rozmów, od najnowszej
const FOLDERS: usize = 20;
/// Szerokość czatu w oknie tej szerokości.
pub(crate) fn chat_width(window: f32) -> f32 {
    (window * 0.36).round().clamp(360.0, 440.0)
}
pub(crate) fn chat(a: &mut App, ui: &mut Ui, r: Rect) {
    let ui = &mut ui.new_child(UiBuilder::new().max_rect(r).id_salt("czat"));
    ui.shrink_clip_rect(r);
    let p = ui.painter().clone();
    fill(&p, r, PAN);
    fill(&p, r4(r.left(), r.top(), 1.0, r.height()), EDGE);
    let (x, e) = (r.left() + 14.0, r.right() - 14.0);
    let mut y = r.top() + 17.0;
    ic(&p, Ic::Agent, x + 6.0, y, WH, 1.0);
    tb(&p, x + 22.0, y, tr!("Zapytaj AI", "Ask AI"), WH, 14.0);
    tr(&p, e - 18.0, y, "Esc", DIM, 11.0);
    if cross(ui, e - 5.0, y, "czat", tr!("Zamknij czat", "Close chat")) {
        a.cmds.push(Cmd::Ai(AiCmd::Chat(None)))
    }
    y += 19.0;
    model(a, ui, r4(x, y, e - x, 26.0));
    y += 32.0;
    subject(a, ui, r4(x, y, e - x, 26.0));
    y += 32.0;
    // klik w drzewo nie zmienia rozmowy, robi to dopiero ten przycisk
    let here = a.chat_here();
    if let Some(h) = here.filter(|h| a.chat_at.as_ref().is_none_or(|c| norm(c) != norm(h))) {
        let l = tr!("Zapytaj o: ", "Ask about: ");
        let l = format!("{l}{}", elide(leaf(&h), 12.0, e - x - w(l, 12.0) - 30.0));
        if button(ui, r4(x, y, e - x, 24.0), &l, Some(Ic::Folder), St::Plain) {
            a.cmds.push(Cmd::Ai(AiCmd::Pick(h)))
        }
        y += 30.0
    }
    line(&p, r.left(), y, r.width());
    let input = r4(x, r.bottom() - 96.0, e - x, 84.0);
    let top = privacy(a, &p, x, input.top() - 11.0);
    let mut body = Rect::from_min_max(pos2(x, y + 10.0), pos2(e, top - 13.0));
    let n = a.chat_note().cloned();
    let known = a.chat_model().is_some();
    if a.chat_at.is_none() {
        t(&p, x, body.top() + 10.0, tr!("Najpierw przeskanuj dysk.", "Scan a drive first."), TX, 12.0);
    } else if !known && (a.ai.is_none() || a.ai_checking) {
        t(&p, x, body.top() + 10.0, checking(), DIM, 12.0);
        body.min.y += 26.0
    } else if !known {
        body.min.y = connect(a, ui, body, n.is_none())
    } else if n.is_none() && a.chat_gone() {
        t(
            &p,
            x,
            body.top() + 10.0,
            tr!("Wybierz w drzewie inny folder.", "Pick another folder in the tree."),
            TX,
            12.0,
        );
    } else if n.is_none() {
        starters(a, ui, body)
    }
    if let Some(n) = &n {
        let busy = a.chat_busy.as_deref() == Some(n.id.as_str());
        let c = talk(ui, body, n, &a.props, busy);
        a.cmds.extend(c)
    }
    question(a, ui, input, n.as_ref())
}
fn checking() -> &'static str {
    tr!("Sprawdzam połączenia z AI…", "Checking AI connections…")
}
/// Wybór modelu. Program wie tylko, że jest zainstalowany, a nie, czy ktoś się w nim zalogował.
fn model(a: &mut App, ui: &Ui, b: Rect) {
    let re = ui.interact(b, ui.scope_id().with("model"), Sense::click());
    let m = a.chat_model();
    let (c, name, via) = match &m {
        Some(m) if m.id.starts_with("lms:") || m.id.starts_with("api:") => (AD, m.name.clone(), m.via.clone()),
        Some(m) => (AD, m.name.clone(), trf!("zainstalowany · {}", "installed · {}", m.via)),
        None if a.ai.is_none() || a.ai_checking => (DIM, checking().into(), String::new()),
        None => (HIT, tr!("Brak programu AI", "No AI program").into(), String::new()),
    };
    re.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::ComboBox, true, trf!("Model: {name} {via}", "Model: {name} {via}"))
    });
    let p = ui.painter();
    boxed(p, b, BG, if re.hovered() { WH } else { EDGE2 });
    let cy = b.center().y;
    fill(p, r4(b.left() + 10.0, cy - 3.5, 7.0, 7.0), c);
    let (l, end) = (b.left() + 26.0, b.right() - 28.0);
    let nx = tb(p, l, cy, &elide(&name, 12.0, end - l), if m.is_some() { WH } else { c }, 12.0);
    tm(p, nx + 10.0, cy, &via, DIM, 12.0, (end - nx - 10.0).max(0.0));
    ic(p, Ic::Caret, b.right() - 14.0, cy, TX, 1.0);
    if re.clicked() {
        let all = a.ai.as_ref().map(px_agent::ai::models).unwrap_or_default();
        let mut v: Vec<_> =
            all.into_iter().map(|m| note(act(Ic::Agent, &m.name, "", Cmd::Ai(AiCmd::Model(m.id))), &m.via)).collect();
        if v.is_empty() {
            v.push(act(Ic::Gear, tr!("Połącz AI…", "Connect AI…"), "", Cmd::Settings(5)));
            v.push(act(Ic::Refresh, tr!("Sprawdź ponownie", "Check again"), "", Cmd::Ai(AiCmd::Detect)))
        }
        a.menu = Some(Menu::new(pos2(b.left(), b.bottom() + 2.0), v))
    }
}
/// Folder rozmowy i menu ostatnich rozmów.
fn subject(a: &mut App, ui: &Ui, b: Rect) {
    let Some(at) = a.chat_at.clone() else { return };
    let many = !a.notes.is_empty();
    let sense = if many { Sense::click() } else { Sense::hover() };
    let re = ui.interact(b, ui.scope_id().with("subject"), sense);
    let size = {
        let cx = a.cx();
        cx.at(&at).map(|k| format!(" · {}", fmt_size(cx.size(k, false).0))).unwrap_or_default()
    };
    let l = tr!("O folderze: ", "About: ");
    re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, many, format!("{l}{at}{size}")));
    let p = ui.painter();
    boxed(p, b, BG, if many && re.hovered() { WH } else { EDGE2 });
    let cy = b.center().y;
    ic(p, Ic::Folder, b.left() + 14.0, cy, WH, 1.0);
    let x = t(p, b.left() + 26.0, cy, l, DIM, 12.0);
    let x = tb(p, x, cy, &elide(leaf(&at), 12.0, b.right() - 28.0 - x - w(&size, 12.0)), WH, 12.0);
    tb(p, x, cy, &size, WH, 12.0);
    if many {
        ic(p, Ic::Caret, b.right() - 14.0, cy, TX, 1.0)
    }
    if re.clicked() {
        let state = |n: &px_agent::Note| {
            let open = n.chat.iter().any(|t| a.props.iter().any(|q| q.id == t.proposal));
            if a.chat_busy.as_deref() == Some(n.id.as_str()) {
                tr!("AI pisze…", "AI is writing…")
            } else if open {
                tr!("propozycja czeka", "proposal waiting")
            } else if n.answer.is_empty() {
                tr!("bez odpowiedzi", "no answer")
            } else {
                tr!("odpowiedź", "answered")
            }
        };
        let recent = a.notes.iter().rev().take(FOLDERS);
        let v = recent
            .map(|n| note(act(Ic::Folder, &tail(&n.path, 34), "", Cmd::Ai(AiCmd::Pick(n.path.clone()))), state(n)))
            .collect();
        a.menu = Some(Menu::new(pos2(b.left(), b.bottom() + 2.0), v));
    } else {
        re.on_hover_text(at);
    }
}
/// Tylko to, co jest prawdą dla wybranego programu: Codex pracuje w piaskownicy, która pozwala mu czytać pliki.
/// `y`: ostatni wiersz; zwraca pierwszy.
fn privacy(a: &App, p: &egui::Painter, x: f32, mut y: f32) -> f32 {
    if a.chat_model().is_some_and(|m| m.id.starts_with("codex")) {
        t(p, x, y, tr!("Codex może też czytać pliki.", "Codex can also read files."), DIM, 11.0);
        y -= 14.0
    }
    let l = tr!("Wysyłam nazwy, rozmiary i wolne miejsce dysków.", "I send names, sizes and free space of drives.");
    t(p, x, y, l, DIM, 11.0);
    y
}
/// Pole pytania i „Wyślij”. Gdy nie da się wysłać, powód stoi obok przycisku.
fn question(a: &mut App, ui: &mut Ui, r: Rect, n: Option<&px_agent::Note>) {
    let p = ui.painter().clone();
    boxed(&p, r, BG, EDGE2);
    let id = Id::unique("chat_text");
    // Enter wysyła, Shift+Enter to nowa linia
    let enter = ui.memory(|m| m.has_focus(id))
        && ui.input_mut(|i| !i.modifiers.shift && i.consume_key(Modifiers::NONE, K::Enter));
    let known = a.chat_model().is_some();
    let hint = if known {
        tr!("Zapytaj o ten folder…", "Ask about this folder…")
    } else {
        tr!("Najpierw połącz AI", "Connect AI first")
    };
    let field = r4(r.left() + 10.0, r.top() + 8.0, r.width() - 14.0, 40.0);
    let mut inner = ui.new_child(UiBuilder::new().max_rect(field).id_salt("pole"));
    let ed = ScrollArea::vertical()
        .auto_shrink(false)
        .show(&mut inner, |ui| {
            ui.add(
                TextEdit::multiline(&mut a.chat_text)
                    .id(id)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::ZERO)
                    .font(egui::FontId::monospace(12.0))
                    .text_color(WH)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text(egui::RichText::new(hint).monospace().size(12.0)),
            )
        })
        .inner
        .accessible_name(tr!("Pytanie do AI", "Question for AI"));
    if std::mem::take(&mut a.chat_focus) {
        ed.request_focus()
    }
    a.chat_typing = ed.has_focus();
    // pierwsze pytanie zostaje przy folderze jako uwaga, a uwaga ma mniejszy limit niż wiadomość
    let max = if n.is_some() { 4000 } else { 1000 };
    let len = a.chat_text.trim().chars().count();
    // bez pisania można zapytać o uwagę dopisaną w drzewie i ponowić pytanie, na które przyszedł błąd
    let again = n.and_then(|n| match n.chat.last() {
        None => Some(tr!("Zapytaj ↵", "Ask ↵")),
        Some(t) => px_agent::failed(t).then(|| tr!("Ponów ↵", "Try again ↵")),
    });
    let (why, c) = if a.chat_busy.is_some() {
        (tr!("AI odpowiada…", "AI is answering…").to_string(), DIM)
    } else if !known && (a.ai.is_none() || a.ai_checking) {
        (tr!("Sprawdzam połączenia…", "Checking connections…").into(), DIM)
    } else if !known {
        (tr!("Najpierw połącz AI", "Connect AI first").into(), HIT)
    } else if a.chat_gone() {
        (tr!("Folderu nie ma w skanie", "Folder is not in the scan").into(), HIT)
    } else if len > max {
        (trf!("Za długie: {len} z {max} znaków", "Too long: {len} of {max}"), RM)
    } else {
        (String::new(), DIM)
    };
    let can = why.is_empty() && a.chat_at.is_some() && (len > 0 || again.is_some());
    let label = again.filter(|_| len == 0).unwrap_or(tr!("Wyślij ↵", "Send ↵"));
    let b = r4(r.right() - 102.0, r.bottom() - 32.0, 94.0, 26.0);
    if button(ui, b, label, None, if can { St::Primary } else { St::Off }) || enter && can {
        a.cmds.push(Cmd::Ai(AiCmd::Send))
    }
    let why = if why.is_empty() { tr!("Shift+Enter: nowa linia", "Shift+Enter: new line") } else { &why };
    tm(&p, r.left() + 10.0, b.center().y, why, c, 11.0, b.left() - r.left() - 16.0);
}
