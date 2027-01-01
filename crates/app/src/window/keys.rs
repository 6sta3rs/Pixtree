//! Skróty klawiszowe i chodzenie po drzewie z klawiatury.
use super::owner::*;
use super::*;
use crate::menu;
use crate::{panes::preset, tree::toggle};
use eframe::egui::{self, pos2, Key as K, Modifiers};
use px_core::ROOT;

/// Skróty klawiszowe. Najpierw ustala, czyja jest klawiatura (`Owner`).
pub fn keys(a: &mut App, ctx: &egui::Context) {
    let own = owner(a, ctx);
    let m = |c, s, al| Modifiers { command: c, ctrl: c, shift: s, alt: al, ..Default::default() };
    let hit = |md: Modifiers, k: K| ctx.input_mut(|i| i.consume_key(md, k));
    if own == Owner::Dialog {
        a.menu = None; // menu otwarte przed oknem zabierałoby mu klawisze
        if hit(Modifiers::NONE, K::Escape) {
            a.cmds.extend(dialog(a))
        }
        return;
    }
    if hit(m(true, false, false), K::F) || hit(m(true, false, false), K::K) {
        a.qfocus = true;
        if a.page != Page::Types {
            a.page = Page::Tree
        }
    }
    if a.edit.is_some() && !ctx.text_edit_focused() && hit(Modifiers::NONE, K::Escape) {
        a.edit = None
    }
    if own == Owner::Popup {
        return;
    }
    for (md, k, c) in [
        (m(true, false, false), K::O, Cmd::PickDialog(Pick::Scan)),
        (m(true, false, false), K::P, Cmd::PlanCheck),
        (m(true, false, false), K::J, Cmd::Ai(AiCmd::Chat(None))),
        (m(true, false, false), K::B, Cmd::Page(Page::Bench)),
        (m(true, false, false), K::H, Cmd::Page(Page::History)),
        (m(false, false, false), K::F5, Cmd::ScanShown(None)),
        (m(false, false, false), K::F11, Cmd::MapFull),
        (m(true, false, false), K::Num1, Cmd::Page(Page::Tree)),
        (m(true, false, false), K::Num2, Cmd::Columns),
        (m(true, false, false), K::Num3, Cmd::Page(Page::Struct)),
        (m(true, false, false), K::Num4, Cmd::Page(Page::Types)),
    ] {
        if hit(md, k) {
            a.cmds.push(c)
        }
    }
    let drop_focus = || {
        ctx.memory_mut(|m| {
            if let Some(f) = m.focused() {
                m.surrender_focus(f)
            }
        })
    };
    if hit(Modifiers::NONE, K::Escape) {
        if a.drag.is_some() {
            a.drag = None
        } else if a.chat_shown() && (a.chat_typing || a.query.is_empty()) {
            a.chat_open = false;
            drop_focus()
        } else if !a.query.is_empty() {
            a.end_search();
            drop_focus()
        } else if a.page != Page::Tree && a.page != Page::Start {
            if a.bench.is_some() {
                a.cmds.push(Cmd::BenchStop)
            } else if a.page != Page::Exec {
                a.cmds.push(Cmd::Back)
            }
        } else if a.map_full {
            a.map_full = false
        } else if a.views.get(&a.focus).is_some_and(|v| v.sel.len() > 1) {
            a.cmds.push(Cmd::ClearSel)
        } else if let Some(d) = a.shown().into_iter().find(|&d| a.disks[d as usize].job.is_some()) {
            a.cmds.push(Cmd::StopScan(d))
        }
        return;
    }
    if own == Owner::Field {
        return;
    }
    // przytrzymane Ctrl+Z to jedno cofnięcie
    ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Key { key: K::Z, repeat: true, .. })));
    if hit(m(true, false, false), K::Z) {
        a.cmds.push(Cmd::Undo)
    }
    if !matches!(a.page, Page::Tree | Page::Struct) {
        return;
    }
    for (md, k, c) in [
        (m(true, false, false), K::E, Cmd::Explorer),
        (m(true, false, false), K::T, Cmd::Terminal),
        (m(true, true, false), K::C, Cmd::CopyPath),
        (m(false, false, true), K::Enter, Cmd::Props),
    ] {
        if hit(md, k) {
            a.cmds.push(c)
        }
    }
    // panel TERAZ w Strukturze jest tylko do oglądania
    if a.focus != ST_L {
        for (md, k, c) in [
            (m(false, false, false), K::F6, Cmd::PickDialog(Pick::Move)),
            (m(false, false, false), K::F2, Cmd::Rename),
            (m(true, false, false), K::N, Cmd::NewDir(None)),
            (m(true, false, false), K::W, Cmd::Toggle(a.cur())),
            (m(false, false, false), K::P, Cmd::PlanDel),
        ] {
            if hit(md, k) {
                a.cmds.push(c)
            }
        }
    }
    // ctrl+c dociera jako zdarzenie kopiowania
    if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) && !a.targets().is_empty() {
        a.cmds.push(Cmd::CopyPath)
    }
    if hit(Modifiers::NONE, K::M) {
        let t = a.active_real();
        if a.s.map_open || t.is_none() {
            a.cmds.push(Cmd::Map)
        } else if let Some((d, i)) = t {
            a.cmds.push(Cmd::MapZoom(d, i))
        }
    }
    let f = a.focus;
    // Windows zamienia Shift+Del na zdarzenie "wytnij"
    let del = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::SHIFT, K::Delete)
                || i.modifiers.shift && i.events.iter().any(|e| matches!(e, egui::Event::Cut)),
            i.consume_key(Modifiers::NONE, K::Delete),
        )
    });
    if f != ST_L {
        if del.0
            && a.chosen()
            && !a.targets().is_empty()
            && a.targets().iter().all(|k| matches!(k.1, RKey::Real(_)) && k.1 != RKey::Real(ROOT))
        {
            let k = a.targets()[0];
            let mut x = menu::row_menu(a, k, menu_at(a, k), false);
            x.items.retain(|i| matches!(i, menu::Item::Act(a) if a.danger));
            x.confirm = true;
            a.menu = Some(x)
        }
        if del.1 {
            a.cmds.push(if a.s.del_key == 1 || f == ST_R { Cmd::PlanDel } else { Cmd::Recycle })
        }
    }
    if a.map_full {
        if !a.trees.is_empty() && hit(Modifiers::NONE, K::Backspace) {
            a.cmds.push(Cmd::MapUp)
        }
        return;
    }
    if own == Owner::Button || !a.views.contains_key(&f) {
        return;
    }
    // klawisz menu działa jak prawy przycisk na aktywnym wierszu
    if hit(Modifiers::SHIFT, K::F10) || hit(Modifiers::NONE, K::Menu) {
        if let Some(k) = a.views[&f].active.filter(|_| f != ST_L) {
            if !a.targets().contains(&k) {
                a.select(f, k)
            }
            a.menu = Some(menu::row_menu(a, k, menu_at(a, k), false))
        }
        return;
    }
    let (h, ..) = preset(a.s.dense);
    let mut v = std::mem::take(a.view(f));
    let at = v.active.and_then(|k| row_of(&v.rows, k));
    let page = ((v.rect.0.height().max(0.0) / h) as isize - 3).max(1);
    let shift = ctx.input(|i| i.modifiers.shift);
    let mv = ctx.input_mut(|i| {
        let mut k = |x: K| i.consume_key(Modifiers::NONE, x) || i.consume_key(Modifiers::SHIFT, x);
        if k(K::ArrowDown) {
            1
        } else if k(K::ArrowUp) {
            -1
        } else if k(K::PageDown) {
            page
        } else if k(K::PageUp) {
            -page
        } else if k(K::Home) {
            isize::MIN / 2
        } else if k(K::End) {
            isize::MAX / 2
        } else {
            0
        }
    });
    if let Some(to) = step(&v.rows, at, mv).filter(|_| mv != 0) {
        let k = v.rows[to].key;
        if shift {
            let x = v.anchor.and_then(|x| row_of(&v.rows, x)).unwrap_or(to);
            v.sel = v.rows[x.min(to)..=x.max(to)].iter().filter(|r| r.more == 0).map(|r| r.key).collect()
        } else {
            v.sel.clear();
            v.sel.insert(k);
            v.anchor = Some(k)
        }
        v.active = Some(k);
        let y = to as f32 * h;
        let bh = v.rect.0.height() - 21.0;
        if y < v.scroll {
            v.scroll = y
        } else if y + h * 1.5 > v.scroll + bh {
            v.scroll = y + h * 1.5 - bh
        }
    }
    if let Some(row) = at.map(|i| v.rows[i].clone()) {
        let k = row.key;
        for (key, open) in [(K::ArrowRight, true), (K::ArrowLeft, false)] {
            if row.exp && hit(Modifiers::SHIFT, key) {
                a.cmds.push(Cmd::ExpandAll(k, open))
            }
        }
        if hit(Modifiers::NONE, K::ArrowRight) && row.exp {
            if !row.open {
                v.open.insert(k);
                a.rev += 1
            }
        }
        if hit(Modifiers::NONE, K::ArrowLeft) {
            if row.open {
                toggle(a, &mut v, k);
                a.rev += 1
            } else if let Some(p) = a.cx().parent(k).filter(|&p| row_of(&v.rows, p).is_some()) {
                // w „tylko trafienia” folderu nadrzędnego nie widać, a Del usunąłby go w całości
                v.active = Some(p);
                v.sel = [p].into();
                v.reveal = true
            }
        }
        if hit(Modifiers::NONE, K::Enter) {
            if row.exp {
                toggle(a, &mut v, k);
                a.rev += 1
            } else {
                a.cmds.push(Cmd::Open)
            }
        }
        if hit(Modifiers::NONE, K::Space) && a.prot(k).is_none() {
            if !v.sel.remove(&k) {
                v.sel.insert(k);
            }
        }
    }
    a.views.insert(f, v);
}
/// Gdzie otworzyć menu z klawiatury: przy nazwie wiersza w aktywnym panelu.
fn menu_at(a: &App, k: Key) -> egui::Pos2 {
    let v = &a.views[&a.focus];
    pos2(v.rect.0.left() + 180.0, v.pos.get(&k).copied().unwrap_or(200.0))
}
