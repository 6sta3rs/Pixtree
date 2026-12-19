//! Przeciąganie wierszy: gdzie spadną i czy się zmieszczą.
use super::*;
use crate::{commands::*, model::*, state::*, widgets::*};
use eframe::egui::{self, vec2, CursorIcon, Key as K, Order, Rect, Stroke, StrokeKind, Ui};
use px_core::fmt_size;

pub(crate) fn drag_over(a: &mut App, ui: &Ui, k: Key, rr: Rect) {
    let Some(Drag::Rows { keys, .. }) = &a.drag else { return };
    let keys = keys.clone();
    let ctx = ui.ctx();
    let cx = a.cx();
    let to = if cx.is_dir(k) { k } else { cx.parent(k).unwrap_or(k) };
    let dir = cx.path(to).trim_end_matches('\\').to_string();
    let bad = keys.iter().any(|&x| px_core::inside(&dir, &cx.path(x)));
    let d = to.0 as usize;
    let sizes: u64 = keys.iter().map(|&x| cx.size(x, true).0).sum();
    let col = if bad {
        RM
    } else {
        let i = a.ov.targets.iter().position(|&t| t as usize == d).unwrap_or(a.ov.targets.len());
        DISKS[i % DISKS.len()]
    };
    let p = ctx.layer_painter(egui::LayerId::new(Order::Middle, egui::Id::unique("drop")));
    p.rect_stroke(rr.shrink(0.5), 0.0, Stroke::new(1.0, col), StrokeKind::Inside);
    let one = keys.len() == 1;
    let title = if one {
        cx.name(keys[0])
    } else {
        format!("{} {}", keys.len(), trn!(keys.len() as u64, "element", "elementy", "elementów"; "item", "items"))
    };
    let mut l = vec![];
    if one {
        let k = keys[0];
        match (k.1, cx.real(k)) {
            (RKey::Virt(_), Some((d, i))) => {
                l.push(Line(tr!("skąd", "from"), cx.tree(d).path(i), TX));
                l.push(Line(tr!("było", "was"), cx.path(k), DIM))
            }
            (_, Some((d, i))) => {
                l.push(Line(tr!("skąd", "from"), cx.tree(d).path(i), TX));
                if let Some(o) = cx.planned(d, i) {
                    l.push(Line(tr!("było", "was"), o, DIM))
                }
            }
            _ => {}
        }
    }
    if bad {
        l.push(Line(
            tr!("dokąd", "to"),
            tr!("folder nie może trafić do samego siebie", "a folder cannot go into itself").into(),
            RM,
        ))
    } else {
        l.push(Line(tr!("dokąd", "to"), if one { format!("{dir}\\{title}") } else { format!("{dir}\\") }, col));
        let (now, _) = a.ov.free_after(d, a.disks[d].d.free);
        // to, co już miało trafić na ten dysk, nie zajmie miejsca drugi raz
        let here: u64 = keys.iter().filter(|x| x.0 as usize == d).map(|&x| cx.size(x, true).0).sum();
        let need = sizes - here.min(sizes);
        l.push(if need <= now {
            Line(tr!("miejsce", "space"), trf!("zmieści się, zostanie {}", "fits, {} left", fmt_size(now - need)), AD)
        } else {
            Line(tr!("miejsce", "space"), trf!("brakuje {}", "{} short", fmt_size(need - now)), RM)
        });
    }
    if let Some(q) = ctx.pointer_hover_pos() {
        card(ctx, q + vec2(18.0, 14.0), &title, &fmt_size(sizes), &l, col, 34.0)
    }
    ctx.set_cursor_icon(if bad { CursorIcon::NoDrop } else { CursorIcon::Grabbing });
    if ctx.input(|i| i.pointer.any_released()) {
        if !bad {
            a.cmds.push(Cmd::DragTo(keys, to))
        }
        a.drag = None
    }
}
/// Wołane raz na klatkę po panelach: start i koniec przeciągania wierszy.
pub fn drag_end(a: &mut App, ctx: &egui::Context) {
    let (pos, rel, esc) = ctx.input(|i| (i.pointer.interact_pos(), i.pointer.any_released(), i.key_pressed(K::Escape)));
    if let Some(Drag::Rows { at, live, keys, .. }) = &mut a.drag {
        if let Some(p) = pos {
            if (p - *at).length() > 6.0 {
                *live = true
            }
        }
        if rel || esc || keys.is_empty() {
            a.drag = None
        }
    }
}
