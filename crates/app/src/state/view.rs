//! Stan jednego panelu z drzewem.
use crate::model::*;
use eframe::egui::Rect;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct View {
    pub open: HashSet<Key>,
    pub full: HashSet<Key>,
    pub sel: HashSet<Key>,
    pub active: Option<Key>,
    pub anchor: Option<Key>,
    pub scroll: f32,
    pub rows: Vec<Row>,
    pub sort: Sort,
    pub asc: bool,
    pub rev: u64,
    pub pos: HashMap<Key, f32>,
    pub rect: Rect2,
    pub reveal: bool,
    /// co było rozwinięte przed szukaniem
    pub saved: Option<HashSet<Key>>,
}
#[derive(Clone, Copy)]
pub struct Rect2(pub Rect);
impl Default for Rect2 {
    fn default() -> Self {
        Rect2(Rect::NOTHING)
    }
}
