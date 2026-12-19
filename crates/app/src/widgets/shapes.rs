//! Prostokąty, linie, paski i ikony pikselowe.
use super::*;
use crate::icons::{Ic, ICONS};
use eframe::egui::{epaint::Mesh, *};

/// Ikona wyśrodkowana w (cx, cy), piksele zawsze na siatce ekranu.
pub fn ic(p: &Painter, i: Ic, cx: f32, cy: f32, c: Color32, s: f32) {
    let b = ICONS[i as usize];
    let px = p.ctx().pixels_per_point();
    let u = ((s * px).round().max(1.0)) / px;
    let sn = |v: f32| (v * px).round() / px;
    let (x0, y0) = (sn(cx - b[0].len() as f32 * u / 2.0), sn(cy - b.len() as f32 * u / 2.0));
    let dim = c.gamma_multiply(0.5);
    let mut m = Mesh::default();
    for (j, row) in b.iter().enumerate() {
        let row = row.as_bytes();
        let mut i = 0;
        while i < row.len() {
            let ch = row[i];
            let k = i;
            while i < row.len() && row[i] == ch {
                i += 1
            }
            if ch != b'.' {
                m.add_colored_rect(
                    Rect::from_min_max(
                        pos2(x0 + k as f32 * u, y0 + j as f32 * u),
                        pos2(x0 + i as f32 * u, y0 + (j + 1) as f32 * u),
                    ),
                    if ch == b'#' { c } else { dim },
                );
            }
        }
    }
    p.add(m);
}
pub fn cells(p: &Painter, x: f32, cy: f32, from: usize, to: usize, c: Color32, hh: f32) {
    let mut m = Mesh::default();
    for i in from..to {
        m.add_colored_rect(Rect::from_min_size(pos2(x + i as f32 * 5.0, (cy - hh / 2.0).round()), vec2(4.0, hh)), c)
    }
    p.add(m);
}
/// Pasek z kratek: wypełnione `c`, reszta ciemna.
pub fn bar(p: &Painter, x: f32, cy: f32, f: f32, c: Color32, n: usize, hh: f32) {
    if n == 0 {
        return;
    }
    let k = if f <= 0.0 || !f.is_finite() { 0 } else { ((f * n as f32).round() as usize).clamp(1, n) };
    cells(p, x, cy, 0, k, c, hh);
    cells(p, x, cy, k, n, OFF, hh);
}
pub fn fill(p: &Painter, r: Rect, c: Color32) {
    p.rect_filled(r, 0.0, c);
}
pub fn line(p: &Painter, x: f32, y: f32, w: f32) {
    fill(p, r4(x, y, w, 1.0), LN)
}
pub fn r4(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn boxed(p: &Painter, r: Rect, f: Color32, st: Color32) {
    p.rect(r, 3.0, f, Stroke::new(1.0, st), StrokeKind::Inside);
}
