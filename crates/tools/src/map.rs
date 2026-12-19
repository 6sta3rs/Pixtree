use crate::{Rect, Tile, HEAD};
use px_core::{Id, Tree, LINK};

#[derive(Clone, Copy)]
struct Area {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}
impl Area {
    fn w(&self) -> f64 {
        self.x1 - self.x0
    }
    fn h(&self) -> f64 {
        self.y1 - self.y0
    }
    /// Wspólne krawędzie zaokrąglają się tak samo, więc sąsiedzi nie zachodzą na siebie.
    fn rect(&self) -> Rect {
        let (x, y) = (self.x0 as f32, self.y0 as f32);
        Rect { x, y, w: self.x1 as f32 - x, h: self.y1 as f32 - y }
    }
    fn fits(&self, min: f64) -> bool {
        self.w() >= min && self.h() >= min
    }
}

/// Dzieci `id` w prostokącie `b` (Bruls i in.), od największego. Zwraca miejsce na drobnicę, jeśli da się je pokazać.
fn squarify(t: &Tree, id: Id, mut b: Area, min: f64, out: &mut Vec<(Id, Area)>) -> Option<Area> {
    let mut left = t.get(id).size;
    let scale = b.w() * b.h() / left as f64; // px² na bajt
    let mut kids = t.kids(id).iter().copied().filter(|&k| !t.get(k).is_gone());
    let mut next = kids.next();
    let mut row: Vec<(Id, u64)> = vec![];
    while left > 0 && b.fits(min) {
        let side = b.w().min(b.h());
        let (mut sum, mut worst) = (0, f64::MAX);
        row.clear();
        while let Some(k) = next {
            let s = t.get(k).size;
            if s as f64 * scale < min * min {
                break;
            } // dalej są tylko mniejsze
            let th = (sum + s) as f64 * scale / side; // grubość rzędu z tym dzieckiem
            let first = row.first().map_or(s, |r| r.1);
            let w = (first as f64 * scale / (th * th)).max(th * th / (s as f64 * scale));
            if w > worst {
                break;
            }
            row.push((k, s));
            (sum, worst) = (sum + s, w);
            next = kids.next();
        }
        let full = row.len();
        // ostatni w rzędzie jest najwęższy; za wąskie idą do drobnicy
        let th = loop {
            let Some(&(_, s)) = row.last() else { return Some(b) };
            let th = if sum >= left { b.w().max(b.h()) } else { sum as f64 * scale / side };
            if th >= min && s as f64 * scale / th >= min {
                break th;
            }
            row.pop();
            sum -= s;
        };
        let wide = b.w() >= b.h(); // rząd = kolumna przy lewej krawędzi
        let (mut at, end) = if wide { (b.y0, b.y1) } else { (b.x0, b.x1) };
        for (i, &(k, s)) in row.iter().enumerate() {
            let to = if i + 1 == row.len() { end } else { (at + s as f64 * scale / th).min(end) };
            out.push((
                k,
                if wide {
                    Area { y0: at, y1: to, x1: b.x0 + th, ..b }
                } else {
                    Area { x0: at, x1: to, y1: b.y0 + th, ..b }
                },
            ));
            at = to;
        }
        if wide {
            b.x0 += th
        } else {
            b.y0 += th
        }
        left = left.saturating_sub(sum);
        if row.len() < full {
            break;
        }
    }
    (left > 0 && b.fits(min)).then_some(b)
}

/// Folder o boku poniżej `STOP * min` jest jednym kafelkiem.
const STOP: f64 = 2.0;
/// Squarified treemap. `min`: kafelki o boku mniejszym są łączone w jeden `rest`.
/// Każdy folder ma własny kafelek pod zawartością, więc w wąskich szczelinach widać folder, a pod myszą leży ostatni pasujący kafelek.
pub fn treemap(t: &Tree, root: Id, area: Rect, min: f32) -> Vec<Tile> {
    let min = if min >= 1.0 { min as f64 } else { 1.0 };
    let b = Area {
        x0: area.x as f64,
        y0: area.y as f64,
        x1: area.x as f64 + area.w as f64,
        y1: area.y as f64 + area.h as f64,
    };
    let (mut out, mut kids) = (vec![], vec![]);
    if ![b.x0, b.y0, b.x1, b.y1].iter().all(|v| v.is_finite()) || !b.fits(min) || t.get(root).is_gone() {
        return out;
    }
    let mut st = vec![(root, b, 0u16)];
    while let Some((id, mut b, depth)) = st.pop() {
        let n = t.get(id);
        let header = n.is_dir() && b.w() > 54.0 && b.h() > 34.0;
        out.push(Tile { id, r: b.rect(), depth, header, rest: false });
        if !n.is_dir() || n.flags & LINK != 0 || n.size == 0 {
            continue;
        }
        if header {
            b = Area { x0: b.x0 + 2.0, y0: b.y0 + HEAD as f64, x1: b.x1 - 2.0, y1: b.y1 - 2.0 }
        }
        if !b.fits(STOP * min) {
            continue;
        }
        let rest = squarify(t, id, b, min, &mut kids);
        // folder bez paska, w którym nic się nie zmieściło, sam jest takim kafelkiem
        if let Some(r) = rest.filter(|_| header || !kids.is_empty()) {
            out.push(Tile { id, r: r.rect(), depth: depth.saturating_add(1), header: false, rest: true })
        }
        st.extend(kids.drain(..).rev().map(|(k, b)| (k, b, depth.saturating_add(1))));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use px_core::{Builder, DIR, ROOT};
    fn flat(sizes: impl IntoIterator<Item = u64>) -> Tree {
        let mut b = Builder::new(8);
        for s in sizes {
            b.push(ROOT, "f", s, s, 0, 0);
        }
        b.finish("C:\\")
    }
    fn rnd(s: &mut u64) -> u64 {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *s
    }
    fn check(t: &Tree, r: Rect, min: f32) -> Vec<Tile> {
        let v = treemap(t, ROOT, r, min);
        let e = 1e-3 * (1.0 + (r.w + r.h) / 100.0);
        // najbliższy płytszy kafelek na stosie = rodzic
        let mut st: Vec<(Tile, Vec<Rect>)> = vec![];
        for x in &v {
            let q = x.r;
            assert!([q.x, q.y, q.w, q.h].iter().all(|v| v.is_finite()) && q.w >= min - e && q.h >= min - e, "{x:?}");
            while st.last().is_some_and(|s| s.0.depth >= x.depth) {
                st.pop();
            }
            if let Some((p, sib)) = st.last_mut() {
                assert_eq!(p.id, if x.rest { x.id } else { t.get(x.id).parent });
                let (i, top) = if p.header { (2.0, HEAD) } else { (0.0, 0.0) };
                assert!(
                    q.x >= p.r.x + i - e
                        && q.y >= p.r.y + top - e
                        && q.x + q.w <= p.r.x + p.r.w - i + e
                        && q.y + q.h <= p.r.y + p.r.h - i + e,
                    "{p:?} {x:?}"
                );
                if sib.len() < 400 {
                    for s in sib.iter() {
                        assert!(
                            q.x + q.w <= s.x + e
                                || s.x + s.w <= q.x + e
                                || q.y + q.h <= s.y + e
                                || s.y + s.h <= q.y + e,
                            "{s:?} {q:?}"
                        )
                    }
                }
                sib.push(q);
                if !x.rest {
                    let (pw, ph) = ((p.r.w - 2.0 * i) as f64, (p.r.h - top - i) as f64);
                    let want = pw * ph * t.get(x.id).size as f64 / t.get(p.id).size as f64;
                    let got = q.w as f64 * q.h as f64;
                    assert!((want - got).abs() <= want * 0.01 + (q.w + q.h) as f64 * e as f64, "{want} {got}");
                }
            } else {
                assert_eq!((x.id, x.depth), (ROOT, 0))
            }
            st.push((*x, vec![]));
        }
        assert_eq!(format!("{v:?}"), format!("{:?}", treemap(t, ROOT, r, min)));
        v
    }
    #[test]
    fn invariants() {
        let mut s = 7;
        let mut b = Builder::new(5000);
        let mut dirs = vec![ROOT];
        for _ in 0..5000 {
            let p = dirs[rnd(&mut s) as usize % dirs.len()];
            if rnd(&mut s) % 8 == 0 {
                dirs.push(b.push(p, "d", 0, 0, 0, DIR))
            } else {
                let z = 1 << (rnd(&mut s) % 34);
                b.push(p, "f", rnd(&mut s) % z, 0, 0, 0);
            }
        }
        let mut t = b.finish("C:\\");
        let gone = t.kids(ROOT)[0];
        t.remove(gone);
        for (w, h) in [(1430., 750.), (60., 40.), (5000., 8.), (8., 5000.), (100_000., 60.), (40., 30.), (3., 3.)] {
            for min in [1., 3., 6.] {
                if w >= min && h >= min {
                    assert!(check(&t, Rect { x: 10.5, y: 20.25, w, h }, min).iter().all(|x| x.id != gone))
                }
            }
        }
        assert!(check(&t, Rect { x: 0., y: 0., w: 1430., h: 750. }, 3.).len() > 300);
    }
    #[test]
    fn edges() {
        let r = Rect { x: 0., y: 0., w: 1000., h: 600. };
        assert_eq!(check(&flat([5]), r, 3.).len(), 2);
        assert_eq!(check(&flat([0, 0]), r, 3.).len(), 1);
        assert_eq!(check(&flat([]), r, 3.).len(), 1);
        assert_eq!(check(&flat([5, 0, 5]), r, 3.).len(), 3);
        assert_eq!(check(&flat([u64::MAX / 2, 1]), r, 3.).len(), 2);
        // 200 tys. jednakowych: jeden zbiorczy; z jednym dużym: duży + zbiorczy
        let v = check(&flat(std::iter::repeat_n(10, 200_000)), r, 3.);
        assert!(v.len() == 2 && v[1].rest);
        let v = check(&flat(std::iter::once(1_000_000).chain(std::iter::repeat_n(10, 200_000))), r, 3.);
        assert!(v.len() == 3 && v.iter().filter(|x| x.rest).count() == 1);
        assert!(check(&flat(1..200_000), Rect { w: 8000., h: 8000., ..r }, 1.).len() > 100_000);
        for (w, h) in [(0., 5.), (-5., 5.), (f32::NAN, 5.), (f32::INFINITY, 5.)] {
            assert!(treemap(&flat([5]), ROOT, Rect { w, h, ..r }, 3.).is_empty())
        }
    }
}
