//! Karta z wierszami opisu.
use crate::widgets::*;
use eframe::egui::{self, vec2, Color32, Order, Pos2, Rect, Stroke, StrokeKind};

pub struct Line(pub &'static str, pub String, pub Color32);
pub fn card(ctx: &egui::Context, at: Pos2, title: &str, right: &str, lines: &[Line], edge: Color32, below: f32) {
    let p = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, egui::Id::unique("karta")));
    let w0 =
        lines.iter().map(|l| w(&l.1, 12.0)).fold(w(title, 12.0) + w(right, 12.0) + 20.0 - 58.0, f32::max) + 58.0 + 26.0;
    let win = ctx.content_rect();
    let s = vec2(w0.clamp(300.0, win.width() - 20.0), 34.0 + lines.len() as f32 * 18.0 + 6.0);
    let mut q = at;
    if q.y + s.y > win.bottom() - 26.0 {
        q.y = at.y - s.y - below
    }
    q.x = q.x.min(win.right() - s.x - 6.0).max(4.0);
    let r = Rect::from_min_size(q.round(), s);
    p.rect(r, 2.0, Color32::from_rgb(0x1A, 0x1A, 0x1A), Stroke::new(1.0, edge), StrokeKind::Inside);
    fill(&p, r4(r.left(), r.top(), 3.0, s.y), edge);
    tb(&p, r.left() + 14.0, r.top() + 17.0, title, WH, 12.0);
    trb(&p, r.right() - 12.0, r.top() + 17.0, right, WH, 12.0);
    for (i, l) in lines.iter().enumerate() {
        let y = r.top() + 40.0 + i as f32 * 18.0;
        t(&p, r.left() + 14.0, y, l.0, DIM, 12.0);
        tm(&p, r.left() + 70.0, y, &l.1, l.2, 12.0, s.x - 82.0);
    }
}
