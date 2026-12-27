//! Przegląd, wykonywanie i wynik planu; wspólna lista operacji.
mod exec;
mod result;
mod review;

pub(super) use exec::exec;
pub(super) use result::result;
pub(super) use review::review;

use super::*;
use crate::icons::Ic;
use crate::panes;
use eframe::egui::{Color32, Rect, Sense, Ui};
use px_core::fmt_size;
use px_plan::{Kind, Op};

pub(crate) fn op_size(a: &App, i: usize) -> u64 {
    a.ov.net.get(&i).map_or(0, |x| x.0)
}
pub(crate) fn op_color(a: &App, o: &Op) -> Color32 {
    match o.kind {
        Kind::Delete => RM,
        Kind::Rename => RN,
        Kind::NewDir => AD,
        _ => panes::disk_color(a, disk_of(&a.roots(), &a.trees, &o.dst).map(|d| d as u8)),
    }
}
pub(crate) fn op_rows(
    a: &mut App,
    ui: &Ui,
    r: Rect,
    name: &'static str,
    rows: &[(Op, u64, String, Color32, Ic)],
) -> Option<(usize, bool)> {
    let p = ui.painter().with_clip_rect(r);
    let (x, w0) = (r.left(), r.width());
    let cols = [x + w0 * 0.46, r.right() - 170.0, r.right() - 152.0];
    fill(&p, r4(x, r.top(), w0, 21.0), THEAD);
    line(&p, x, r.top() + 20.0, w0);
    let cy = r.top() + 10.0;
    t(&p, x + 12.0, cy, tr!("Co", "What"), DIM, 11.0);
    t(&p, cols[0], cy, tr!("Dokąd", "Where to"), DIM, 11.0);
    tr(&p, cols[1], cy, tr!("Rozmiar", "Size"), DIM, 11.0);
    t(&p, cols[2], cy, tr!("Stan", "Status"), DIM, 11.0);
    let b = cut(r, 21.0);
    let s = scroll(a, ui, b, name, rows.len() as f32 * 19.0 + 8.0);
    let p = p.with_clip_rect(b);
    let mut hit = None;
    let first = (s / 19.0) as usize;
    for (i, (o, size, st, c, icon)) in rows.iter().enumerate().skip(first).take((b.height() / 19.0) as usize + 2) {
        let y = b.top() + 2.0 + i as f32 * 19.0 - s;
        let rr = r4(x, y, w0 - 10.0, 19.0);
        let re = ui.interact(rr.intersect(b), ui.scope_id().with((name, i)), Sense::click());
        re.widget_info(|| {
            eframe::egui::WidgetInfo::labeled(eframe::egui::Role::Button, true, format!("{}: {st}", o.src))
        });
        if re.hovered() {
            fill(&p, rr, SOFT)
        }
        let cy = y + 9.5;
        ic(&p, *icon, x + 18.0, cy, *c, 1.0);
        let col = op_color(a, o);
        let room = cols[0] - x - 46.0;
        t(
            &p,
            x + 32.0,
            cy,
            &tail(&short(&o.src), (room / (12.0 * CW)) as usize),
            if o.kind == Kind::Delete { RM } else { WH },
            12.0,
        );
        let to = match o.kind {
            Kind::Delete => tr!("usuń", "delete").to_string(),
            Kind::NewDir => tr!("nowy folder", "new folder").into(),
            Kind::Rename => trf!("nazwa → {}", "name → {}", o.dst.rsplit('\\').next().unwrap_or("")),
            Kind::Copy => trf!("kopia {}", "copy {}", o.dst),
            _ => o.dst.clone(),
        };
        t(&p, cols[0], cy, &tail(&to, ((cols[1] - cols[0] - 80.0) / (12.0 * CW)) as usize), col, 12.0);
        if *size > 0 {
            tr(&p, cols[1], cy, &fmt_size(*size), WH, 12.0);
        }
        tm(&p, cols[2], cy, st, *c, 12.0, r.right() - cols[2] - 12.0);
        if re.double_clicked() {
            hit = Some((i, false))
        }
        if re.secondary_clicked() {
            hit = Some((i, true))
        }
    }
    hit
}
pub(crate) fn reveal(a: &mut App, path: &str) {
    if let Some(k) = a.cx().at(path) {
        a.cmds.push(Cmd::Reveal(k))
    }
}
