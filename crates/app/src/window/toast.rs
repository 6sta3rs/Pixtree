//! Dymek z komunikatem.
use super::*;
use crate::icons::Ic;
use eframe::egui::{self, Rect, Sense};

/// Miejsce na dole obszaru `r` dla dymku albo karty; gdy zasłoniłyby panel planu, to nad nim.
pub(crate) fn seat(a: &App, r: Rect, plan: Option<Rect>, wd: f32, h: f32) -> Rect {
    // na tych stronach po prawej stoją przyciski planu: dymek leży na liście, a nie na „Wróć do edycji” ani „Sprawdź plan”
    let list = matches!(a.page, Page::Review | Page::Result | Page::Table);
    let r = if list { r.with_max_x(r.right() - 400.0f32.min(r.width() * 0.42)) } else { r };
    let wd = wd.min(r.width() - 24.0);
    let up = if a.page == Page::Tree && (a.any_hits() || a.map_full) || a.page == Page::Dups { 58.0 } else { 14.0 };
    let q = r4((r.center().x - wd / 2.0).round(), r.bottom() - h - up, wd, h);
    match plan.filter(|z| z.expand(8.0).intersects(q)) {
        Some(z) => q.translate(egui::vec2(0.0, z.top() - 8.0 - q.bottom())),
        None => q,
    }
}
/// Dymek na dole obszaru `r`, a gdy zasłoniłby panel planu, to nad nim.
pub(crate) fn toast(a: &mut App, ctx: &egui::Context, r: Rect, plan: Option<Rect>) {
    let Some(x) = &a.toast else { return };
    if x.title.is_empty() {
        a.toast = None;
        return;
    }
    let bw = x.btn.as_ref().map_or(0.0, |b| w(&b.0, 12.0) + 44.0);
    let wd =
        (w(&x.title, 12.0).max(w(&x.text, 12.0)) + bw + 84.0).clamp(280.0, (r.width() - 600.0).clamp(540.0, 860.0));
    let h = if x.text.is_empty() { 34.0 } else { 46.0 };
    let q = seat(a, r, plan, wd, h);
    let wd = q.width();
    let (mut run, mut shut) = (None, false);
    egui::Area::new(egui::Id::unique("toast")).order(egui::Order::Foreground).fixed_pos(q.min).constrain(false).show(
        ctx,
        |ui| {
            ui.allocate_space(q.size());
            let p = ui.painter().clone();
            boxed(&p, q, CARD, if x.err { RM } else { GD });
            ic(
                &p,
                if x.err { Ic::Warn } else { Ic::Check },
                q.left() + 20.0,
                q.center().y,
                if x.err { RM } else { AD },
                1.0,
            );
            let m = wd - bw - 78.0;
            tb(
                &p,
                q.left() + 40.0,
                if x.text.is_empty() { q.center().y } else { q.top() + 15.0 },
                &elide(&x.title, 12.0, m),
                WH,
                12.0,
            );
            tm(&p, q.left() + 40.0, q.top() + 31.0, &x.text, DIM, 12.0, m);
            if let Some((l, c)) = &x.btn {
                if button(ui, r4(q.right() - bw - 30.0, q.center().y - 12.0, bw, 24.0), l, None, St::Plain) {
                    run = Some(c.clone())
                }
            }
            let re = ui.interact(r4(q.right() - 26.0, q.top(), 24.0, h), ui.scope_id().with("x"), Sense::click());
            re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Zamknij", "Close")));
            ic(&p, Ic::Cross, q.right() - 15.0, q.center().y, if re.hovered() { WH } else { DIM }, 1.0);
            shut = re.clicked();
        },
    );
    if let Some(c) = run {
        a.toast = None;
        a.cmds.push(c)
    } else if shut {
        a.toast = None
    }
}
