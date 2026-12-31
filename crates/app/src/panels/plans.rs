//! Okienko planów pod flagą przy szukaniu i okno „części plików już nie ma” przy imporcie.
use crate::commands::PlanCmd;
use crate::{commands::*, icons::Ic, state::*, widgets::*};
use eframe::egui::{self, Color32, Id, Key as K, Margin, Order, Rect, Sense, TextEdit, Ui};

const PW: f32 = 380.0;
const CH: f32 = 44.0;
/// najwyżej tyle kart; starsze plany czekają, aż lista dostanie przewijanie
const MAX: usize = 12;

fn shadow(p: &egui::Painter, r: Rect) {
    p.add(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) }.as_shape(r, 6.0));
}
pub(crate) fn plans_popup(a: &mut App, ui: &Ui, btn: Rect) {
    let opts_id = Id::unique("plan_opts");
    let opts: Option<String> = ui.data(|d| d.get_temp(opts_id));
    let n = a.lib.list.len().min(MAX);
    let extra = if opts.is_some() { 34.0 } else { 0.0 };
    let h = 42.0 + n.max(1) as f32 * (CH + 6.0) + extra + 34.0;
    let r = r4(btn.right() - PW, btn.bottom() + 6.0, PW, h);
    let mut cmd = None;
    egui::Area::new(Id::unique("plans_popup")).order(Order::Foreground).fixed_pos(r.min).constrain(false).show(
        ui.ctx(),
        |ui| {
            ui.allocate_space(r.size());
            let p = ui.painter().clone();
            shadow(&p, r);
            p.rect(r, 4.0, CARD, egui::Stroke::new(1.0, EDGE2), egui::StrokeKind::Inside);
            tb(&p, r.left() + 12.0, r.top() + 18.0, tr!("Plany", "Plans"), WH, 12.0);
            if button(
                ui,
                r4(r.right() - 180.0, r.top() + 6.0, 84.0, 24.0),
                tr!("Nowy", "New"),
                Some(Ic::Plus),
                St::Plain,
            ) {
                cmd = Some(Cmd::Plans(PlanCmd::New))
            }
            if button(
                ui,
                r4(r.right() - 90.0, r.top() + 6.0, 80.0, 24.0),
                tr!("Import", "Import"),
                Some(Ic::Open),
                St::Plain,
            ) {
                cmd = Some(Cmd::PickDialog(Pick::PlanLoad))
            }
            line(&p, r.left(), r.top() + 36.0, PW);
            let mut y = r.top() + 42.0;
            if a.lib.list.is_empty() {
                t(&p, r.left() + 12.0, y + 14.0, tr!("Nie masz jeszcze planów.", "No plans yet."), TX, 12.0);
                t(
                    &p,
                    r.left() + 12.0,
                    y + 32.0,
                    tr!("Pierwsza zmiana w drzewie tworzy plan.", "Your first change in the tree creates one."),
                    DIM,
                    11.0,
                );
            }
            let list: Vec<_> = a.lib.list.iter().take(MAX).cloned().collect();
            for e in list {
                let c = r4(r.left() + 8.0, y, PW - 16.0, CH);
                let re = ui.interact(c, ui.scope_id().with(("plan", &e.id)), Sense::click());
                let on = a.lib.active.as_deref() == Some(e.id.as_str());
                re.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, &e.name));
                let col = FLAGS[e.color as usize % 8];
                boxed(&p, c, if on || re.hovered() { SELB } else { CARD }, if on { WH } else { LN });
                fill(&p, r4(c.left(), c.top(), 3.0, CH), col);
                ic(&p, Ic::Flag, c.left() + 18.0, c.top() + 14.0, col, 1.0);
                let renaming = a.plan_name.as_ref().is_some_and(|x| x.0 == e.id);
                if renaming {
                    let (_, text) = a.plan_name.as_mut().unwrap();
                    let ed = ui.put(
                        r4(c.left() + 30.0, c.top() + 5.0, c.width() - 130.0, 18.0),
                        TextEdit::singleline(text)
                            .margin(Margin::symmetric(4, 1))
                            .font(egui::FontId::monospace(12.0))
                            .text_color(WH),
                    );
                    let ed = ed.accessible_name(tr!("Nazwa planu", "Plan name"));
                    ed.request_focus();
                    if ui.input(|i| i.key_pressed(K::Enter)) || ed.lost_focus() {
                        cmd = Some(Cmd::Plans(PlanCmd::Rename(e.id.clone(), text.clone())))
                    }
                } else {
                    tb(&p, c.left() + 32.0, c.top() + 14.0, &elide(&e.name, 12.0, c.width() - 130.0), WH, 12.0);
                }
                tr(&p, c.right() - 10.0, c.top() + 14.0, &when(e.when), DIM, 11.0);
                let k = e.ops as u64;
                let mut info = format!("{k} {}", trn!(k, "zmiana", "zmiany", "zmian"; "change", "changes"));
                if !e.route.is_empty() {
                    info = format!("{info} · {}", e.route)
                }
                t(&p, c.left() + 32.0, c.top() + 31.0, &info, TX, 11.0);
                if re.clicked() && !renaming {
                    cmd = Some(if on { Cmd::Plans(PlanCmd::Toggle) } else { Cmd::Plans(PlanCmd::Open(e.id.clone())) })
                }
                if re.secondary_clicked() {
                    if opts.as_deref() == Some(e.id.as_str()) {
                        ui.data_mut(|d| d.remove::<String>(opts_id))
                    } else {
                        ui.data_mut(|d| d.insert_temp(opts_id, e.id.clone()));
                    }
                }
                y += CH + 6.0;
                if opts.as_deref() == Some(e.id.as_str()) {
                    // kolory flagi, nazwa i usunięcie
                    for (i, fc) in FLAGS.iter().enumerate() {
                        let s = r4(c.left() + 10.0 + i as f32 * 24.0, y, 18.0, 18.0);
                        let h = ui.interact(s, ui.scope_id().with(("fc", i)), Sense::click());
                        h.widget_info(|| {
                            let l = trf!("Kolor {}", "Color {}", i + 1);
                            egui::WidgetInfo::selected(egui::Role::RadioButton, true, i as u8 == e.color, l)
                        });
                        p.rect(
                            s,
                            3.0,
                            *fc,
                            egui::Stroke::new(1.0, if i as u8 == e.color { WH } else { BG }),
                            egui::StrokeKind::Outside,
                        );
                        if h.clicked() {
                            cmd = Some(Cmd::Plans(PlanCmd::Color(e.id.clone(), i as u8)))
                        }
                    }
                    if button(
                        ui,
                        r4(c.right() - 150.0, y - 2.0, 74.0, 22.0),
                        tr!("Nazwa", "Rename"),
                        Some(Ic::Edit),
                        St::Plain,
                    ) {
                        a.plan_name = Some((e.id.clone(), e.name.clone()))
                    }
                    if button(
                        ui,
                        r4(c.right() - 70.0, y - 2.0, 70.0, 22.0),
                        tr!("Usuń", "Delete"),
                        Some(Ic::Trash),
                        St::Plain,
                    ) {
                        cmd = Some(Cmd::Plans(PlanCmd::Delete(e.id.clone())));
                        ui.data_mut(|d| d.remove::<String>(opts_id))
                    }
                    y += 34.0
                }
            }
            let fy = r.bottom() - 17.0;
            if a.lib.current().is_some() {
                if button(
                    ui,
                    r4(r.left() + 8.0, fy - 12.0, 130.0, 24.0),
                    tr!("Wyjdź z planu", "Leave plan"),
                    Some(Ic::Undo),
                    St::Plain,
                ) {
                    cmd = Some(Cmd::Plans(PlanCmd::Close))
                }
                t(&p, r.left() + 148.0, fy, tr!("prawy przycisk: kolor, nazwa", "right-click: color, name"), DIM, 11.0);
            } else {
                t(
                    &p,
                    r.left() + 12.0,
                    fy,
                    tr!("Klik: otwórz · prawy przycisk: kolor, nazwa", "Click: open · right-click: color, name"),
                    DIM,
                    11.0,
                );
            }
        },
    );
    let out = ui.input(|i| {
        i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !r.contains(q) && !btn.contains(q))
    });
    if cmd.is_none() && a.plan_name.is_none() && (out || ui.input(|i| i.key_pressed(K::Escape))) {
        cmd = Some(Cmd::Plans(PlanCmd::Toggle))
    }
    if let Some(c) = cmd {
        a.cmds.push(c)
    }
}
