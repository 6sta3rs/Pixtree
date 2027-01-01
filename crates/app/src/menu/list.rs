//! Rysowanie listy menu, jej rozmiar i położenie.
use super::*;
use crate::icons::Ic;
use eframe::egui::{self, pos2, vec2, Color32, Key as K, Pos2, Rect, Sense, Ui};

/// Szerokość menu z pytaniem o usunięcie na stałe: mieści w wierszu większość nazw.
pub(crate) const CONF_W: f32 = 340.0;
pub(crate) fn conf_height(c: &Confirm) -> f32 {
    124.0 + 18.0 * c.what.len() as f32
}
pub(crate) fn height(i: &Item) -> f32 {
    match i {
        Item::Sep => 9.0,
        Item::Head(_) => 21.0,
        Item::Act(_) => 22.0,
        Item::Info(..) => 18.0,
    }
}
pub(crate) fn width(v: &[Item]) -> f32 {
    v.iter()
        .map(|i| match i {
            Item::Act(a) => {
                w(&a.label, 12.0)
                    + 34.0
                    + w(if a.note.is_empty() { a.key } else { &a.note }, 11.0)
                    + if a.sub.is_empty() { 40.0 } else { 50.0 }
            }
            Item::Info(l, r, _) => w(l, 12.0) + w(r, 12.0) + 60.0,
            Item::Head(s) => w(s, 11.0) + 24.0,
            _ => 0.0,
        })
        .fold(230.0, f32::max)
        .ceil()
}
pub(crate) fn place(ctx: &egui::Context, at: Pos2, s: egui::Vec2) -> Pos2 {
    let r = ctx.content_rect();
    let x = if at.x + s.x > r.right() - 4.0 { (at.x - s.x).max(4.0) } else { at.x };
    pos2(x.round(), at.y.min(r.bottom() - s.y - 4.0).max(4.0).round())
}
/// Rysuje listę; zwraca (kliknięty, najechany).
pub(crate) fn list(
    ui: &mut Ui,
    r: Rect,
    v: &[Item],
    cur: Option<usize>,
    confirm: Option<&Confirm>,
    hold: &mut f32,
) -> (Option<usize>, Option<usize>, bool) {
    let p = ui.painter().clone();
    p.add(egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) }.as_shape(r, 3.0));
    boxed(&p, r, CARD, EDGE2);
    let (mut y, mut hit, mut hov, mut cancel) = (r.top() + 5.0, None, None, false);
    let mut done = false;
    for (i, it) in v.iter().enumerate() {
        let hh = height(it);
        let row = r4(r.left() + 1.0, y, r.width() - 2.0, hh);
        let cy = row.center().y;
        match it {
            Item::Sep => line(&p, r.left() + 1.0, cy.round(), r.width() - 2.0),
            Item::Head(s) => {
                t(&p, r.left() + 12.0, cy, s, DIM, 11.0);
            }
            Item::Info(l, v, c) => {
                t(&p, r.left() + 34.0, cy, l, DIM, 12.0);
                tr(&p, r.right() - 12.0, cy, v, *c, 12.0);
            }
            Item::Act(a) if a.danger && confirm.is_some() => {
                let c = confirm.unwrap();
                let high = conf_height(c);
                let b = r4(r.left() + 3.0, y, r.width() - 6.0, high);
                p.rect(
                    b,
                    3.0,
                    Color32::from_rgb(0x2A, 0x17, 0x17),
                    egui::Stroke::new(1.0, RM),
                    egui::StrokeKind::Inside,
                );
                ic(&p, Ic::Trash, b.left() + 14.0, y + 13.0, RM, 1.0);
                t(&p, r.left() + 34.0, y + 13.0, tr!("Usunąć na stałe?", "Delete permanently?"), RM, 12.0);
                let mw = b.width() - 18.0;
                let (size, warn) = ((size_line(c.size), WH), (c.warn.clone(), TX));
                let rows: Vec<_> = c.what.iter().chain([&size, &warn]).collect();
                for (i, (l, c)) in rows.iter().enumerate() {
                    tm(&p, b.left() + 9.0, y + 35.0 + 18.0 * i as f32, l, *c, 12.0, mw);
                }
                let said = rows.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join("\n");
                let re = ui.interact(b, ui.scope_id().with("confirm"), Sense::hover());
                re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &said));
                if button(ui, r4(b.left() + 9.0, b.bottom() - 58.0, mw, 23.0), tr!("Anuluj", "Cancel"), None, St::Plain)
                {
                    cancel = true
                }
                let h = r4(b.left() + 9.0, b.bottom() - 29.0, mw, 23.0);
                let re = ui.interact(h, ui.scope_id().with("hold"), Sense::click_and_drag());
                re.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        true,
                        tr!("Przytrzymaj, żeby usunąć", "Hold to delete"),
                    )
                });
                let down = c.size.is_some()
                    && (re.is_pointer_button_down_on() || re.has_focus() && ui.input(|i| i.key_down(K::Space)));
                *hold = if down { *hold + ui.input(|i| i.stable_dt).min(0.1) } else { 0.0 };
                if down {
                    ui.ctx().request_repaint()
                }
                p.rect_filled(h, 3.0, Color32::from_rgb(0x1A, 0x11, 0x11));
                p.rect_filled(
                    Rect::from_min_size(h.min, vec2(h.width() * (*hold / 1.0).min(1.0), h.height())),
                    3.0,
                    Color32::from_rgb(0x8A, 0x35, 0x35),
                );
                p.rect_stroke(h, 3.0, egui::Stroke::new(1.0, RM), egui::StrokeKind::Inside);
                tc(&p, h, tr!("Przytrzymaj, żeby usunąć", "Hold to delete"), WH, 12.0);
                if *hold >= 1.0 {
                    *hold = 0.0;
                    done = true;
                    hit = Some(i)
                }
                y += high - hh;
            }
            Item::Act(a) => {
                let re = ui.interact(row, ui.scope_id().with(i), if a.off { Sense::hover() } else { Sense::click() });
                re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, !a.off, &a.label));
                let h = re.hovered() || cur == Some(i);
                if cur == Some(i) {
                    read_as_current(ui.ctx(), re.id)
                }
                if h && !a.off {
                    fill(&p, row, EDGE)
                }
                if re.hovered() {
                    hov = Some(i)
                }
                let c = if a.off {
                    GD
                } else if a.danger {
                    RM
                } else if h {
                    WH
                } else {
                    TX
                };
                if let Some(x) = a.ic {
                    ic(&p, x, r.left() + 17.0, cy, c, 1.0)
                }
                if a.check == Some(true) {
                    ic(&p, Ic::Check, r.left() + 17.0, cy, WH, 1.0)
                }
                t(&p, r.left() + 34.0, cy, &a.label, c, 12.0);
                if !a.sub.is_empty() {
                    ic(&p, Ic::TriR, r.right() - 14.0, cy, DIM, 1.0);
                }
                tr(
                    &p,
                    r.right() - if a.sub.is_empty() { 12.0 } else { 26.0 },
                    cy,
                    if a.note.is_empty() { a.key } else { &a.note },
                    DIM,
                    11.0,
                );
                if re.clicked() {
                    hit = Some(i)
                }
            }
        }
        y += hh;
    }
    let _ = done;
    (if cancel { Some(usize::MAX) } else { hit }, hov, done)
}
