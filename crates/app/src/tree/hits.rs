//! Zwijanie, trafienia szukania i skrót planu w wierszu.
use super::*;
use eframe::egui::Painter;
use px_core::fmt_size;

/// Zwinięcie odznacza to, co przestaje być widoczne.
pub(crate) fn toggle(a: &App, v: &mut View, k: Key) {
    if !v.open.remove(&k) {
        v.open.insert(k);
        return;
    }
    let cx = a.cx();
    v.sel.retain(|&s| {
        let mut p = cx.parent(s);
        while let Some(x) = p {
            if x == k {
                return false;
            }
            p = cx.parent(x)
        }
        true
    });
}
pub(crate) fn is_hit(a: &App, k: Key) -> bool {
    if let (Some(h), RKey::Real(i)) = (&a.hits, k.1) {
        h.ids.contains(&(k.0, i))
    } else {
        false
    }
}
pub(crate) fn under_hit(a: &App, k: Key) -> bool {
    let cx = a.cx();
    let mut p = cx.parent(k);
    while let Some(x) = p {
        if is_hit(a, x) {
            return true;
        }
        p = cx.parent(x)
    }
    false
}
pub fn plan_sum(p: &Painter, x: f32, cy: f32, s: Part, size: f32, room: f32) {
    let mut v = vec![];
    if s.mv > 0 {
        v.push(trf!("przenieś {}", "move {}", fmt_size(s.mv)))
    }
    if s.rm > 0 {
        v.push(trf!("usuń {}", "delete {}", fmt_size(s.rm)))
    }
    if !v.is_empty() {
        tm(p, x, cy, &v.join("  "), DIM, size, room);
    }
}
/// Najwięcej folderów rozwijanych naraz: cały dysk C: to setki tysięcy folderów.
pub(crate) const OPEN_MAX: usize = 20_000;
/// Rozwija folder ze wszystkim w środku, poziom po poziomie, więc limit ucina najgłębsze.
/// Zwraca false, gdy limit nie pozwolił rozwinąć wszystkiego.
pub(crate) fn expand_all(a: &App, v: &mut View, k: Key, after: bool) -> bool {
    let cx = a.cx();
    let mut q = std::collections::VecDeque::from([k]);
    let mut n = 0;
    while let Some(x) = q.pop_front() {
        if !cx.has_kids(x) {
            continue;
        }
        if n == OPEN_MAX {
            return false;
        }
        v.open.insert(x);
        n += 1;
        q.extend(cx.kids(x, after).into_iter().map(|c| (x.0, c)));
    }
    true
}
/// Zwija folder i wszystko w środku, żeby po ponownym otwarciu nie wróciło rozwinięte.
pub(crate) fn collapse_all(a: &App, v: &mut View, k: Key) {
    let cx = a.cx();
    v.open.retain(|&o| {
        let mut p = cx.parent(o);
        while let Some(x) = p {
            if x == k {
                return false;
            }
            p = cx.parent(x)
        }
        true
    });
    v.open.insert(k);
    toggle(a, v, k)
}
