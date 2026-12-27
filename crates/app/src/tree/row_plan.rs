//! Kolumna Plan: pełny opis w szerokim panelu, sam znak w wąskim.
use super::*;
use super::{hits::plan_sum, row_state::RowState};
use crate::icons::Ic;
use crate::panes::disk_color;
use eframe::egui::Painter;
use px_core::fmt_size;
use px_plan::Kind;

#[allow(clippy::too_many_arguments)]
pub(super) fn row_plan(a: &App, cx: &Cx, p: &Painter, g: &Geo, row: &Row, st: &RowState, cy: f32, sel: bool) {
    let Geo { r, s, c, after, ro, .. } = *g;
    let RowState { real, op, virt, part, hit, prot, .. } = *st;
    let k = row.key;
    if let Some(px) = c.plan {
        let x = r.left() + px;
        let room = r.right() - 14.0 - x;
        if hit {
            if let Some(w) = prot {
                ic(p, Ic::Lock, x + 5.0, cy, DIM, 1.0);
                tm(p, x + 18.0, cy, &trf!("chroniony: {w}", "protected: {w}"), DIM, s, room - 18.0);
            } else {
                check(p, g.check_x(), cy, sel);
                t(
                    p,
                    x + 18.0,
                    cy,
                    if sel { tr!("zaznaczony", "selected") } else { tr!("można usunąć", "can delete") },
                    if sel { WH } else { DIM },
                    s,
                );
            }
        } else if let Some((o, i, n)) = op {
            let del = part.rm;
            match o.kind {
                Kind::Delete => {
                    t(p, x, cy, tr!("× usuń", "× delete"), RM, s);
                }
                Kind::Rename if Some(n) == real.map(|r| r.1) => {
                    tm(
                        p,
                        x,
                        cy,
                        &trf!("nazwa → {}", "name → {}", o.dst.rsplit('\\').next().unwrap_or("")),
                        RN,
                        s,
                        room,
                    );
                }
                Kind::Rename => {}
                _ => {
                    let dst = cx.planned(real.unwrap().0, real.unwrap().1).unwrap_or_default();
                    let cl = disk_color(a, a.ov.dst.get(&i).copied());
                    let tx = if del > 0 { trf!("usuń {}", "delete {}", fmt_size(del)) } else { String::new() };
                    let m = room - if del > 0 { w(&tx, s) + 14.0 } else { 0.0 };
                    let a = if o.kind == Kind::Copy { tr!("kopia →", "copy →") } else { "→" };
                    let e = t(
                        &p,
                        x,
                        cy,
                        &format!("{a} {}", tail(&dst, ((m / (s * CW)) as usize).saturating_sub(a.chars().count() + 1))),
                        cl,
                        s,
                    );
                    if del > 0 {
                        t(p, e + 14.0, cy, &tx, RM, s);
                    }
                }
            }
        } else if let Some(q) = virt {
            match q.src {
                Some((d, i)) => {
                    let o = cx.tree(d).path(i);
                    tm(
                        &p,
                        x,
                        cy,
                        &format!("← {}", tail(&o, ((room / (s * CW)) as usize).saturating_sub(2))),
                        disk_color(a, Some(k.0)),
                        s,
                        room,
                    );
                }
                None => {
                    t(p, x, cy, tr!("+ nowy folder", "+ new folder"), AD, s);
                }
            }
        } else if !matches!(k.1, RKey::Ghost(..)) {
            if after && row.size == 0 && part.mv > 0 {
                t(p, x, cy, tr!("pusty po przeniesieniu", "empty after move"), DIM, s);
            } else if !after && !ro {
                plan_sum(p, x, cy, part, s, room)
            }
        }
    } else {
        // wąski panel: sam znak
        let gx = r.left() + c.size + 16.0;
        if hit {
            if prot.is_some() {
                ic(p, Ic::Lock, g.check_x() + 6.0, cy, DIM, 1.0)
            } else {
                check(p, g.check_x(), cy, sel)
            }
        } else if let Some((o, i, _)) = op.filter(|_| !ro) {
            match o.kind {
                Kind::Delete => ic(p, Ic::Cross, gx, cy, RM, 1.0),
                Kind::Rename => ic(p, Ic::Edit, gx, cy, RN, 1.0),
                _ => {
                    let dd = a.ov.dst.get(&i).copied();
                    let l = dd.map(|d| a.disks[d as usize].letter()).filter(|l| l.ends_with(':'));
                    t(
                        &p,
                        gx - 8.0,
                        cy,
                        &format!("→{}", l.map_or(String::new(), |l| l[..1].to_string())),
                        disk_color(a, dd),
                        s,
                    );
                }
            }
        } else if let Some(q) = virt {
            match q.src {
                Some((d, _)) => {
                    let l = a.disks[d as usize].letter();
                    t(
                        &p,
                        gx - 8.0,
                        cy,
                        &format!("←{}", if l.ends_with(':') { &l[..1] } else { "" }),
                        disk_color(a, Some(k.0)),
                        s,
                    );
                }
                None => ic(p, Ic::Plus, gx, cy, AD, 1.0),
            }
        } else if !after && !ro && (part.mv > 0 || part.rm > 0) {
            // folder, w którym coś się zmieni: kropka w kolorze przeniesienia albo usunięcia
            let cl = if part.mv >= part.rm { disk_color(a, a.ov.targets.first().copied()) } else { RM };
            fill(p, r4(gx - 3.0, cy - 3.0, 6.0, 6.0), cl)
        }
    }
}
