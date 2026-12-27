//! Pasek tytułu z menu i krawędzie okna do zmiany rozmiaru.
use super::*;
use crate::icons::Ic;
use crate::{menu, system::update};
use eframe::egui::{self, pos2, vec2, CursorIcon, Rect, ResizeDirection, Sense, Ui, ViewportCommand};

pub(crate) fn title_bar(a: &mut App, ui: &Ui, r: Rect) {
    let ctx = ui.ctx().clone();
    let p = ui.painter();
    let bar = r4(r.left(), r.top(), r.width(), TITLE);
    fill(p, bar, PAN);
    line(p, r.left(), TITLE, r.width());
    let cy = 15.0;
    let drag = ui.interact(bar, ui.scope_id().with("title"), Sense::CLICK | Sense::DRAG);
    if drag.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag)
    }
    let maxed = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if drag.double_clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maxed))
    }
    ic(p, Ic::Treemap, 20.0, cy, WH, 1.0);
    // zeskanowane dyski, także te ze schowanym panelem
    let names: Vec<String> =
        a.disks.iter().zip(&a.trees).filter(|(d, t)| t.is_some() || d.snap).map(|(d, _)| d.letter()).collect();
    let mut x = tb(
        p,
        34.0,
        cy,
        &if names.is_empty() {
            "pixtree".into()
        } else {
            format!(
                "{} pixtree",
                elide(&names.iter().map(|n| format!("[{n}]")).collect::<Vec<_>>().join(", "), 12.5, 280.0)
            )
        },
        WH,
        12.5,
    ) + 18.0;
    for (i, l) in menu::top_names().iter().enumerate() {
        let b = r4(x, 3.0, w(l, 12.0) + 20.0, 24.0);
        let re = ui.interact(b, ui.scope_id().with(("top", i)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *l));
        let open = a.menu.as_ref().and_then(|m| m.top) == Some(i);
        if open || re.hovered() || i == 5 && a.page == Page::Settings {
            p.rect_filled(b, 3.0, SELB);
        }
        t(p, b.left() + 10.0, cy, l, if open || re.hovered() { WH } else { TX }, 12.0);
        let show = re.clicked() || a.menu.as_ref().is_some_and(|m| m.top.is_some() && !open) && re.hovered();
        if i == 5 {
            if re.clicked() {
                a.menu = None;
                a.cmds.push(if a.page == Page::Settings { Cmd::Back } else { Cmd::Page(Page::Settings) })
            }
        } else if open && re.clicked() {
            a.menu = None
        } else if show {
            let mut m = menu::Menu::new(pos2(b.left(), TITLE), menu::top_items(a, i));
            m.top = Some(i);
            a.menu = Some(m)
        }
        x = b.right();
    }
    if matches!(a.upd, update::State::Found(_) | update::State::Ready(_)) {
        let l = tr!("● Nowa wersja", "● New version");
        let b = r4(x + 8.0, 3.0, w(l, 12.0) + 16.0, 24.0);
        let re = ui.interact(b, ui.scope_id().with("upd"), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, l));
        if re.hovered() {
            p.rect_filled(b, 3.0, SELB);
        }
        t(p, b.left() + 8.0, cy, l, AD, 12.0);
        if re.clicked() {
            a.cmds.push(Cmd::Updates)
        }
    }
    for (i, n) in
        [tr!("Zamknij", "Close"), tr!("Maksymalizuj", "Maximize"), tr!("Minimalizuj", "Minimize")].iter().enumerate()
    {
        let b = r4(r.right() - 38.0 * (i as f32 + 1.0) - 4.0, 0.0, 38.0, TITLE);
        let re = ui.interact(b, ui.scope_id().with(("win", i)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, *n));
        if re.hovered() {
            fill(p, b, if i == 0 { egui::Color32::from_rgb(0xC4, 0x2B, 0x1C) } else { SELB })
        }
        let (c, q) = (b.center().round(), if re.hovered() { WH } else { TX });
        match i {
            0 => ic(p, Ic::Cross, c.x, c.y, q, 1.0),
            1 => {
                p.rect_stroke(
                    Rect::from_center_size(c, vec2(9.0, 9.0)),
                    0.0,
                    egui::Stroke::new(1.0, q),
                    egui::StrokeKind::Inside,
                );
                if maxed {
                    fill(p, r4(c.x - 2.0, c.y - 7.0, 9.0, 1.0), q);
                    fill(p, r4(c.x + 6.0, c.y - 7.0, 1.0, 9.0), q)
                }
            }
            _ => fill(p, r4(c.x - 4.0, c.y, 9.0, 1.0), q),
        }
        if re.clicked() {
            ctx.send_viewport_cmd(match i {
                0 => ViewportCommand::Close,
                1 => ViewportCommand::Maximized(!maxed),
                _ => ViewportCommand::Minimized(true),
            })
        }
    }
}
pub(crate) fn edges(ui: &Ui, r: Rect) {
    use ResizeDirection::*;
    let g = 4.0;
    for (i, (q, d, c)) in [
        (r4(r.left(), r.top(), r.width(), 3.0), North, CursorIcon::ResizeNorth),
        (r4(r.left(), r.bottom() - g, r.width(), g), South, CursorIcon::ResizeSouth),
        (r4(r.left(), r.top(), g, r.height()), West, CursorIcon::ResizeWest),
        (r4(r.right() - g, r.top(), g, r.height()), East, CursorIcon::ResizeEast),
        (r4(r.left(), r.top(), 8.0, 8.0), NorthWest, CursorIcon::ResizeNorthWest),
        (r4(r.right() - 8.0, r.top(), 8.0, 8.0), NorthEast, CursorIcon::ResizeNorthEast),
        (r4(r.left(), r.bottom() - 8.0, 8.0, 8.0), SouthWest, CursorIcon::ResizeSouthWest),
        (r4(r.right() - 8.0, r.bottom() - 8.0, 8.0, 8.0), SouthEast, CursorIcon::ResizeSouthEast),
    ]
    .into_iter()
    .enumerate()
    {
        let re = ui.interact(q, ui.scope_id().with(("edge", i)), Sense::DRAG);
        if re.hovered() {
            ui.ctx().set_cursor_icon(c)
        }
        if re.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(d))
        }
    }
}
