//! Pasek nad treemapą.
use crate::panes;
use crate::{commands::*, icons::Ic, state::*, widgets::*};
use eframe::egui::{self, Color32, Rect, Sense, Ui};
use px_core::ROOT;
use px_tools::Cat;

/// Pasek nad mapą: kolor, legenda, wyżej, cały ekran, zamknij. Przeciąganie zmienia wysokość.
pub fn head(a: &mut App, ui: &Ui, r: Rect, area: Rect) {
    let p = ui.painter().with_clip_rect(r);
    fill(&p, r, HEAD);
    line(&p, r.left(), r.top(), r.width());
    line(&p, r.left(), r.bottom() - 1.0, r.width());
    let cy = r.center().y;
    let re = ui.interact(r, ui.scope_id().with("maphead"), Sense::CLICK | Sense::DRAG);
    if re.hovered() || re.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical)
    }
    if let (true, Some(q)) = (re.dragged(), re.interact_pointer_pos()) {
        let h = (area.bottom() - q.y + r.height() / 2.0) / area.height();
        a.map_full = h > 0.94;
        a.s.map_h = h.clamp(0.12, 0.9);
        if h < 0.06 {
            a.s.map_open = false
        }
    }
    if re.double_clicked() {
        a.cmds.push(Cmd::MapFull)
    }
    ic(&p, Ic::Treemap, r.left() + 18.0, cy, WH, 1.0);
    tb(&p, r.left() + 33.0, cy, tr!("Treemapa", "Treemap"), WH, 12.0);
    t(&p, r.left() + 123.0, cy, tr!("kolor:", "color:"), DIM, 12.0);
    let (s, mut x) = seg(ui, r.left() + 176.0, cy, &[tr!("typ pliku", "file type"), "plan"], a.s.map_plan as usize);
    if let Some(i) = s {
        a.s.map_plan = i == 1
    }
    let d = a.cur();
    if let Some(Some(t)) = a.trees.get(d as usize) {
        let root = a.disks[d as usize].map.root;
        if root != ROOT && (root as usize) < t.nodes.len() {
            let l = trf!(
                "Wyżej: {}",
                "Up: {}",
                if t.get(root).parent == ROOT {
                    a.disks[d as usize].letter().into()
                } else {
                    elide(t.name(t.get(root).parent), 12.0, 120.0)
                }
            );
            let bw = w(&l, 12.0) + 40.0;
            if button(ui, r4(x + 8.0, cy - 11.0, bw, 22.0), &l, Some(Ic::Undo), St::Plain) {
                a.cmds.push(Cmd::MapUp)
            }
            x += bw + 8.0;
        }
    }
    let mut rx = r.right() - 12.0;
    for (l, c) in [
        (tr!("zamknij", "close"), Cmd::Map),
        (if a.map_full { tr!("zmniejsz", "shrink") } else { tr!("cały ekran", "full screen") }, Cmd::MapFull),
    ] {
        let b = r4(rx - w(l, 12.0) - 6.0, r.top(), w(l, 12.0) + 12.0, r.height());
        let re = ui.interact(b, ui.scope_id().with(l), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, l));
        tr(&p, rx, cy, l, if re.hovered() { WH } else { TX }, 12.0);
        if re.clicked() {
            a.cmds.push(c)
        }
        rx = b.left() - 12.0;
    }
    let leg: Vec<(Color32, String)> = if a.s.map_plan {
        let mut v: Vec<_> =
            a.ov.targets
                .iter()
                .map(|&t| (panes::disk_color(a, Some(t)), trf!("na {}", "to {}", a.disks[t as usize].letter())))
                .collect();
        v.push((RM, tr!("usuwane", "deleted").into()));
        v.push((STAY, tr!("zostaje", "stays").into()));
        v
    } else {
        [
            (Cat::Video, tr!("wideo", "video")),
            (Cat::Image, tr!("obrazy", "images")),
            (Cat::Audio, tr!("dźwięk", "audio")),
            (Cat::Data, tr!("dane", "data")),
            (Cat::App, tr!("programy", "apps")),
            (Cat::System, "system"),
            (Cat::Code, tr!("kod", "code")),
            (Cat::Archive, tr!("archiwa", "archives")),
            (Cat::Other, tr!("inne", "other")),
        ]
        .iter()
        .map(|(c, l)| (cat_color(*c), l.to_string()))
        .collect()
    };
    let lw: f32 = leg.iter().map(|l| w(&l.1, 11.0) + 24.0).sum();
    let lx = rx - 8.0 - lw;
    if lx > x + 60.0 {
        let mut y = lx;
        for (c, l) in leg {
            fill(&p, r4(y, cy - 4.0, 8.0, 8.0), c);
            t(&p, y + 12.0, cy, &l, DIM, 11.0);
            y += w(&l, 11.0) + 24.0
        }
        rx = lx;
    }
    let gx = (x + rx) / 2.0 - 22.0;
    if gx > x + 10.0 {
        for i in 0..9 {
            for j in 0..2 {
                fill(&p, r4(gx + i as f32 * 5.0, cy - 3.0 + j as f32 * 5.0, 2.0, 2.0), DIM)
            }
        }
    }
}
