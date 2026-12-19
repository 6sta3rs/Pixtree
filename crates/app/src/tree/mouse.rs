//! Klik, dwuklik, prawy przycisk i początek przeciągania w drzewie.
use super::*;
use super::{hits::*, scroll::row_at};
use crate::menu;
use eframe::egui::{self, Context, Rect};
use px_core::ROOT;

pub(super) fn mouse(a: &mut App, ctx: &Context, re: &egui::Response, body: Rect, g: &Geo, v: &mut View) {
    let Geo { r, c, vid, ro, hits_on, .. } = *g;
    let mods = ctx.input(|i| i.modifiers);
    let hitp = re.interact_pointer_pos();
    if let (Some(q), true) = (hitp, re.clicked() || re.double_clicked() || re.secondary_clicked() || re.drag_started())
    {
        a.focus = vid;
        if a.edit.is_some() {
            a.finish_edit(true)
        }
        // przy przeciąganiu liczy się miejsce wciśnięcia
        let q = if re.drag_started() { ctx.input(|i| i.pointer.press_origin()).unwrap_or(q) } else { q };
        match row_at(v, body, g.h, q.y).map(|i| (i, v.rows[i].clone())) {
            Some((i, row)) => {
                let k = row.key;
                let ex = g.exp_x(&row);
                let on_exp = row.exp && (q.x - ex).abs() < 9.0;
                let cb = hits_on
                    && is_hit(a, k)
                    && c.plan.is_some_and(|p| q.x > r.left() + p - 6.0 && q.x < r.left() + p + 150.0);
                if row.more > 0 {
                    if re.clicked() {
                        v.full.insert(k);
                        a.rev += 1
                    }
                } else if on_exp && re.clicked() {
                    toggle(a, v, k);
                    a.rev += 1
                } else if cb && re.clicked() {
                    if a.prot(k).is_none() {
                        if !v.sel.remove(&k) {
                            v.sel.insert(k);
                        }
                        if a.qmode == 2 {
                            a.rev += 1
                        }
                    }
                } else if re.secondary_clicked() {
                    if !v.sel.contains(&k) {
                        v.sel.clear();
                        v.sel.insert(k);
                    }
                    v.active = Some(k);
                    v.anchor = Some(k);
                    if !ro {
                        *a.view(vid) = std::mem::take(v);
                        a.menu = Some(menu::row_menu(a, k, q, false));
                        *v = std::mem::take(a.view(vid))
                    }
                } else if re.drag_started() && !ro {
                    if !v.sel.contains(&k) {
                        v.sel.clear();
                        v.sel.insert(k);
                        v.active = Some(k)
                    }
                    let keys = v.sel.iter().copied().filter(|k| k.1 != RKey::Real(ROOT)).collect();
                    a.drag = Some(Drag::Rows { keys, at: q, live: false })
                } else if re.double_clicked() && !on_exp {
                    if row.exp {
                        toggle(a, v, k);
                        a.rev += 1
                    } else {
                        v.sel.clear();
                        v.sel.insert(k);
                        a.cmds.push(Cmd::Open)
                    }
                } else if re.clicked() {
                    if mods.shift {
                        let from =
                            v.anchor.and_then(|x| v.rows.iter().position(|r| r.key == x && r.more == 0)).unwrap_or(i);
                        if !mods.command {
                            v.sel.clear()
                        }
                        let (x, y) = (from.min(i), from.max(i));
                        v.sel.extend(v.rows[x..=y].iter().filter(|r| r.more == 0).map(|r| r.key));
                        v.active = Some(k)
                    } else if mods.command {
                        if !v.sel.remove(&k) {
                            v.sel.insert(k);
                        }
                        v.active = Some(k);
                        v.anchor = Some(k)
                    } else {
                        v.sel.clear();
                        v.sel.insert(k);
                        v.active = Some(k);
                        v.anchor = Some(k)
                    }
                }
            }
            None => {
                if re.clicked() {
                    v.sel.clear()
                }
            }
        }
        ctx.request_repaint();
    }
}
