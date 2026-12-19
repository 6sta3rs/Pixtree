//! Czat o uwagach: wybór modelu, lista uwag, rozmowa i propozycja do zatwierdzenia.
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
            ui.interact(r, ui.scope_id().with("bg"), Sense::click_and_drag());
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
            if cross(ui, e - 4.0, y, "czat") {
                cmd = Some(Cmd::Ai(AiCmd::Chat(None)))
            }
            // model
            y += 18.0;
            let mb = r4(x, y, e - x, 28.0);
            let re = ui.interact(mb, ui.scope_id().with("model"), Sense::click());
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
            // rozmowa: od dołu, starsze wiadomości chowają się, gdy brak miejsca
            let input = r4(x, r.bottom() - 100.0, e - x, 88.0);
            if let Some(n) = sel.as_ref().and_then(|s| a.notes.iter().find(|n| &n.id == s)).cloned() {
                let mut turns = vec![(true, n.text.clone(), String::new(), String::new())];
                turns.extend(n.chat.iter().map(|t| (t.me, t.text.clone(), t.model.clone(), t.proposal.clone())));
                let top = y + 10.0;
                let mut yb = input.top() - 10.0;
                if a.chat_busy.as_deref() == Some(n.id.as_str()) {
                    t(&p, x, yb - 6.0, tr!("Agent pisze…", "The agent is writing…"), DIM, 11.0);
                    yb -= 22.0
                }
                for (me, text, model, prop) in turns.iter().rev() {
                    let q = a.props.iter().find(|q| &q.id == prop).cloned();
                    let ph =
                        if q.is_some() { 76.0 + q.as_ref().unwrap().items.len().min(3) as f32 * 18.0 } else { 0.0 };
                    let bw = W - 90.0;
                    let g = p.layout(text.clone(), egui::FontId::monospace(12.0), TX, bw - 20.0);
                    let h = g.size().y + 30.0;
                    if yb - h - ph < top {
                        break;
                    }
                    if let Some(q) = q {
                        yb -= ph;
                        let pr = r4(x, yb, e - x, ph - 6.0);
                        boxed(&p, pr, BG, RN);
                        tb(
                            &p,
                            pr.left() + 10.0,
                            pr.top() + 12.0,
                            &trf!("Propozycja: {} zm.", "Proposal: {} changes", q.items.len()),
                            WH,
                            12.0,
                        );
                        for (i, it) in q.items.iter().take(3).enumerate() {
                            let s = format!(
                                "{} → {}",
                                it.op.src.rsplit('\\').next().unwrap_or(""),
                                if it.op.dst.is_empty() {
                                    tr!("usuń", "delete").to_string()
                                } else {
                                    it.op.dst.clone()
                                }
                            );
                            t(
                                &p,
                                pr.left() + 10.0,
                                pr.top() + 30.0 + i as f32 * 18.0,
                                &elide(&s, 12.0, pr.width() - 20.0),
                                RN,
                                12.0,
                            );
                        }
                        if button(
                            ui,
                            r4(pr.left() + 10.0, pr.bottom() - 34.0, 150.0, 26.0),
                            tr!("Dodaj do planu", "Add to plan"),
                            Some(Ic::Check),
                            St::Primary,
                        ) {
                            cmd = Some(Cmd::Accept(q.id.clone(), (0..q.items.len()).collect()))
                        }
                        if button(
                            ui,
                            r4(pr.left() + 168.0, pr.bottom() - 34.0, 90.0, 26.0),
                            tr!("Odrzuć", "Reject"),
                            None,
                            St::Plain,
                        ) {
                            cmd = Some(Cmd::Reject(q.id.clone()))
                        }
                    }
                    yb -= h + 8.0;
                    let bx = if *me { x + 60.0 } else { x };
                    let br = r4(bx, yb, bw, h);
                    boxed(&p, br, if *me { h_(0x2A3340) } else { HEAD }, if *me { h_(0x3A4A5E) } else { LN });
                    let who = if *me { tr!("Ty", "You").to_string() } else { model.clone() };
                    tb(&p, br.left() + 10.0, br.top() + 12.0, &who, if *me { MV } else { TX }, 11.0);
                    p.galley(pos2(br.left() + 10.0, br.top() + 22.0), g, TX);
                }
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
fn h_(x: u32) -> Color32 {
    Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8)
}
