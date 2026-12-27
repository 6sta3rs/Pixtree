//! Treemapa: kafelki, powiększanie, zaznaczanie (także ramką), menu i dymek.
mod head;
mod view;
mod zoom;

pub use head::head;
pub use view::draw;

use zoom::{notches, Aim};

use crate::panes;
use crate::{model::*, state::*, widgets::*};
use eframe::egui::{epaint::Mesh, pos2, vec2, Color32, Pos2, Rect};
use px_core::{Id, Tree};
use px_plan::Kind;
use px_tools::{Cat, Tile};
use std::sync::Arc;

#[derive(Default)]
pub struct MapState {
    /// folder pokazany na całej mapie
    pub root: Id,
    key: (u64, Id, [i32; 4], bool),
    tiles: Vec<Tile>,
    mesh: Option<Arc<Mesh>>,
    /// po usunięciu mapa czeka z nowym układem na następny klik, żeby nic nie uciekło spod kursora
    pub hold: bool,
    /// początek ramki zaznaczania
    lasso: Option<Pos2>,
    aim: Option<Aim>,
    /// niepełny ząbek kółka (touchpad wysyła ułamki)
    turn: f32,
}
pub(crate) const HEADBG: Color32 = Color32::from_rgb(0x24, 0x24, 0x24);
pub(crate) fn quad(m: &mut Mesh, r: Rect, c: Color32) {
    let (a, b) = (mix(c, 0.22), mix(c, -0.16));
    let i = m.vertices.len() as u32;
    for (p, c) in [(r.left_top(), a), (r.right_top(), a), (r.right_bottom(), b), (r.left_bottom(), b)] {
        m.colored_vertex(p, c)
    }
    m.add_triangle(i, i + 1, i + 2);
    m.add_triangle(i, i + 2, i + 3);
}
pub(crate) fn tile_color(a: &App, t: &Tree, d: u8, x: &Tile) -> Color32 {
    if a.s.map_plan {
        return match a.ov.op_of(t, d, x.id).map(|(i, _)| (i, a.plan.ops[i].kind)) {
            Some((i, Kind::Move | Kind::Copy)) => panes::disk_color(a, a.ov.dst.get(&i).copied()),
            Some((_, Kind::Delete)) => RM,
            Some((_, Kind::Rename)) => RN,
            _ => STAY,
        };
    }
    if x.rest || t.get(x.id).is_dir() {
        return cat_color(Cat::Other);
    }
    cat_color(px_tools::category(t.name(x.id)))
}
pub(crate) fn rect(x: &Tile) -> Rect {
    Rect::from_min_size(pos2(x.r.x, x.r.y), vec2(x.r.w, x.r.h))
}
