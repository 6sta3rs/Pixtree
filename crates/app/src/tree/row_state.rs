//! Co plan i szukanie mówią o wierszu i jakie ma przez to kolory.
use super::hits::*;
use super::*;
use crate::panes::disk_color;
use eframe::egui::Color32;
use px_core::Id;
use px_plan::{Kind, Op};

pub(super) struct RowState<'a> {
    pub real: Option<(u8, Id)>,
    pub op: Option<(&'a Op, usize, Id)>,
    pub virt: Option<&'a VNode>,
    pub part: Part,
    pub dim: bool,
    pub hit: bool,
    pub prot: Option<&'a String>,
    pub dead: bool,
    pub name: Color32,
    pub sizec: Color32,
    pub barc: Color32,
}
pub(super) fn row_state<'a>(a: &'a App, cx: &Cx, g: &Geo, k: Key, more: bool) -> RowState<'a> {
    let Geo { flat, ro, hits_on, .. } = *g;
    // stan w planie
    let real = cx.real(k);
    let op = real
        .filter(|_| !matches!(k.1, RKey::Virt(_) | RKey::Ghost(..)))
        .and_then(|(d, i)| a.ov.op_of(cx.tree(d), d, i))
        .map(|(o, n)| (&a.plan.ops[o], o, n));
    let virt = if let RKey::Virt(x) = k.1 { a.ov.virt.get(&x) } else { None };
    let part = real.and_then(|r| a.ov.part.get(&r)).copied().unwrap_or_default();
    let dim = hits_on
        && !flat
        && !is_hit(a, k)
        && !real.is_some_and(|r| a.hits.as_ref().unwrap().up.contains(&r))
        && !under_hit(a, k);
    let hit = hits_on && is_hit(a, k);
    let prot = if hit { a.hits.as_ref().unwrap().prot.get(&real.unwrap()) } else { None };
    let dead = matches!(op, Some((o, ..)) if o.kind == Kind::Delete);
    let col = if more || dim {
        None
    } else if hit {
        Some(if prot.is_some() { DIM } else { HIT })
    } else if let Some((o, i, n)) = op {
        match o.kind {
            Kind::Move => Some(disk_color(a, a.ov.dst.get(&i).copied())),
            Kind::Copy => None,
            Kind::Delete => Some(RM),
            Kind::Rename if Some(n) == real.map(|r| r.1) => Some(RN),
            _ => None,
        }
    } else if let Some(x) = virt {
        if x.src.is_some() {
            Some(disk_color(a, Some(k.0)))
        } else {
            Some(AD)
        }
    } else if matches!(k.1, RKey::Ghost(..)) {
        Some(disk_color(a, Some(k.0)))
    } else {
        None
    };
    let (name, sizec, barc) = if more {
        (DIM, DIM, BAR)
    } else if dim {
        (GREY, GREY, Color32::from_gray(0x55))
    } else if ro {
        (col.unwrap_or(DIM), DIM, GREY)
    } else {
        (col.unwrap_or(WH), col.unwrap_or(WH), col.filter(|_| !hit).unwrap_or(BAR))
    };
    RowState { real, op, virt, part, dim, hit, prot, dead, name, sizec, barc }
}
