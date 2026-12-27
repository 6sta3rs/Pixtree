//! Czat o uwagach: wybór modelu, lista uwag, rozmowa i propozycja do zatwierdzenia.
use super::talk::talk;
use crate::commands::AiCmd;
use crate::menu::{act, Menu};
use crate::{commands::*, icons::Ic, state::*, widgets::*};
use eframe::egui::{self, pos2, Color32, Key as K, Margin, Order, Rect, Sense, TextEdit, Ui};

const W: f32 = 520.0;

pub(crate) fn chat(a: &mut App, ui: &Ui, area: Rect) {
    let r = r4(area.right() - W - 8.0, area.top() + 8.0, W, area.height() - 16.0);
    let mut cmd: Option<Cmd> = None;
    egui::Area::new(egui::Id::unique("czat")).order(Order::Middle).fixed_pos(r.min).constrain(false).show(
        ui.ctx(),
        |ui| {
            ui.allocate_space(r.size());
            ui.interact(r, ui.scope_id().with("bg"), Sense::CLICK | Sense::DRAG);
            let p = ui.painter().clone();
            p.add(
                egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) }
                    .as_shape(r, 3.0),
            );
            boxed(&p, r, CARD, EDGE2);
            let (x, e) = (r.left() + 14.0, r.right() - 14.0);
            let mut y = r.top() + 18.0;
            ic(&p, Ic::Edit, x + 6.0, y, WH, 1.0);
            tb(&p, x + 20.0, y, tr!("Uwagi dla agenta", "Notes for the agent"), WH, 14.0);
            if cross(ui, e - 4.0, y, "czat", tr!("Zamknij czat", "Close chat")) {
                cmd = Some(Cmd::Ai(AiCmd::Chat(None)))
            }
            // model
            y += 18.0;
            let mb = r4(x, y, e - x, 28.0);
            let re = ui.interact(mb, ui.scope_id().with("model"), Sense::click());
            re.widget_info(|| {
                let m = a.chat_model().map(|m| m.name).unwrap_or_default();
                egui::WidgetInfo::labeled(egui::Role::ComboBox, true, trf!("Model: {m}", "Model: {m}"))
            });
            boxed(&p, mb, BG, if re.hovered() { WH } else { EDGE2 });
            match (a.chat_model(), &a.ai) {
                (Some(m), _) => {
                    logo(&p, m.logo, mb.left() + 5.0, mb.top() + 4.0, 20.0);
                    let nx = tb(&p, mb.left() + 32.0, mb.center().y, &m.name, WH, 12.0);
                    t(&p, nx + 12.0, mb.center().y, &m.via, DIM, 12.0);
                }
                (None, None) => drop(t(
                    &p,
                    mb.left() + 10.0,
                    mb.center().y,
                    tr!("Sprawdzam połączenia z AI…", "Checking AI connections…"),
                    DIM,
                    12.0,
                )),
                (None, Some(_)) => drop(t(
                    &p,
                    mb.left() + 10.0,
                    mb.center().y,
                    tr!("Brak połączeń: Ustawienia → AI i agenci", "No connections: Settings → AI and agents"),
                    RN,
                    12.0,
                )),
            }
            ic(&p, Ic::Caret, mb.right() - 14.0, mb.center().y, TX, 1.0);
            if re.clicked() {
                if let Some(s) = &a.ai {
                    let items = px_agent::ai::models(s)
                        .into_iter()
                        .map(|m| crate::menu::note(act(Ic::Agent, &m.name, "", Cmd::Ai(AiCmd::Model(m.id))), &m.via))
                        .collect();
                    a.menu = Some(Menu::new(pos2(mb.left(), mb.bottom() + 2.0), items))
                }
            }
            // uwagi
            y += 44.0;
            t(&p, x, y, &trf!("Uwagi ({})", "Notes ({})", a.notes.len()), DIM, 11.0);
            y += 12.0;
            if a.notes.is_empty() {
                t(
                    &p,
                    x,
                    y + 10.0,
                    tr!("Prawy przycisk na folderze → Uwaga dla agenta…", "Right-click a folder → Note for the agent…"),
                    TX,
                    12.0,
                );
                y += 24.0
            }
            let sel = a.chat_note.clone();
            for n in a.notes.iter().rev().take(4) {
                let c = r4(x, y, e - x, 38.0);
                let re = ui.interact(c, ui.scope_id().with(("n", &n.id)), Sense::click());
                let on = sel.as_deref() == Some(n.id.as_str());
                re.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, format!("{}: {}", n.path, n.text))
                });
                boxed(&p, c, if on || re.hovered() { SELB } else { CARD }, if on { WH } else { LN });
                let open = n
                    .chat
                    .iter()
                    .rev()
                    .find(|t| !t.proposal.is_empty())
                    .is_some_and(|t| a.props.iter().any(|q| q.id == t.proposal));
                let (st, col) = if a.chat_busy.as_deref() == Some(n.id.as_str()) {
                    (tr!("agent pisze…", "agent is writing…"), MV)
                } else if open {
                    (tr!("propozycja czeka", "proposal waiting"), RN)
                } else if !n.answer.is_empty() {
                    (tr!("odpowiedź", "answered"), AD)
                } else {
                    (tr!("czeka", "waiting"), HIT)
                };
                fill(&p, r4(c.left() + 8.0, c.top() + 10.0, 7.0, 7.0), col);
                let name = n.path.rsplit('\\').next().unwrap_or(&n.path);
                tb(&p, c.left() + 22.0, c.top() + 13.0, &elide(name, 12.0, c.width() - 170.0), WH, 12.0);
                tr(&p, c.right() - 10.0, c.top() + 13.0, st, col, 11.0);
                t(&p, c.left() + 22.0, c.top() + 28.0, &elide(&n.text, 11.0, c.width() - 34.0), DIM, 11.0);
                if re.clicked() {
                    cmd = Some(Cmd::Ai(AiCmd::Pick(n.id.clone())))
                }
                y += 44.0
            }
            line(&p, r.left(), y + 2.0, W);
            let input = r4(x, r.bottom() - 100.0, e - x, 88.0);
            if let Some(n) = sel.as_ref().and_then(|s| a.notes.iter().find(|n| &n.id == s)) {
                let talk_r = Rect::from_min_max(pos2(x, y + 10.0), pos2(e, input.top() - 10.0));
                let busy = a.chat_busy.as_deref() == Some(n.id.as_str());
                cmd = talk(ui, talk_r, n, &a.props, busy).or(cmd.take())
            }
            // pole wiadomości
            boxed(&p, input, BG, EDGE);
            let ed = ui.put(
                r4(input.left() + 10.0, input.top() + 8.0, input.width() - 20.0, 44.0),
                TextEdit::multiline(&mut a.chat_text)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::ZERO)
                    .font(egui::FontId::monospace(12.0))
                    .text_color(WH)
                    .hint_text(tr!(
                        "Napisz do agenta albo zapytaj o uwagę…",
                        "Write to the agent or ask about the note…"
                    )),
            );
            // Enter wysyła (pole dopisało już nową linię, wysyłka ją obcina), Shift+Enter zostawia ją
            let send = ed.has_focus() && ui.input(|i| i.key_pressed(K::Enter) && !i.modifiers.shift);
            let can = a.chat_note.is_some() && a.chat_busy.is_none();
            let label = if a.chat_text.trim().is_empty() {
                tr!("Zapytaj ↵", "Ask ↵")
            } else {
                tr!("Wyślij ↵", "Send ↵")
            };
            if (button(ui, r4(input.right() - 112.0, input.bottom() - 30.0, 102.0, 24.0), label, None, St::Primary)
                || send && ed.has_focus())
                && can
            {
                cmd = Some(Cmd::Ai(AiCmd::Send))
            }
            t(
                &p,
                input.left() + 10.0,
                input.bottom() - 18.0,
                tr!("Shift+Enter: nowa linia", "Shift+Enter: new line"),
                GREY,
                11.0,
            );
        },
    );
    if let Some(c) = cmd {
        a.cmds.push(c)
    }
}
