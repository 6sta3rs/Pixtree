//! Środek ekranu drzewa: panele, treemapa i ostrzeżenie o braku dostępu.
use super::selection_bars::*;
use super::*;
use crate::icons::Ic;
use crate::{map, panels, panes};
use eframe::egui::{self, pos2, vec2, Rect, Sense, Ui};
use px_core::fmt_num;

pub(crate) fn content(a: &mut App, ui: &Ui, body: Rect) {
    let p = ui.painter();
    let mut b = body;
    if !a.query.is_empty() {
        b.min.y += 33.0;
        hit_bar(a, ui, Rect::from_min_max(body.min, pos2(body.right(), b.min.y)))
    }
    if a.s.plan_open && a.s.plan_pos == 4 && b.width() > 900.0 {
        b.max.x -= 264.0;
        panels::plan_panel(a, ui, Rect::from_min_max(b.min, body.max))
    }
    let n = if a.map_full || a.hits.is_some() { a.targets().len() } else { 0 };
    if (a.hits.is_some() || a.map_full && n > 1) && a.lay.is_some() {
        b.max.y -= 44.0;
        bulk(a, ui, Rect::from_min_max(pos2(b.left(), b.max.y), pos2(b.right(), body.bottom())))
    }
    if a.s.map_open {
        let h = if a.map_full { b.height() } else { (b.height() * a.s.map_h).round().min(b.height() - 60.0) };
        let m = Rect::from_min_max(pos2(b.left(), b.bottom() - h), b.max);
        map::head(a, ui, Rect::from_min_size(m.min, vec2(m.width(), 29.0)), b);
        let q = Rect::from_min_max(pos2(m.left(), m.top() + 29.0), m.max);
        if a.map_full {
            panes::panes(a, ui, q);
            return;
        }
        let d = a.cur();
        map::draw(a, ui, q, d);
        b.max.y = m.top();
    }
    if a.lay.is_none() {
        t(
            p,
            b.left() + 34.0,
            b.top() + 40.0,
            tr!("Wybierz dysk z listy w lewym górnym rogu.", "Choose a drive from the list in the top left corner."),
            DIM,
            12.0,
        );
        return;
    }
    panes::panes(a, ui, b);
    // brak dostępu: ile i co z tym zrobić
    let d = a.cur();
    let denied = a.trees[d as usize].as_ref().map_or(0, |t| t.denied.len()) as u64;
    if denied > 0 && !a.admin && !a.fs_seen && a.hits.is_none() && !a.s.map_open && a.disks[d as usize].job.is_none() {
        let full = b.width() > 900.0 && !(a.s.plan_open && a.s.plan_pos == 3);
        let c = r4(
            b.left() + 12.0,
            b.bottom() - 70.0,
            if full { b.width() - 30.0 } else { (b.width() - 320.0).clamp(420.0, 860.0) },
            58.0,
        );
        let l = a.trees[d as usize]
            .as_ref()
            .unwrap()
            .denied
            .iter()
            .take(5)
            .map(|p| p.rsplit('\\').next().unwrap_or(p).to_string())
            .collect::<Vec<_>>()
            .join(", ");
        egui::Area::new(egui::Id::unique("denied")).order(egui::Order::Middle).fixed_pos(c.min).constrain(false).show(
            ui.ctx(),
            |ui| {
                ui.allocate_space(c.size());
                let p = ui.painter().clone();
                boxed(&p, c, egui::Color32::from_rgb(0x17, 0x16, 0x10), egui::Color32::from_rgb(0x6A, 0x5C, 0x1C));
                ic(&p, Ic::Warn, c.left() + 20.0, c.center().y, HIT, 1.0);
                tb(
                    &p,
                    c.left() + 40.0,
                    c.top() + 20.0,
                    &elide(
                        &trf!(
                            "{} {} bez dostępu, rozmiar nie jest policzony",
                            "{} {} without access, size not counted",
                            fmt_num(denied),
                            trn!(denied, "folder", "foldery", "folderów"; "folder", "folders")
                        ),
                        12.0,
                        c.width() - 310.0,
                    ),
                    WH,
                    12.0,
                );
                tm(&p, c.left() + 40.0, c.top() + 39.0, &l, DIM, 11.0, c.width() - 310.0);
                if button(
                    ui,
                    r4(c.right() - 254.0, c.center().y - 13.0, 206.0, 26.0),
                    tr!("Skanuj jako administrator", "Scan as administrator"),
                    Some(Ic::Lock),
                    St::Plain,
                ) {
                    a.cmds.push(Cmd::Scan(d, Some(true)))
                }
                let x = ui.interact(
                    r4(c.right() - 38.0, c.top(), 34.0, c.height()),
                    ui.scope_id().with("x"),
                    Sense::click(),
                );
                x.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tr!("Zamknij", "Close")));
                ic(&p, Ic::Cross, c.right() - 21.0, c.center().y, if x.hovered() { WH } else { DIM }, 1.0);
                if x.clicked() {
                    a.fs_seen = true
                }
            },
        );
    }
}
