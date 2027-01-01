//! Karty problemów: co się stało i przyciski, z których pierwszy jest zalecany.
use super::*;
use crate::menu;
use crate::planning::problems::{Btn, Card, Does};
use crate::work::size_line;
use eframe::egui::{pos2, Color32, Id, Key, Role, UiBuilder, WidgetInfo};
use std::time::Instant;

/// Przewijana kolumna z przyciskami: `f` rysuje od podanego y i zwraca, gdzie skończyło.
pub(super) fn column(
    a: &mut App,
    ui: &Ui,
    r: Rect,
    (name, high): (&'static str, &'static str),
    f: impl FnOnce(&mut App, &Ui, f32) -> f32,
) {
    // wysokość treści znana jest z poprzedniej klatki
    let all = a.scroll.get(high).copied().unwrap_or(0.0);
    let s = scroll(a, ui, r, name, all);
    let ctx = ui.ctx();
    let mut q = Ui::new(ctx.clone(), ui.scope_id().with(name), UiBuilder::new().layer_id(ui.layer_id()).max_rect(r));
    q.set_clip_rect(r);
    let y = r.top() - s;
    let end = f(a, &q, y);
    a.scroll.insert(high, end - y);
    // przycisk wybrany Tabem ma być widać
    let at = ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id)).map(|x| x.rect);
    if let Some(b) = at.filter(|b| ctx.input(|i| i.key_pressed(Key::Tab)) && b.left() >= r.left() && b.bottom() <= end)
    {
        let off = (b.bottom() + 8.0 - r.bottom()).max(0.0) - (r.top() + 30.0 - b.top()).max(0.0);
        *a.scroll.entry(name).or_default() += off
    }
}
/// Dzieli tekst na najwyżej `rows` wierszy po `n` znaków; długie ścieżki łamie w dowolnym miejscu.
pub(crate) fn wrap(s: &str, n: usize, rows: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for w in s.split_inclusive([' ', '\\']) {
        for c in w.chars().collect::<Vec<_>>().chunks(n.max(1)) {
            if out.last().map_or(0, |l| l.chars().count()) + c.len() > n {
                out.push(String::new())
            }
            out.last_mut().unwrap().extend(c)
        }
    }
    if out.len() > rows {
        out.truncate(rows);
        let l = out.last_mut().unwrap();
        *l = l.trim_end().chars().take(n.saturating_sub(1)).chain(['…']).collect()
    }
    out
}
/// Cała nazwa, a pod nią cały folder: łamane, nigdy skracane. Tak wygląda wszystko, co ma zniknąć na stałe.
pub(crate) fn whole(path: &str, n: usize) -> Vec<(String, Color32)> {
    let (dir, name) = path.trim_end_matches('\\').rsplit_once('\\').unwrap_or(("", path));
    let rows = |s: &str, c| wrap(s, n, usize::MAX).into_iter().map(move |l| (l, c));
    rows(name, WH).chain(rows(&format!("{dir}\\"), TX)).collect()
}
/// Co skasuje na stałe przycisk tej karty.
fn doomed(b: &Btn) -> Option<Vec<String>> {
    match &b.does {
        Does::Run(Cmd::Fix(f)) => match &f[..] {
            [Fix::Forever(v)] => Some(v.iter().map(|o| o.src.clone()).collect()),
            _ => None,
        },
        _ => None,
    }
}
/// Naprawa z klawiatury zabiera przycisk razem z fokusem. Gdy jest już nowy wynik, fokus dostaje `id`.
pub(super) fn refocus(a: &mut App, ui: &Ui, id: Id) {
    if !a.refocus || a.dirty || a.checking || a.menu.is_some() || a.fixing.is_some() {
        return;
    }
    // myszą albo Tabem użytkownik sam poszedł gdzie indziej
    a.refocus = !ui.input(|i| i.pointer.any_pressed() || i.key_pressed(Key::Tab));
    if a.refocus && ui.memory(|m| m.focused().is_none()) {
        a.refocus = false;
        ui.memory_mut(|m| m.request_focus(id));
        a.scroll.remove("check");
        a.scroll.remove("left");
    }
}
fn names(c: &Card) -> Option<String> {
    // z folderem, bo „backup” z dwóch serwerów nazywa się tak samo
    let leaf = |o: &Op| {
        let at = o.src.rmatch_indices('\\').nth(1).map_or(0, |x| x.0 + 1);
        o.src[at..].to_string()
    };
    let v: Vec<String> = c.ops.iter().take(3).map(leaf).collect();
    let more = c.ops.len().saturating_sub(v.len());
    (c.ops.len() > 1)
        .then(|| v.join(", ") + &if more > 0 { trf!(" i {more} więcej", " and {more} more") } else { String::new() })
}
/// Rysuje karty od `y`; numer karty stoi też przy wierszu listy. Zwraca y pod ostatnią.
pub(super) fn cards(a: &mut App, ui: &Ui, x: f32, e: f32, mut y: f32, list: &[Card]) -> f32 {
    let p = ui.painter();
    let gone: Vec<String> = list.iter().flat_map(|c| &c.btn).filter_map(doomed).flatten().collect();
    if !gone.is_empty() {
        a.size_now(&gone); // jedno liczenie dla wszystkich kart
    }
    for (n, c) in list.iter().enumerate() {
        let (ix, w0) = (x + 30.0, e - x - 42.0);
        let room = (w0 / (11.0 * CW)) as usize;
        let (mut text, mut said) = (vec![], String::new());
        let gone = c.btn.iter().find_map(doomed);
        for s in gone.iter().flatten() {
            let size = size_line(a.size_now(std::slice::from_ref(s)));
            said += &format!("{s}, {size}. ");
            text.extend(whole(s, room));
            text.push((size, WH))
        }
        // ścieżka stoi już wyżej w całości
        let why = gone.iter().flatten().fold(c.text.clone(), |t, s| t.replace(&format!(": {s}"), ""));
        let why = wrap(&why, room, 3);
        let cut = why.last().is_some_and(|l| l.ends_with('…'));
        text.extend(why.into_iter().map(|l| (l, DIM)));
        text.extend(names(c).filter(|_| gone.is_none()).map(|s| (elide(&s, 11.0, w0).into_owned(), DIM)));
        // przyciski w wierszach, każdy tak szeroki jak jego napis
        let mut at = vec![];
        let (mut bx, mut by) = (ix, 36.0 + text.len() as f32 * 15.0);
        for (i, b) in c.btn.iter().enumerate() {
            let l = label(a, b);
            let bw = (w(&l, 12.0) + if i == 0 && c.bad { 38.0 } else { 20.0 }).min(w0);
            if bx + bw > e - 12.0 && bx > ix {
                (bx, by) = (ix, by + 30.0)
            }
            at.push((r4(bx, y + by, bw, 24.0), l));
            bx += bw + 8.0
        }
        let h = by + if at.is_empty() { 0.0 } else { 34.0 };
        let r = r4(x, y, e - x, h);
        y += h + 8.0;
        if !r.intersects(ui.clip_rect()) && at.is_empty() {
            continue;
        }
        let col = if c.bad { RM } else { HIT };
        boxed(p, r, CARD, if c.bad { Color32::from_rgb(0x7A, 0x35, 0x35) } else { EDGE });
        ic(p, if c.bad { Ic::Cross } else { Ic::Warn }, x + 16.0, r.top() + 17.0, col, 1.0);
        let title = if c.bad { format!("{}. {}", n + 1, c.title) } else { c.title.clone() };
        tb(p, ix, r.top() + 17.0, &elide(&title, 12.0, w0), WH, 12.0);
        for (i, (l, c)) in text.iter().enumerate() {
            t(p, ix, r.top() + 35.0 + i as f32 * 15.0, l, *c, 11.0);
        }
        let re = ui.interact(
            Rect::from_min_max(r.min, pos2(e, r.top() + 34.0 + text.len() as f32 * 15.0)),
            ui.scope_id().with(("card", n, c.bad)),
            Sense::hover(),
        );
        re.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{title}. {said}{}", c.text)));
        if cut {
            re.on_hover_text(&c.text);
        }
        for (i, (b, (r, l))) in c.btn.iter().zip(at).enumerate() {
            let id = ui.scope_id().with(("fix", n, c.bad, i));
            let st = if sure(a, b) { St::Danger } else { St::Plain };
            if button_id(ui, id, r, &l, (i == 0 && c.bad).then_some(Ic::Check), st, 12.0) {
                a.refocus = ui.memory(|m| m.has_focus(id));
                press(a, r, b)
            } else if (n, i) == (0, 0) {
                refocus(a, ui, id)
            }
        }
    }
    y
}
fn sure(a: &App, b: &Btn) -> bool {
    matches!((&a.sure, &b.does), (Some((c, _)), Does::Run(d)) if c == d)
}
fn label(a: &mut App, b: &Btn) -> String {
    if sure(a, b) && !measured(a, b) {
        tr!("Liczę rozmiar…", "Measuring…").into()
    } else if sure(a, b) {
        tr!("Na pewno? Kliknij jeszcze raz", "Sure? Click again").into()
    } else {
        b.label.clone()
    }
}
fn measured(a: &mut App, b: &Btn) -> bool {
    doomed(b).is_none_or(|v| a.size_now(&v).is_some())
}
fn press(a: &mut App, r: Rect, b: &Btn) {
    match &b.does {
        // podwójne kliknięcie to jeszcze nie potwierdzenie
        Does::Run(c) if b.ask && !sure(a, b) => {
            a.forget_sizes();
            a.sure = Some((c.clone(), Instant::now()))
        }
        Does::Run(_) if b.ask && !measured(a, b) => {}
        Does::Run(_) if b.ask && a.sure.as_ref().is_some_and(|s| s.1.elapsed().as_millis() < 500) => {}
        Does::Run(c) => a.cmds.push(c.clone()),
        Does::Disks(ops) => {
            let to = |d: &Disk| d.d.root.len() <= 3 && !d.gone;
            let here = |d: &Disk| ops.iter().all(|o| px_core::inside(&o.dst, &d.d.root));
            let item = |d: &Disk| {
                let i = menu::act(Ic::Drive, &d.title(), "", Cmd::Fix(vec![Fix::Disk(ops.clone(), d.d.root.clone())]));
                menu::note(i, &trf!("wolne {}", "{} free", fmt_size(d.d.free)))
            };
            let v: Vec<_> = a.disks.iter().filter(|d| to(d) && !here(d)).map(item).collect();
            if v.is_empty() {
                let t = tr!("Nie ma innego dysku", "There is no other drive");
                return a.note(
                    t,
                    tr!("Podłącz dysk albo wycofaj zmianę.", "Connect a drive or remove the change."),
                    true,
                );
            }
            a.menu = Some(menu::Menu::new(r.left_bottom(), v))
        }
    }
}
/// Nagłówek z liczbą problemów i przyciskiem, który stosuje zalecenia niczego nieusuwające.
pub(super) fn heading(a: &mut App, ui: &Ui, x: f32, e: f32, y: f32, list: &[Card]) {
    let n = list.len();
    let l = trf!(
        "Do poprawy: {n} {}",
        "To fix: {n} {}",
        trn!(n as u64, "problem", "problemy", "problemów"; "problem", "problems")
    );
    tb(ui.painter(), x, y, &l, WH, 13.0);
    let v: Vec<Fix> = list
        .iter()
        .filter(|c| c.auto)
        .filter_map(|c| match &c.btn.first()?.does {
            Does::Run(Cmd::Fix(f)) => Some(f.clone()),
            _ => None,
        })
        .flatten()
        .collect();
    let k = list.iter().filter(|c| c.auto).count();
    if n < 2 || k == 0 {
        return;
    }
    let l = if k == n { tr!("Napraw wszystkie", "Fix all").into() } else { trf!("Napraw {k} z {n}", "Fix {k} of {n}") };
    let bw = w(&l, 12.0) + 38.0;
    let id = ui.scope_id().with("fix all");
    if button_id(ui, id, r4(e - bw, y - 12.0, bw, 24.0), &l, Some(Ic::Check), St::Plain, 12.0) {
        a.refocus = ui.memory(|m| m.has_focus(id));
        a.cmds.push(Cmd::Fix(v))
    }
}
/// Do której karty należy operacja.
pub(super) fn number(list: &[Card]) -> std::collections::HashMap<(String, String), usize> {
    let mut m = std::collections::HashMap::new();
    for (n, c) in list.iter().enumerate().rev().filter(|x| x.1.bad) {
        m.extend(c.ops.iter().map(|o| ((o.src.clone(), o.dst.clone()), n + 1)))
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_wraps_at_folders() {
        assert_eq!(wrap("ala ma kota", 7, 3), ["ala ma ", "kota"]);
        assert_eq!(wrap("D:\\cold-storage\\vm", 8, 9), ["D:\\", "cold-sto", "rage\\vm"]);
        let v = wrap("D:\\cold-storage\\vm-images", 9, 2);
        assert!(v.len() == 2 && v[1].ends_with('…') && v.iter().all(|l| l.chars().count() <= 9), "{v:?}");
    }
}
