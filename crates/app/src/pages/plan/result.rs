//! Wynik wykonanego planu.
use super::*;
use crate::planning::{
    eta::{span, Before},
    problems::{stuck, Card},
};
use px_core::norm;
use px_plan::Status;

pub(crate) fn result(a: &mut App, ui: &Ui, r: Rect) {
    let r = steps(a, ui, r, 3, 0);
    let p = ui.painter().with_clip_rect(r);
    let Some((e, (rep, secs))) = a.exec.as_ref().and_then(|e| Some((e, e.report.clone()?))) else {
        let l = tr!("Plan nie był jeszcze wykonywany.", "The plan has not been run yet.");
        t(&p, r.left() + 34.0, r.top() + 40.0, l, DIM, 12.0);
        return;
    };
    let st = e.p.status.lock().unwrap().clone();
    let (all, bad) = (e.plan.ops.len(), rep.failed.len());
    let done: Vec<&Op> = e.plan.ops.iter().zip(&st).filter(|x| *x.1 == Status::Done).map(|x| x.0).collect();
    let undo = rep.id.filter(|id| a.undo.iter().any(|u| matches!(u, Und::History(i, _) if i == id)));
    let undo = undo.map(|id| (id, undo_label(&done, e.o.permanent)));
    let rows: Vec<_> = e
        .plan
        .ops
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let (t, c, ic) = exec::finished(o, st.get(i).unwrap_or(&Status::Skipped));
            (o.clone(), e.sizes.get(i).copied().unwrap_or(0), t, c, ic)
        })
        .collect();
    // dodany folder ma to samo wolne miejsce co jego dysk
    let free = a.disks.iter().zip(&e.free).filter(|(d, _)| d.d.root.len() <= 3).filter_map(|(d, f)| {
        let (old, new) = (fmt_size(f.0), fmt_size(d.d.free));
        (old != new).then(|| trf!(" Wolne na {} {old} → {new}.", " Free on {} {old} → {new}.", d.letter()))
    });
    let free: String = free.collect();
    let was = match e.before {
        Before::About(s, _) => trf!(", szacunek był {}", ", the estimate was {}", span(s)),
        _ => String::new(),
    };
    // karta znika, gdy jej zmian nie ma już w planie
    let live = |c: &&Card| c.ops.iter().all(|o| a.plan.ops.contains(o));
    let mut cards: Vec<Card> = e.cards.iter().filter(live).cloned().collect();
    cards.extend(a.cards.iter().filter(|c| c.bad).cloned());
    fill(&p, r4(r.left(), r.top(), r.width(), 58.0), PAN);
    line(&p, r.left(), r.top() + 57.0, r.width());
    let (i, c) = if bad > 0 { (Ic::Warn, HIT) } else { (Ic::Check, AD) };
    ic(&p, i, r.left() + 22.0, r.top() + 28.0, c, 1.0);
    let head = if e.undone {
        tr!("Cofnięte: przeniesienia i Kosz", "Undone: moves and Recycle Bin").into()
    } else if rep.done == all {
        trf!("Wykonane: {all} {}", "Done: {all} {}", trn!(all as u64, "zmiana", "zmiany", "zmian"; "change", "changes"))
    } else if bad == 0 {
        trf!("Zatrzymane po {} z {all} zmian", "Stopped after {} of {all} changes", rep.done)
    } else if a.plan.ops.is_empty() {
        trf!("Wykonane {} z {all}", "Done {} of {all}", rep.done)
    } else {
        trf!("Wykonane {} z {all}, reszta czeka w planie", "Done {} of {all}, the rest waits in the plan", rep.done)
    };
    // przyciski od prawej, a tekst dostaje resztę miejsca
    let mut x = r.right() - 12.0;
    let mut b = |l: &str, i, st| {
        x -= w(l, 12.0) + 40.0;
        let hit = button(ui, r4(x, r.top() + 15.0, w(l, 12.0) + 40.0, 28.0), l, Some(i), st);
        x -= 8.0;
        hit
    };
    if b(tr!("Do drzewa", "To tree"), Ic::Open, St::Primary) {
        a.cmds.push(Cmd::Page(Page::Tree))
    }
    if b(tr!("Historia", "History"), Ic::Data, St::Plain) {
        a.cmds.push(Cmd::Page(Page::History))
    }
    if let Some((id, l)) = undo {
        if b(l, Ic::Undo, St::Plain) {
            a.cmds.push(Cmd::HistUndo(id))
        }
    }
    let room = x - r.left() - 48.0;
    tb(&p, r.left() + 42.0, r.top() + 20.0, &elide(&head, 14.0, room), WH, 14.0);
    let l = trf!("Trwało {}{was}.{free}", "Took {}{was}.{free}", hour(secs));
    tm(&p, r.left() + 42.0, r.top() + 40.0, &l, DIM, 12.0, room);
    let body = cut(r, 58.0);
    if a.plan.ops.is_empty() {
        op_rows(a, ui, body, "res", &rows);
        return;
    }
    let (l, s) = side(&p, body, 400.0f32.min(r.width() * 0.42));
    op_rows(a, ui, l, "res", &rows);
    rest(a, ui, s, &cards, bad > 0)
}
/// Co zostało w planie: karty i dwa przyciski na dole.
fn rest(a: &mut App, ui: &Ui, s: Rect, cards: &[Card], failed: bool) {
    let (x, e) = (s.left() + 20.0, s.right() - 20.0);
    let go = a.plan.ops.len() - stuck(&a.issues).len().min(a.plan.ops.len());
    let foot = s.bottom() - 90.0;
    column(a, ui, Rect::from_min_max(s.min + vec2(1.0, 0.0), pos2(s.right(), foot)), ("left", "left h"), |a, ui, y| {
        if cards.is_empty() {
            let l = tr!("Reszta zmian czeka w planie.", "The rest of the changes wait in the plan.");
            t(ui.painter(), x, y + 24.0, l, DIM, 12.0);
            return y + 40.0;
        }
        heading(a, ui, x, e, y + 24.0, cards);
        cards::cards(a, ui, x, e, y + 46.0, cards) + 14.0
    });
    let l = trf!("Wykonaj resztę ({go})", "Run the rest ({go})");
    let (id, st) = (ui.scope_id().with("run"), if go > 0 { St::Primary } else { St::Off });
    if button_id(ui, id, r4(x, foot + 10.0, e - x, 32.0), &l, Some(Ic::Move), st, 12.0) {
        a.cmds.push(Cmd::Execute)
    } else if cards.is_empty() && go > 0 {
        refocus(a, ui, id)
    }
    let l = tr!("Wycofaj nieudane z planu", "Remove the failed ones from the plan");
    if failed && button(ui, r4(x, foot + 50.0, e - x, 28.0), l, Some(Ic::Undo), St::Plain) {
        a.cmds.push(Cmd::SkipFailed)
    }
}
/// Cofnięcie nie usuwa kopii ani nowych folderów i nie przywróci usuniętych na stałe, więc przycisk obiecuje tylko to, co zrobi.
/// Wyjątek: zastąpienie starego nowym zawsze da się cofnąć w całości.
fn undo_label(done: &[&Op], permanent: bool) -> &'static str {
    let to = |o: &Op| norm(if o.kind == Kind::NewDir { &o.src } else { &o.dst });
    let stays = |o: &&Op| match o.kind {
        Kind::Copy | Kind::NewDir => !done.iter().any(|d| d.kind == Kind::Delete && norm(&d.src) == to(o)),
        Kind::Delete => permanent && !done.iter().any(|n| n.kind != Kind::Delete && to(n) == norm(&o.src)),
        _ => false,
    };
    if done.iter().any(|o| stays(&o)) {
        tr!("Cofnij przeniesienia i Kosz", "Undo moves and Recycle Bin")
    } else {
        tr!("Cofnij wszystko", "Undo all")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::op;

    #[test]
    fn undo_promises_only_what_it_does() {
        let (m, d) = (op(Kind::Move, "C:\\a", "D:\\a"), op(Kind::Delete, "C:\\b", ""));
        let c = op(Kind::Copy, "C:\\c", "D:\\c");
        assert_eq!(undo_label(&[&m, &d], false), "Cofnij wszystko");
        assert_eq!(undo_label(&[&m, &d], true), "Cofnij przeniesienia i Kosz");
        assert_eq!(undo_label(&[&m, &c], false), "Cofnij przeniesienia i Kosz");
        let old = op(Kind::Delete, "D:\\c", "");
        assert_eq!(undo_label(&[&old, &c], true), "Cofnij wszystko", "zastąpione kopią");
    }
}
