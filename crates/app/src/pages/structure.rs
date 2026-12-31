//! Struktura: teraz i szkic obok siebie.
use super::*;
use crate::icons::Ic;
use crate::{panes, tree};
use eframe::egui::{self, pos2, Rect, Ui};
use px_core::ROOT;
use px_plan::{Kind, Level};

pub(crate) fn structure(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    // obok czatu w małym oknie zostaje sam szkic: strona TERAZ jest tylko do oglądania
    let one = r.width() < 700.0;
    if one {
        title(&p, r, None, "", ""); // samych przycisków starcza na całą szerokość
        if a.focus == ST_L {
            a.focus = ST_R
        }
    } else {
        title(&p, r, Some(Ic::Model), tr!("Struktura: TERAZ → SZKIC", "Structure: NOW → DRAFT"), "");
        t(&p, r.left() + 236.0, r.top() + 17.0, tr!("pliki na dysku bez zmian", "files on disk unchanged"), AD, 12.0);
    }
    let cy = r.top() + 17.0;
    let (er, wa) = a.count_issues();
    let mut x = r.right() - 12.0;
    let b = |l: &str, i: Ic, st: St, x: &mut f32| {
        let wd = w(l, 12.0) + 40.0;
        *x -= wd;
        let c = button(ui, r4(*x, cy - 12.0, wd, 24.0), l, Some(i), st);
        *x -= 8.0;
        c
    };
    let has = if a.plan.ops.is_empty() { St::Off } else { St::Primary };
    if b(tr!("Sprawdź plan", "Check plan"), Ic::Check, has, &mut x) {
        a.cmds.push(Cmd::PlanCheck)
    }
    let s = format!(
        "{er} {}, {wa} {}",
        trn!(er, "problem", "problemy", "problemów"; "problem", "problems"),
        trn!(wa, "uwaga", "uwagi", "uwag"; "warning", "warnings")
    );
    x = tr(
        &p,
        x - 6.0,
        cy,
        &s,
        if er > 0 {
            RM
        } else if wa > 0 {
            HIT
        } else {
            DIM
        },
        12.0,
    ) - 14.0;
    if b(tr!("Nowy folder", "New folder"), Ic::Plus, St::Plain, &mut x) {
        a.cmds.push(Cmd::NewDir(None))
    }
    if b(tr!("Cofnij", "Undo"), Ic::Undo, if a.undo.is_empty() { St::Off } else { St::Plain }, &mut x) {
        a.cmds.push(Cmd::Undo)
    }
    let body = cut(r, 34.0);
    let m = if one { body.left() - 14.0 } else { (body.left() + body.width() * 0.4).round() };
    let src = a.shown().first().copied().unwrap_or(0);
    // lista dysków może być jeszcze pusta
    if a.trees.get(src as usize).is_none_or(|t| t.is_none()) {
        t(
            &p,
            body.left() + 34.0,
            body.top() + 34.0,
            tr!("Najpierw przeskanuj dysk.", "Scan a drive first."),
            DIM,
            12.0,
        );
        return;
    }
    // na górze dyski źródłowe, pod nimi cele planu i reszta pokazanych
    let mut ds = vec![src];
    for d in a.ov.targets.iter().copied().chain(a.shown()) {
        if !ds.contains(&d) && a.trees[d as usize].is_some() {
            ds.push(d)
        }
    }
    let roots: Vec<Key> = ds.iter().map(|&d| (d, RKey::Real(ROOT))).collect();
    if !one {
        tree::tree(a, ui, Rect::from_min_max(body.min, pos2(m - 14.0, body.bottom())), ST_L, &roots[..1], false);
        fill(&p, Rect::from_min_max(pos2(m - 14.0, body.top()), pos2(m + 14.0, body.bottom())), THEAD);
    }
    tree::tree(a, ui, Rect::from_min_max(pos2(m + 14.0, body.top()), body.max), ST_R, &roots, true);
    if let Some(v) = a.views.get(&ST_L).filter(|_| !one) {
        for (k, y) in &v.pos {
            if let Some(&i) = a.cx().real(*k).and_then(|r| a.ov.mark.get(&r)) {
                let (c, i2) = match a.plan.ops[i].kind {
                    Kind::Delete => (RM, Ic::Cross),
                    Kind::Rename => (RN, Ic::Edit),
                    _ => (panes::disk_color(a, a.ov.dst.get(&i).copied()), Ic::Move),
                };
                if *y > body.top() + 24.0 {
                    ic(&p, i2, m, *y, c, 1.0)
                }
            }
        }
    }
    // uwagi po sprawdzeniu, błędy na górze
    if !a.issues.is_empty() && !a.checking {
        let mut v: Vec<&px_plan::Issue> = a.issues.iter().collect();
        v.sort_by_key(|x| x.level == Level::Warn);
        let more = v.len().saturating_sub(3);
        v.truncate(3);
        let h = 34.0 + v.len() as f32 * 36.0 + if more > 0 { 18.0 } else { 0.0 };
        let c = r4(body.right() - 372.0, body.bottom() - h - 12.0, 360.0, h);
        let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, ui.scope_id().with("uwagi")));
        boxed(&p, c, PAN, EDGE2);
        tb(&p, c.left() + 12.0, c.top() + 17.0, tr!("Uwagi po sprawdzeniu", "Check results"), WH, 12.0);
        for (i, x) in v.iter().enumerate() {
            let y = c.top() + 42.0 + i as f32 * 36.0;
            let (col, ico) = if x.level == Level::Error { (RM, Ic::Cross) } else { (HIT, Ic::Warn) };
            ic(&p, ico, c.left() + 20.0, y, col, 1.0);
            let name =
                x.op.and_then(|i| a.plan.ops.get(i))
                    .map(|o| format!("{}: ", o.src.rsplit('\\').next().unwrap_or("")))
                    .unwrap_or_default();
            tm(&p, c.left() + 36.0, y, &format!("{name}{}", x.title), WH, 12.0, 312.0);
            tm(&p, c.left() + 36.0, y + 15.0, &x.text, DIM, 11.0, 312.0);
        }
        if more > 0 {
            t(
                &p,
                c.left() + 36.0,
                c.bottom() - 14.0,
                &trf!("i jeszcze {more}, wszystkie w przeglądzie planu", "and {more} more, all in the plan review"),
                DIM,
                11.0,
            );
        }
    }
    // zaznaczenie po lewej pokazuje to samo miejsce w szkicu
    if a.focus == ST_L {
        if let Some((d, i)) = a.views.get(&ST_L).and_then(|v| v.active).and_then(|k| a.cx().real(k)) {
            let to = a.cx().planned(d, i).and_then(|p| a.cx().at(&p)).unwrap_or((d, RKey::Real(i)));
            if a.views.get(&ST_R).and_then(|v| v.active) != Some(to) && a.cx().exists(to) {
                a.open_to(ST_R, to);
                let v = a.view(ST_R);
                v.active = Some(to);
                v.sel = [to].into()
            }
        }
    }
}
