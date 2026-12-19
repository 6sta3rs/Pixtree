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
