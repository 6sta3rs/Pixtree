//! Układ paneli dysków: dzielony na pół dowolnie głęboko, jak okna w edytorze.
use crate::widgets::*;
use eframe::egui::{pos2, vec2, CursorIcon, Rect, Sense, Ui};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Lay {
    Leaf(u8),
    Split { row: bool, f: f32, a: Box<Lay>, b: Box<Lay> },
}
pub const GAP: f32 = 2.0;
impl Lay {
    pub fn leaves(&self) -> Vec<u8> {
        match self {
            Lay::Leaf(d) => vec![*d],
            Lay::Split { a, b, .. } => {
                let mut v = a.leaves();
                v.extend(b.leaves());
                v
            }
        }
    }
    fn split(row: bool, a: Lay, b: Lay) -> Lay {
        Lay::Split { row, f: 0.5, a: Box::new(a), b: Box::new(b) }
    }
    /// Nowy dysk: drugi obok, trzeci pod drugim, czwarty pod pierwszym. `side`: zawsze kolejna kolumna po prawej.
    pub fn add(self, d: u8, side: bool) -> Lay {
        let n = self.leaves().len();
        if side {
            return Lay::Split {
                row: true,
                f: n as f32 / (n + 1) as f32,
                a: Box::new(self),
                b: Box::new(Lay::Leaf(d)),
            };
        }
        match (n, self) {
            (2, Lay::Split { row: true, f, a, b }) => {
                Lay::Split { row: true, f, a, b: Box::new(Lay::split(false, *b, Lay::Leaf(d))) }
            }
            (3, Lay::Split { row: true, f, a, b }) if matches!(*a, Lay::Leaf(_)) => {
                Lay::Split { row: true, f, a: Box::new(Lay::split(false, *a, Lay::Leaf(d))), b }
            }
            (_, s) => Lay::split(true, s, Lay::Leaf(d)),
        }
    }
    pub fn remove(self, d: u8) -> Option<Lay> {
        match self {
            Lay::Leaf(x) => (x != d).then_some(self),
            Lay::Split { row, f, a, b } => match (a.remove(d), b.remove(d)) {
                (Some(a), Some(b)) => Some(Lay::Split { row, f, a: Box::new(a), b: Box::new(b) }),
                (a, b) => a.or(b),
            },
        }
    }
    fn map(self, g: &mut impl FnMut(u8) -> Lay) -> Lay {
        match self {
            Lay::Leaf(x) => g(x),
            Lay::Split { row, f, a, b } => Lay::Split { row, f, a: Box::new(a.map(g)), b: Box::new(b.map(g)) },
        }
    }
    /// Panel `d` upuszczony na `on`: 0 lewo, 1 prawo, 2 góra, 3 dół, 4 środek (zamiana miejsc).
    pub fn drop_on(self, d: u8, on: u8, side: u8) -> Lay {
        if d == on {
            return self;
        }
        if side == 4 {
            return self.map(&mut |x| {
                Lay::Leaf(if x == d {
                    on
                } else if x == on {
                    d
                } else {
                    x
                })
            });
        }
        let Some(rest) = self.clone().remove(d) else { return self };
        rest.map(&mut |x| {
            if x != on {
                Lay::Leaf(x)
            } else if side % 2 == 0 {
                Lay::split(side < 2, Lay::Leaf(d), Lay::Leaf(x))
            } else {
                Lay::split(side < 2, Lay::Leaf(x), Lay::Leaf(d))
            }
        })
    }
    pub fn rects(&self, r: Rect, out: &mut Vec<(u8, Rect)>) {
        match self {
            Lay::Leaf(d) => out.push((*d, r)),
            Lay::Split { row, f, a, b } => {
                let (x, y) = cut(r, *row, *f);
                a.rects(x, out);
                b.rects(y, out)
            }
        }
    }
    /// Przeciąganie granic między panelami.
    pub fn handles(&mut self, ui: &Ui, r: Rect, path: u32) {
        let Lay::Split { row, f, a, b } = self else { return };
        let (x, y) = cut(r, *row, *f);
        let line = if *row {
            Rect::from_min_max(pos2(x.right(), r.top()), pos2(y.left(), r.bottom()))
        } else {
            Rect::from_min_max(pos2(r.left(), x.bottom()), pos2(r.right(), y.top()))
        };
        let grab = line.expand2(if *row { vec2(3.0, 0.0) } else { vec2(0.0, 3.0) });
        let re = ui.interact(grab, ui.scope_id().with(("lay", path)), Sense::DRAG).on_hover_and_drag_cursor(if *row {
            CursorIcon::ResizeHorizontal
        } else {
            CursorIcon::ResizeVertical
        });
        fill(ui.painter(), line, if re.hovered() || re.dragged() { DIM } else { EDGE });
        if let (true, Some(p)) = (re.dragged(), re.interact_pointer_pos()) {
            *f = (if *row { (p.x - r.left()) / r.width() } else { (p.y - r.top()) / r.height() }).clamp(0.12, 0.88)
        }
        a.handles(ui, x, path * 2);
        b.handles(ui, y, path * 2 + 1);
    }
}
fn cut(r: Rect, row: bool, f: f32) -> (Rect, Rect) {
    if row {
        let x = (r.left() + r.width() * f).round();
        (
            Rect::from_min_max(r.min, pos2(x - GAP / 2.0, r.bottom())),
            Rect::from_min_max(pos2(x + GAP / 2.0, r.top()), r.max),
        )
    } else {
        let y = (r.top() + r.height() * f).round();
        (
            Rect::from_min_max(r.min, pos2(r.right(), y - GAP / 2.0)),
            Rect::from_min_max(pos2(r.left(), y + GAP / 2.0), r.max),
        )
    }
}
/// Strona panelu pod kursorem dla `drop_on`.
pub fn side(r: Rect, p: eframe::egui::Pos2) -> u8 {
    let (x, y) = ((p.x - r.left()) / r.width(), (p.y - r.top()) / r.height());
    let m = [x, 1.0 - x, y, 1.0 - y];
    let i = (0..4).min_by(|a, b| m[*a].total_cmp(&m[*b])).unwrap();
    if m[i] > 0.28 {
        4
    } else {
        i as u8
    }
}
pub fn side_rect(r: Rect, s: u8) -> Rect {
    match s {
        0 => Rect::from_min_max(r.min, pos2(r.center().x, r.bottom())),
        1 => Rect::from_min_max(pos2(r.center().x, r.top()), r.max),
        2 => Rect::from_min_max(r.min, pos2(r.right(), r.center().y)),
        3 => Rect::from_min_max(pos2(r.left(), r.center().y), r.max),
        _ => r,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arrange() {
        let l = Lay::Leaf(0).add(1, false).add(2, false);
        let mut v = vec![];
        l.rects(Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0)), &mut v);
        assert_eq!(v.iter().map(|x| x.0).collect::<Vec<_>>(), [0, 1, 2]);
        assert!(v[0].1.height() == 100.0 && v[1].1.height() < 60.0 && v[2].1.top() > 50.0);
        let m = l.clone().drop_on(0, 1, 1);
        assert_eq!(m.leaves(), [1, 0, 2]);
        assert_eq!(l.clone().drop_on(0, 2, 4).leaves(), [2, 1, 0]);
        assert_eq!(l.remove(1).unwrap().leaves(), [0, 2]);
        assert_eq!(Lay::Leaf(0).add(1, false).add(2, false).add(3, false).leaves(), [0, 3, 1, 2]);
    }
}
