//! Przycisk, pole wyboru i przełącznik.
use super::*;
use crate::icons::Ic;
use eframe::egui::*;

#[derive(Clone, Copy, PartialEq)]
pub enum St {
    Plain,
    Primary,
    Danger,
    Off,
}
pub fn button(ui: &Ui, r: Rect, label: &str, icon: Option<Ic>, st: St) -> bool {
    button_sz(ui, r, label, icon, st, 12.0)
}
pub fn button_sz(ui: &Ui, r: Rect, label: &str, icon: Option<Ic>, st: St, size: f32) -> bool {
    button_id(ui, ui.scope_id().with(("b", label, r.min.x as i32, r.min.y as i32)), r, label, icon, st, size)
}
/// Przycisk, który się przewija: bez stałego `id` zgubiłby fokus.
pub fn button_id(ui: &Ui, id: Id, r: Rect, label: &str, icon: Option<Ic>, st: St, size: f32) -> bool {
    let re = ui.interact(r, id, if st == St::Off { Sense::hover() } else { Sense::click() });
    re.widget_info(|| WidgetInfo::labeled(Role::Button, st != St::Off, label));
    let hov = re.hovered() && st != St::Off;
    let (f, bg, e) = match st {
        St::Plain => (TX, if hov { h(0x303030) } else { BTN }, if hov { GD } else { EDGE }),
        St::Primary => (BG, if hov { h(0xDDDDDD) } else { WH }, WH),
        St::Danger => (RM, if hov { h(0x2A1C1C) } else { BG }, RM),
        St::Off => (GD, BTN, LN),
    };
    let p = ui.painter();
    boxed(p, r, bg, e);
    let tw = w(label, size) + if icon.is_some() { 20.0 } else { 0.0 };
    let x = r.center().x - tw / 2.0;
    if let Some(i) = icon {
        ic(p, i, x + 7.0, r.center().y, f, 1.0)
    }
    t(p, x + if icon.is_some() { 20.0 } else { 0.0 }, r.center().y, label, f, size);
    re.clicked() && !repeated(ui)
}
/// Przytrzymany Enter albo Spacja to jedno kliknięcie. Powtórzenia nie potwierdzają pytania ani nie klikają przycisku, na który przeszedł fokus.
fn repeated(ui: &Ui) -> bool {
    let again = |e: &Event| match e {
        Event::Key { key: Key::Enter | Key::Space, pressed: true, repeat, .. } => Some(*repeat),
        _ => None,
    };
    ui.input(|i| {
        let mut keys = i.events.iter().filter_map(again).peekable();
        keys.peek().is_some() && keys.all(|r| r) && !i.pointer.any_click()
    })
}
pub fn check(p: &Painter, x: f32, cy: f32, on: bool) {
    let r = r4(x, (cy - 6.0).round(), 12.0, 12.0);
    p.rect(
        r,
        2.0,
        if on { WH } else { Color32::TRANSPARENT },
        Stroke::new(1.0, if on { WH } else { DIM }),
        StrokeKind::Inside,
    );
    if on {
        ic(p, Ic::Check, r.center().x, r.center().y, BG, 1.0)
    }
}
/// Przełącznik. Zwraca (wybrany teraz, prawa krawędź).
pub fn seg(ui: &Ui, mut x: f32, cy: f32, opts: &[&str], sel: usize) -> (Option<usize>, f32) {
    let mut out = None;
    for (i, l) in opts.iter().enumerate() {
        let r = r4(x, cy - 11.0, (w(l, 12.0) + 18.0).round(), 22.0);
        let re = ui.interact(r, ui.scope_id().with(("seg", l, x as i32, cy as i32)), Sense::click());
        re.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, i == sel, *l));
        let on = i == sel;
        boxed(
            ui.painter(),
            r,
            if on {
                EDGE
            } else if re.hovered() {
                SOFT
            } else {
                Color32::TRANSPARENT
            },
            if on { GD } else { h(0x333333) },
        );
        t(ui.painter(), x + 9.0, cy, l, if on { WH } else { DIM }, 12.0);
        if re.clicked() {
            out = Some(i)
        }
        x = r.right() + 4.0;
    }
    (out, x)
}
/// Krzyżyk. `label` słyszy tylko czytnik ekranu.
pub(crate) fn cross(ui: &Ui, x: f32, y: f32, id: &str, label: &str) -> bool {
    let re = ui.interact(
        Rect::from_center_size(pos2(x, y), vec2(18.0, 18.0)),
        ui.scope_id().with(("x", id)),
        Sense::click(),
    );
    re.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    ic(ui.painter(), Ic::Cross, x, y, if re.hovered() { RM } else { DIM }, 1.0);
    re.clicked()
}
/// Obramowanie elementu wybranego Tabem. Kliknięcie nie daje fokusu, więc przy pracy myszą nic się nie rysuje.
pub(crate) fn focus_ring(ctx: &Context) {
    // pole tekstowe ma kursor
    if ctx.text_edit_focused() {
        return;
    }
    if let Some(re) = ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id)) {
        let p = ctx.layer_painter(re.layer_id);
        p.rect_stroke(re.interact_rect, 3.0, Stroke::new(2.0, MV), StrokeKind::Inside);
    }
}
/// Pozycja wybrana strzałkami bez fokusu egui (wiersz drzewa, menu): czytnik ekranu ma ją przeczytać.
pub(crate) fn read_as_current(ctx: &Context, id: Id) {
    if ctx.memory(|m| m.focused().is_none() && m.top_modal_layer().is_none()) {
        ctx.accesskit_node_builder(accesskit_root_id(), |n| n.set_active_descendant(id.accesskit_id()));
    }
}
