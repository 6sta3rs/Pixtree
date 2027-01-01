//! Sprawdzenie planu przed wykonaniem.
use super::*;
use crate::menu;
use crate::planning::{
    eta::{span, Before},
    problems::stuck,
};
use crate::work::size_line;
use px_plan::{Level, Why};

pub(crate) fn review(a: &mut App, ui: &Ui, r: Rect) {
    let cards = std::mem::take(&mut a.cards);
    let bad = cards.iter().filter(|c| c.bad).count();
    let r = steps(a, ui, r, 1, bad);
    let (l, s) = side(&ui.painter().with_clip_rect(r), r, 400.0f32.min(r.width() * 0.42));
    list(a, ui, l, &cards);
    let foot = s.bottom() - 100.0;
    let held = stuck(&a.issues);
    let note = footer(a, ui, s, foot, held.len(), bad);
    let view = Rect::from_min_max(s.min + vec2(1.0, 0.0), pos2(s.right(), foot - note));
    column(a, ui, view, ("check", "check h"), |a, ui, y| {
        let (x, e) = (s.left() + 20.0, s.right() - 20.0);
        let mut y = y + 24.0;
        if bad > 0 {
            heading(a, ui, x, e, y, &cards[..bad]);
            y = cards::cards(a, ui, x, e, y + 22.0, &cards[..bad]) + 14.0
        }
        y = after(a, ui, x, e, y, &held);
        if cards.len() > bad {
            tb(ui.painter(), x, y, &trf!("Uwagi ({})", "Warnings ({})", cards.len() - bad), WH, 13.0);
            y = cards::cards(a, ui, x, e, y + 22.0, &cards[bad..]) + 14.0
        }
        options(a, ui, x, e, y)
    });
    a.cards = cards;
}
fn list(a: &mut App, ui: &Ui, l: Rect, cards: &[crate::planning::problems::Card]) {
    let mut order: Vec<usize> = (0..a.plan.ops.len()).collect();
    order.sort_by_key(|&i| (a.plan.ops[i].kind == Kind::Delete, std::cmp::Reverse(op_size(a, i))));
    let at = number(cards);
    let rows: Vec<_> = order
        .iter()
        .map(|&i| {
            let o = a.plan.ops[i].clone();
            let is = a.issues.iter().filter(|x| x.op == Some(i)).min_by_key(|x| x.level == Level::Warn);
            let (st, c, ic) = match (at.get(&(o.src.clone(), o.dst.clone())), is) {
                (Some(n), _) => (trf!("problem {n}", "problem {n}"), RM, Ic::Cross),
                (_, Some(x)) if x.why == Why::Held => (tr!("czeka na inną", "waits").into(), DIM, Ic::Pause),
                (_, Some(x)) => (x.title.clone(), HIT, Ic::Warn),
                _ if o.kind == Kind::Delete => (tr!("do wykonania", "ready").into(), AD, Ic::Trash),
                _ => (tr!("do wykonania", "ready").into(), AD, Ic::Check),
            };
            (o, op_size(a, i), st, c, ic)
        })
        .collect();
    if rows.is_empty() {
        let p = ui.painter();
        let hint = tr!("W drzewie kliknij folder prawym przyciskiem.", "Right-click a folder in the tree.");
        tm(
            p,
            l.left() + 34.0,
            l.top() + 36.0,
            tr!("Plan jest pusty.", "The plan is empty."),
            WH,
            12.0,
            l.width() - 46.0,
        );
        tm(p, l.left() + 34.0, l.top() + 56.0, hint, DIM, 12.0, l.width() - 46.0);
        return;
    }
    let Some((i, right)) = op_rows(a, ui, l, "rev", &rows) else { return };
    let src = a.plan.ops[order[i]].src.clone();
    if !right {
        return reveal(a, &src);
    }
    let mut v =
        vec![menu::act(Ic::Undo, tr!("Wycofaj z planu", "Remove from plan"), "", Cmd::DropOps(vec![src.clone()]))];
    if let Some(k) = a.cx().at(&src) {
        v.insert(0, menu::act(Ic::Open, tr!("Pokaż w drzewie", "Show in tree"), "", Cmd::Reveal(k)))
    }
    let at = ui.ctx().pointer_interact_pos().unwrap_or(l.center());
    a.menu = Some(menu::Menu::new(at, v))
}
/// Czas i miejsce po wykonaniu; bez danych nie ma też nagłówka.
fn after(a: &App, ui: &Ui, x: f32, e: f32, mut y: f32, held: &std::collections::HashSet<usize>) -> f32 {
    let p = ui.painter();
    let time = match a.before(held) {
        _ if a.checking || held.len() == a.plan.ops.len() => None,
        Before::AtOnce => Some((tr!("od razu", "at once").to_string(), None)),
        Before::About(s, at) => Some((span(s), Some(at))),
        Before::Unknown => None,
    };
    if let Some((v, at)) = time {
        tb(p, x, y, tr!("Czas", "Time"), WH, 13.0);
        trb(p, e, y, &v, WH, 13.0);
        y += 20.0;
        if let Some(at) = at {
            let l =
                trf!("Z poprzedniego wykonania na tych dyskach, {}", "From the last run on these drives, {}", date(at));
            t(p, x, y, &l, DIM, 11.0);
            y += 18.0
        }
        y += 10.0
    }
    let moved: Vec<usize> =
        (0..a.disks.len()).filter(|&i| a.ov.sum.get(i).is_some_and(|q| *q != Sum::default())).collect();
    if moved.is_empty() {
        return y;
    }
    tb(p, x, y, tr!("Miejsce po wykonaniu", "Space after the run"), WH, 13.0);
    y += 24.0;
    for i in moved {
        let (d, q) = (&a.disks[i], a.ov.sum[i]);
        let (now, full) = a.ov.free_after(i, d.d.free);
        let after = if a.s.permanent { full } else { now };
        t(p, x, y, &trf!("wolne na {}", "free on {}", elide(&d.letter(), 12.0, 110.0)), DIM, 12.0);
        let v = format!("{} → {}", fmt_size(d.d.free), fmt_size(after));
        trb(p, e, y, &v, if q.inn > d.d.free + q.out { RM } else { WH }, 12.0);
        y += 19.0;
        if !a.s.permanent && q.del > 0 {
            t(p, x, y, tr!("po opróżnieniu Kosza", "after emptying Recycle Bin"), DIM, 12.0);
            tr(p, e, y, &fmt_size(full), TX, 12.0);
            y += 19.0
        }
    }
    y + 14.0
}
/// Ustawienia, które dotyczą tego planu: bez kopii i usunięć nie ma o co pytać.
fn options(a: &mut App, ui: &Ui, x: f32, e: f32, mut y: f32) -> f32 {
    let p = ui.painter();
    let far = |o: &Op| !px_core::norm(&o.src).get(..2).is_some_and(|l| px_core::norm(&o.dst).starts_with(l));
    if a.plan.ops.iter().any(|o| o.kind == Kind::Copy || o.kind == Kind::Move && far(o)) {
        tb(p, x, y, tr!("Sprawdzanie kopii", "Copy check"), WH, 13.0);
        let v = [tr!("suma kontrolna", "checksum"), tr!("rozmiar", "size")];
        if let (Some(i), _) = seg(ui, x, y + 26.0, &v, !a.s.hash as usize) {
            a.s.hash = i == 0
        }
        let l =
            tr!("Oryginał znika dopiero po sprawdzeniu kopii.", "The original goes only after the copy is verified.");
        t(p, x, y + 50.0, l, DIM, 11.0);
        y += 78.0
    }
    if a.plan.ops.iter().any(|o| o.kind == Kind::Delete) {
        tb(p, x, y, tr!("Usuwane foldery", "Deleted folders"), WH, 13.0);
        let v = [tr!("do Kosza", "to Recycle Bin"), tr!("na stałe", "permanently")];
        if let (Some(i), _) = seg(ui, x, y + 26.0, &v, a.s.permanent as usize) {
            a.s.permanent = i == 1;
            a.forget_sizes()
        }
        let del = fmt_size(a.ov.sum.iter().map(|s| s.del).sum());
        let (l, c) = if a.s.permanent {
            (trf!("Najpierw zniknie {del}, nieodwracalnie.", "{del} will go first, with no way to undo."), RM)
        } else {
            let l =
                trf!("W Koszu nadal zajmują {del}, do opróżnienia.", "Still take {del} in Recycle Bin until emptied.");
            (l, DIM)
        };
        t(p, x, y + 50.0, &l, c, 11.0);
        y = gone(a, ui, x, e, y + 72.0) + 6.0
    }
    y
}
/// Wszystko, co plan skasuje na stałe: cała nazwa, folder i rozmiar na dysku w tej chwili.
fn gone(a: &mut App, ui: &Ui, x: f32, e: f32, mut y: f32) -> f32 {
    let v = a.for_good();
    a.size_now(&v); // jedno liczenie dla całej listy
    for s in &v {
        let size = size_line(a.size_now(std::slice::from_ref(s)));
        let mut rows = whole(s, ((e - x) / (11.0 * CW)) as usize);
        rows.push((size.clone(), WH));
        let r = r4(x, y, e - x, rows.len() as f32 * 15.0);
        if ui.clip_rect().intersects(r) {
            for (i, (l, c)) in rows.iter().enumerate() {
                t(ui.painter(), x, y + 7.0 + i as f32 * 15.0, l, *c, 11.0);
            }
        }
        let re = ui.interact(r, ui.scope_id().with(("gone", s)), Sense::hover());
        re.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{s}, {size}")));
        y = r.bottom() + 8.0
    }
    y
}
/// Przyciski na dole i zdanie nad nimi; zwraca jego wysokość.
fn footer(a: &mut App, ui: &Ui, s: Rect, foot: f32, held: usize, bad: usize) -> f32 {
    let (x, e) = (s.left() + 20.0, s.right() - 20.0);
    let all = a.plan.ops.len();
    let go = all.saturating_sub(held);
    let gone = a.for_good();
    let known = a.size_now(&gone).is_some();
    let run = r4(x, foot + 10.0, e - x, 34.0);
    let say = if a.waiting.is_some() {
        a.held_up().map(|t| (t.to_string(), WH))
    } else if held == 0 {
        None
    } else if go == 0 {
        let l = tr!("Żadna zmiana nie może ruszyć. Wybierz rozwiązanie.", "No change can start. Pick a solution.");
        Some((l.into(), RM))
    } else {
        let what =
            trn!(held as u64, "zmiana poczeka", "zmiany poczekają", "zmian poczeka"; "change waits", "changes wait");
        Some((
            trf!("{held} {what} w planie na rozwiązanie problemów.", "{held} {what} in the plan until you fix them."),
            HIT,
        ))
    };
    if let Some((l, c)) = &say {
        tm(ui.painter(), x, foot - 6.0, l, *c, 11.0, e - x);
    }
    if a.waiting.is_some() {
        if button(ui, run, tr!("Nie czekaj, odwołaj start", "Cancel the start"), Some(Ic::Cross), St::Plain) {
            a.cmds.push(Cmd::NoWait)
        }
    } else {
        let l = if !known {
            tr!("Liczę rozmiar…", "Measuring…").to_string()
        } else if held == 0 || go == 0 {
            tr!("Wykonaj plan", "Run plan").to_string()
        } else {
            trf!("Wykonaj {go} z {all}", "Run {go} of {all}")
        };
        let id = ui.scope_id().with("run");
        if button_id(ui, id, run, &l, Some(Ic::Move), if go > 0 && known { St::Primary } else { St::Off }, 12.0) {
            a.cmds.push(Cmd::Execute)
        } else if bad == 0 && go > 0 && known {
            refocus(a, ui, id)
        }
    }
    let back = r4(x, foot + 54.0, e - x, 28.0);
    if button(ui, back, tr!("Wróć do edycji", "Back to editing"), Some(Ic::Undo), St::Plain) {
        a.show_plan();
        a.cmds.push(Cmd::Page(Page::Tree))
    }
    if say.is_some() {
        22.0
    } else {
        0.0
    }
}
