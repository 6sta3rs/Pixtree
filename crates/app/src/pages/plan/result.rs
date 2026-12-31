//! Wynik wykonanego planu.
use super::*;
use crate::icons::Ic;
use eframe::egui::{pos2, Color32, Rect, Ui};
use px_core::fmt_size;
use px_plan::{Kind, Status};

pub(crate) fn result(a: &mut App, ui: &Ui, r: Rect) {
    let p = ui.painter().with_clip_rect(r);
    let Some((rep, secs)) = a.exec.as_ref().and_then(|e| e.report.clone()) else {
        t(
            &p,
            r.left() + 34.0,
            r.top() + 40.0,
            tr!("Plan nie był jeszcze wykonywany.", "The plan has not been run yet."),
            DIM,
            12.0,
        );
        return;
    };
    let e = a.exec.as_ref().unwrap();
    let st = e.p.status.lock().unwrap().clone();
    let all = e.plan.ops.len();
    let ops = e.plan.ops.clone();
    let free: Vec<String> = a
        .disks
        .iter()
        .enumerate()
        .filter_map(|(i, d)| {
            let f = e.free.get(i)?;
            (f.0 != f.1).then(|| {
                trf!("wolne na {} {} → {}", "free on {} {} → {}", d.letter(), fmt_size(f.0), fmt_size(d.d.free))
            })
        })
        .collect();
    fill(&p, r4(r.left(), r.top(), r.width(), 58.0), PAN);
    line(&p, r.left(), r.top() + 57.0, r.width());
    let bad = rep.failed.len();
    ic(
        &p,
        if bad > 0 { Ic::Warn } else { Ic::Check },
        r.left() + 22.0,
        r.top() + 28.0,
        if bad > 0 { HIT } else { AD },
        1.0,
    );
    tb(
        &p,
        r.left() + 42.0,
        r.top() + 20.0,
        &if bad == 0 {
            if rep.done == all {
                trf!(
                    "Wykonane: {all} {}",
                    "Done: {all} {}",
                    trn!(all as u64, "zmiana", "zmiany", "zmian"; "change", "changes")
                )
            } else {
                trf!("Zatrzymane po {} z {all} zmian", "Stopped after {} of {all} changes", rep.done)
            }
        } else {
            trf!(
                "Wykonane {} z {all}, {bad} {} decyzji",
                "Done {} of {all}, {bad} {} your decision",
                rep.done,
                trn!(bad as u64, "wymaga", "wymagają", "wymaga"; "needs", "need")
            )
        },
        WH,
        14.0,
    );
    tm(
        &p,
        r.left() + 42.0,
        r.top() + 40.0,
        &trf!("Trwało {}. {}", "Took {}. {}", hour(secs), free.join(", ")),
        DIM,
        12.0,
        r.width() - 400.0,
    );
    if button(
        ui,
        r4(r.right() - 250.0, r.top() + 15.0, 112.0, 28.0),
        tr!("Historia", "History"),
        Some(Ic::Undo),
        St::Plain,
    ) {
        a.cmds.push(Cmd::Page(Page::History))
    }
    if button(
        ui,
        r4(r.right() - 130.0, r.top() + 15.0, 118.0, 28.0),
        tr!("Do drzewa", "To tree"),
        Some(Ic::Open),
        St::Primary,
    ) {
        a.cmds.push(Cmd::Page(Page::Tree))
    }
    let mut y = r.top() + 70.0;
    for (src, why) in rep.failed.iter().take(4) {
        let c = r4(r.left() + 12.0, y, r.width() - 24.0, 62.0);
        boxed(&p, c, Color32::from_rgb(0x17, 0x16, 0x10), Color32::from_rgb(0x6A, 0x5C, 0x1C));
        ic(&p, Ic::Cross, c.left() + 18.0, y + 20.0, RM, 1.0);
        tb(&p, c.left() + 36.0, y + 20.0, &short(src), WH, 12.0);
        tm(&p, c.left() + 36.0, y + 41.0, why, TX, 12.0, c.width() - 230.0);
        if button(
            ui,
            r4(c.right() - 180.0, y + 18.0, 166.0, 26.0),
            tr!("Pokaż w Eksploratorze", "Show in Explorer"),
            None,
            St::Plain,
        ) {
            a.cmds.push(Cmd::ExplorerPath(src.clone()))
        }
        y += 70.0;
    }
    if bad > 4 {
        t(
            &p,
            r.left() + 48.0,
            y + 6.0,
            &trf!("i {} więcej, czerwone na liście", "and {} more, red in the list", bad - 4),
            DIM,
            12.0,
        );
        y += 22.0
    }
    if bad > 0 {
        if button(
            ui,
            r4(r.left() + 12.0, y, 160.0, 28.0),
            tr!("Spróbuj ponownie", "Try again"),
            Some(Ic::Refresh),
            St::Primary,
        ) {
            a.cmds.push(Cmd::Retry)
        }
        if button(
            ui,
            r4(r.left() + 180.0, y, 190.0, 28.0),
            tr!("Pomiń i usuń z planu", "Skip and remove from plan"),
            None,
            St::Plain,
        ) {
            a.cmds.push(Cmd::SkipFailed)
        }
        y += 42.0;
    }
    let rows: Vec<_> = ops
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let (t, c, ic) = match st.get(i) {
                Some(Status::Done) => (
                    if matches!(o.kind, Kind::Move | Kind::Copy) {
                        tr!("sprawdzony", "verified")
                    } else {
                        tr!("gotowe", "done")
                    }
                    .to_string(),
                    AD,
                    Ic::Check,
                ),
                Some(Status::Failed(_, e)) => (e.clone(), RM, Ic::Cross),
                _ => (tr!("pominięty", "skipped").into(), DIM, Ic::Cross),
            };
            (o.clone(), 0, t, c, ic)
        })
        .collect();
    op_rows(a, ui, Rect::from_min_max(pos2(r.left(), y), r.max), "res", &rows);
}
