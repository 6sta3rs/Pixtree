//! Duplikaty.
use super::types::tabs;
use super::*;
use crate::icons::Ic;
use crate::menu;
use eframe::egui::{pos2, Rect, Role, Sense, Ui, WidgetInfo};
use px_core::fmt_size;
use std::sync::atomic::Ordering::Relaxed;

pub(crate) fn dups(a: &mut App, ui: &Ui, r: Rect) {
    let d = a.cur();
    let waste: u64 = match (&a.dups, a.trees.get(d as usize)) {
        (Some((x, g)), Some(Some(t))) if *x == d => g.iter().map(|g| t.get(g[0]).size * (g.len() as u64 - 1)).sum(),
        _ => 0,
    };
    let info = a
        .dups
        .as_ref()
        .filter(|g| g.0 == d)
        .map(|(_, g)| {
            trf!(
                "{} {} · do odzyskania {}",
                "{} {} · {} to reclaim",
                g.len(),
                trn!(g.len() as u64, "grupa", "grupy", "grup"; "group", "groups"),
                fmt_size(waste)
            )
        })
        .unwrap_or_default();
    tabs(a, ui, r, 2, &info);
    let p = ui.painter().with_clip_rect(r);
    let b = cut(r, 34.0);
    if let Some((_, j)) = a.dupjob.clone() {
        let (x, y) = (j.done.load(Relaxed), j.total.load(Relaxed));
        t(
            &p,
            b.left() + 34.0,
            b.top() + 34.0,
            &trf!("Porównuję zawartość plików: {} z {}", "Comparing file contents: {} of {}", fmt_size(x), fmt_size(y)),
            TX,
            12.0,
        );
        bar(&p, b.left() + 34.0, b.top() + 56.0, x as f32 / y.max(1) as f32, WH, 100, 10.0);
        if button(ui, r4(b.left() + 34.0, b.top() + 74.0, 100.0, 26.0), "Stop", Some(Ic::Cross), St::Plain) {
            j.cancel.store(true, Relaxed)
        }
        return;
    }
    let (Some((_, g)), Some(tree)) = (a.dups.take_if(|g| g.0 == d), a.trees.get(d as usize).cloned().flatten()) else {
        t(
            &p,
            b.left() + 34.0,
            b.top() + 34.0,
            &trf!(
                "Szuka plików o identycznej zawartości na {}, od 1 MB w górę. Tylko czyta.",
                "Finds files with identical content on {}, 1 MB and larger. Read-only.",
                a.disks.get(d as usize).map(|x| x.letter()).unwrap_or_default()
            ),
            DIM,
            12.0,
        );
        if button(
            ui,
            r4(b.left() + 34.0, b.top() + 54.0, 160.0, 28.0),
            tr!("Szukaj duplikatów", "Find duplicates"),
            Some(Ic::Search),
            if a.trees.get(d as usize).is_some_and(|t| t.is_some()) { St::Primary } else { St::Off },
        ) {
            a.cmds.push(Cmd::DupScan)
        }
        return;
    };
    a.focus = d;
    let foot = 44.0;
    let lb = Rect::from_min_max(b.min, pos2(b.right(), b.bottom() - foot));
    let h = 19.0;
    let rows: usize = g.iter().map(|g| g.len() + 1).sum();
    let s = scroll(a, ui, lb, "dups", rows as f32 * h + 10.0);
    let q = p.with_clip_rect(lb);
    let mut y = lb.top() + 4.0 - s;
    if g.is_empty() {
        t(
            &q,
            b.left() + 34.0,
            b.top() + 34.0,
            tr!("Nie ma duplikatów większych niż 1 MB.", "No duplicates larger than 1 MB."),
            DIM,
            12.0,
        );
    }
    for (gi, v) in g.iter().enumerate() {
        if y > lb.bottom() {
            break;
        }
        if y + (v.len() + 1) as f32 * h < lb.top() {
            y += (v.len() + 1) as f32 * h;
            continue;
        }
        let size = tree.get(v[0]).size;
        let nm = tree.name(v[0]);
        let cat = px_tools::category(nm);
        fill(&q, r4(lb.left(), y, lb.width() - 10.0, h), THEAD);
        ic(&q, cat_icon(cat), lb.left() + 20.0, y + h / 2.0, cat_color(cat), 1.0);
        tb(&q, lb.left() + 36.0, y + h / 2.0, &elide(nm, 12.0, lb.width() * 0.5), WH, 12.0);
        tr(
            &q,
            lb.right() - 20.0,
            y + h / 2.0,
            &trf!(
                "{} × {}, nadmiar {}",
                "{} × {}, {} extra",
                v.len(),
                fmt_size(size),
                fmt_size(size * (v.len() as u64 - 1))
            ),
            DIM,
            12.0,
        );
        y += h;
        for (i, &id) in v.iter().enumerate() {
            let re = ui.interact(
                r4(lb.left(), y, lb.width() - 10.0, h).intersect(lb),
                ui.scope_id().with(("du", gi, i)),
                Sense::click(),
            );
            let on = a.dupsel.contains(&id);
            if re.hovered() {
                fill(&q, re.rect, SOFT)
            }
            let prot = a.prot((d, RKey::Real(id)));
            re.widget_info(|| WidgetInfo::selected(Role::CheckBox, prot.is_none(), on, tree.path(id)));
            if prot.is_some() {
                ic(&q, Ic::Lock, lb.left() + 42.0, y + h / 2.0, DIM, 1.0)
            } else {
                check(&q, lb.left() + 36.0, y + h / 2.0, on)
            }
            tm(
                &q,
                lb.left() + 58.0,
                y + h / 2.0,
                &short(&tree.path(id)),
                if on { RM } else { TX },
                12.0,
                lb.width() - 240.0,
            );
            tr(&q, lb.right() - 20.0, y + h / 2.0, &date(tree.get(id).mtime as u64), DIM, 12.0);
            if re.clicked() && prot.is_none() {
                if !a.dupsel.remove(&id) {
                    a.dupsel.insert(id);
                }
            }
            if re.secondary_clicked() {
                let k = (d, RKey::Real(id));
                a.menu = re.interact_pointer_pos().map(|at| {
                    menu::Menu::new(
                        at,
                        vec![
                            menu::act(Ic::Open, tr!("Pokaż w drzewie", "Show in tree"), "", Cmd::Reveal(k)),
                            menu::act(
                                Ic::Folder,
                                tr!("Pokaż w Eksploratorze", "Show in Explorer"),
                                "",
                                Cmd::ExplorerPath(tree.path(id)),
                            ),
                        ],
                    )
                })
            }
            y += h;
        }
    }
    // co najmniej jedna kopia z każdej grupy musi zostać
    let whole = g.iter().filter(|v| v.iter().all(|i| a.dupsel.contains(i))).count();
    let sel: u64 = a.dupsel.iter().map(|&i| tree.get(i).size).sum();
    let n = a.dupsel.len() as u64;
    let f = r4(b.left(), b.bottom() - foot, b.width(), foot);
    fill(&p, f, PAN);
    line(&p, f.left(), f.top(), f.width());
    tb(
        &p,
        f.left() + 12.0,
        f.center().y,
        &if whole > 0 {
            trf!(
                "W {whole} {} zaznaczone są wszystkie kopie. Zostaw jedną.",
                "All copies are selected in {whole} {}. Keep one.",
                trn!(whole as u64, "grupie", "grupach", "grupach"; "group", "groups")
            )
        } else if n == 0 {
            tr!("Nic nie zaznaczono", "Nothing selected").into()
        } else {
            trf!(
                "Zaznaczone: {n} {} · {}",
                "Selected: {n} {} · {}",
                trn!(n, "plik", "pliki", "plików"; "file", "files"),
                fmt_size(sel)
            )
        },
        if whole > 0 { RM } else { WH },
        12.0,
    );
    let ok = if n > 0 && whole == 0 { St::Plain } else { St::Off };
    if button(
        ui,
        r4(f.right() - 512.0, f.top() + 9.0, 210.0, 26.0),
        tr!("Zaznacz nadmiarowe kopie", "Select extra copies"),
        Some(Ic::Check),
        St::Plain,
    ) {
        a.cmds.push(Cmd::DupSelect)
    }
    if button(
        ui,
        r4(f.right() - 294.0, f.top() + 9.0, 140.0, 26.0),
        tr!("Dodaj do planu", "Add to plan"),
        Some(Ic::Plus),
        ok,
    ) {
        a.cmds.push(Cmd::PlanDel)
    }
    let l = tr!("Do Kosza", "To Recycle Bin");
    if button(ui, r4(f.right() - 146.0, f.top() + 9.0, 134.0, 26.0), l, Some(Ic::Trash), ok) {
        a.cmds.push(Cmd::Recycle)
    }
    a.dups = Some((d, g));
}
