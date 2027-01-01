//! Przegląd, wykonywanie i wynik planu; wspólny pasek kroków i lista operacji.
mod cards;
mod exec;
mod result;
mod review;

use cards::{column, heading, number, refocus};
pub(crate) use cards::{whole, wrap};
pub(super) use exec::exec;
pub(super) use result::result;
pub(super) use review::review;

use super::*;
use crate::icons::Ic;
use crate::panes;
use eframe::egui::{pos2, vec2, Color32, Rect, Role, Sense, Stroke, Ui, WidgetInfo};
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
/// Pasek kroków planu; zwraca miejsce pod nim. W trakcie wykonywania nie ma dokąd wracać, więc kroki nie są linkami.
pub(crate) fn steps(a: &mut App, ui: &Ui, r: Rect, at: usize, bad: usize) -> Rect {
    let p = ui.painter().with_clip_rect(r);
    title(&p, r, None, "", "");
    let (cy, mut x) = (r.top() + 17.0, r.left() + 22.0);
    let busy = a.exec.as_ref().is_some_and(|e| e.report.is_none());
    let names = [
        tr!("Wybierz zmiany", "Choose changes"),
        tr!("Sprawdź", "Check"),
        tr!("Wykonaj", "Run"),
        tr!("Wynik", "Result"),
    ];
    for (i, l) in names.into_iter().enumerate() {
        let (on, done) = (i == at, i < at);
        let link = done && !busy && i < 2;
        let b = r4(x - 12.0, cy - 13.0, w(l, 12.0) + 36.0, 26.0);
        let re = ui.interact(b, ui.scope_id().with(("step", i)), if link { Sense::click() } else { Sense::hover() });
        re.widget_info(|| {
            let role = if link { Role::Link } else { Role::Label };
            WidgetInfo::selected(role, true, on, trf!("Krok {}: {l}", "Step {}: {l}", i + 1))
        });
        let c = if on || link && re.hovered() {
            WH
        } else if done {
            AD
        } else {
            DIM
        };
        if on {
            p.circle_filled(pos2(x, cy), 9.0, WH);
        } else {
            p.circle_stroke(pos2(x, cy), 8.5, Stroke::new(1.0, if done { AD } else { GD }));
        }
        if done {
            ic(&p, Ic::Check, x, cy, AD, 1.0)
        } else {
            let n = (i + 1).to_string();
            tb(&p, x - 3.0, cy, &n, if on { BG } else { DIM }, 11.0);
        }
        x = if on { tb(&p, x + 18.0, cy, l, c, 12.0) } else { t(&p, x + 18.0, cy, l, c, 12.0) };
        if on && bad > 0 {
            let what = trn!(bad as u64, "problem", "problemy", "problemów"; "problem", "problems");
            x = t(&p, x + 8.0, cy, &format!("· {bad} {what}"), RM, 12.0)
        }
        if i < 3 {
            t(&p, x + 14.0, cy, "›", GD, 12.0);
            x += 46.0
        }
        if re.clicked() {
            if i == 0 {
                a.show_plan();
            }
            a.cmds.push(Cmd::Page(if i == 0 { Page::Tree } else { Page::Review }))
        }
    }
    cut(r, 34.0)
}
pub(crate) fn op_rows(
    a: &mut App,
    ui: &Ui,
    r: Rect,
    name: &'static str,
    rows: &[(Op, u64, String, Color32, Ic)],
) -> Option<(usize, bool)> {
    const H: f32 = 22.0;
    let p = ui.painter().with_clip_rect(r);
    let (x, w0) = (r.left(), r.width());
    // w wąskim oknie ustępuje kolumna stanu: cały tekst jest w dymku i na karcie
    let st = if w0 < 700.0 { 130.0 } else { 170.0 };
    let cols = [x + w0 * 0.42, r.right() - st, r.right() - st + 18.0];
    fill(&p, r4(x, r.top(), w0, 21.0), THEAD);
    line(&p, x, r.top() + 20.0, w0);
    let cy = r.top() + 10.0;
    t(&p, x + 12.0, cy, tr!("Co", "What"), DIM, 11.0);
    t(&p, cols[0], cy, tr!("Dokąd", "Where to"), DIM, 11.0);
    tr(&p, cols[1], cy, tr!("Rozmiar", "Size"), DIM, 11.0);
    t(&p, cols[2], cy, tr!("Stan", "Status"), DIM, 11.0);
    let b = cut(r, 21.0);
    let s = scroll(a, ui, b, name, rows.len() as f32 * H + 8.0);
    let p = p.with_clip_rect(b);
    let mut hit = None;
    let first = (s / H) as usize;
    for (i, (o, size, st, c, icon)) in rows.iter().enumerate().skip(first).take((b.height() / H) as usize + 2) {
        let y = b.top() + 2.0 + i as f32 * H - s;
        let rr = r4(x, y, w0 - 10.0, H);
        let to = match o.kind {
            Kind::Delete => tr!("usuń", "delete").to_string(),
            Kind::NewDir => tr!("nowy folder", "new folder").into(),
            Kind::Rename => trf!("nazwa → {}", "name → {}", o.dst.rsplit('\\').next().unwrap_or("")),
            Kind::Copy => trf!("kopia {}", "copy {}", o.dst),
            _ => o.dst.clone(),
        };
        let re = ui.interact(rr.intersect(b), ui.scope_id().with((name, i)), Sense::click());
        re.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{}: {st}", o.src)));
        if re.hovered() {
            fill(&p, rr, SOFT)
        }
        let cy = y + H / 2.0;
        ic(&p, *icon, x + 18.0, cy, *c, 1.0);
        // najpierw nazwa, po której się szuka, potem szaro folder
        let src = short(&o.src);
        let (dir, leaf) = src.trim_end_matches('\\').rsplit_once('\\').unwrap_or(("", &src));
        let end = tm(&p, x + 32.0, cy, leaf, if o.kind == Kind::Delete { RM } else { WH }, 12.0, cols[0] - x - 44.0);
        let room = cols[0] - end - 22.0;
        if room > 60.0 {
            tm(&p, end + 10.0, cy, &tail(dir, (room / (11.0 * CW)) as usize), DIM, 11.0, room);
        }
        // `tail` nie skraca nazwy, więc długa bez `tm` weszłaby na rozmiar
        let room = cols[1] - cols[0] - 74.0;
        tm(&p, cols[0], cy, &tail(&to, (room / (12.0 * CW)) as usize), op_color(a, o), 12.0, room);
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
        re.on_hover_text(format!("{}\n→ {to}\n{st}", o.src));
    }
    hit
}
pub(crate) fn reveal(a: &mut App, path: &str) {
    if let Some(k) = a.cx().at(path) {
        a.cmds.push(Cmd::Reveal(k))
    }
}
