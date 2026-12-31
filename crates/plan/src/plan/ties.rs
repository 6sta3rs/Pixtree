//! Usunięcie, które miało ruszyć dopiero po innej zmianie, nie zostaje w planie bez niej.
use super::graph;
use crate::{Kind, Op, Plan};
use px_core::norm;
use std::collections::HashSet;

/// Na co czekają usunięcia, według rzeczywistych ścieżek.
pub struct Ties<'a> {
    ops: &'a [Op],
    /// (usunięcie, zmiana, na którą czeka, czy ona ma zająć zwolnione miejsce)
    ties: Vec<(usize, usize, bool)>,
}
impl<'a> Ties<'a> {
    pub fn new(ops: &'a [Op]) -> Self {
        // graf czyta dysk, a bez usunięć nie ma czego pilnować
        if !ops.iter().any(|o| o.kind == Kind::Delete) {
            return Ties { ops, ties: vec![] };
        }
        let g = graph(ops);
        let del = g.hard.iter().enumerate().filter(|(d, _)| ops[*d].kind == Kind::Delete);
        let mut ties: Vec<_> = del.flat_map(|(d, v)| v.iter().map(move |&i| (d, i, false))).collect();
        ties.extend(g.swaps.iter().map(|&(d, i)| (d, i, true)));
        Ties { ops, ties }
    }
    /// Te zmiany razem z usunięciami, których nie wolno bez nich zostawić.
    pub fn with(&self, mine: &[usize]) -> Vec<usize> {
        let rest: Vec<&Op> = (0..self.ops.len()).filter(|i| !mine.contains(i)).map(|i| &self.ops[i]).collect();
        mine.iter().copied().chain(self.widows(&rest)).collect()
    }
    /// Usunięcia, które są jeszcze w `now`, choć nie ma tam już tego, na co czekały.
    fn widows(&self, now: &[&Op]) -> Vec<usize> {
        // o tym samym elemencie decyduje już inna zmiana, albo co innego zajmie to miejsce
        let src: HashSet<String> = now.iter().filter(|o| o.kind != Kind::NewDir).map(|o| norm(&o.src)).collect();
        let dst: HashSet<String> = now.iter().filter_map(|o| o.target()).map(norm).collect();
        let lost = |d: usize, i: usize, swap: bool| {
            if swap {
                !dst.contains(&norm(&self.ops[d].src))
            } else {
                !src.contains(&norm(&self.ops[i].src))
            }
        };
        let mut out: Vec<usize> = self.ties.iter().filter(|t| lost(t.0, t.1, t.2)).map(|t| t.0).collect();
        out.sort();
        out.dedup();
        out.retain(|&d| now.contains(&&self.ops[d]));
        out
    }
}
impl Plan {
    /// Jedyne miejsce, przez które przechodzi każda zmiana planu, w której coś z niego odeszło: usuwa z planu usunięcia,
    /// które w `old` czekały na zmianę, której już nie ma. Zwraca je, żeby program mógł o nich powiedzieć.
    // ponytail: przy odejściu zmiany z planu z usunięciami czyta dysk w wątku okna; przy tysiącach zmian przenieść do tła
    pub fn settle(&mut self, old: &Plan) -> Vec<Op> {
        let id = |o: &Op| (o.kind as u8, o.src.clone(), o.dst.clone());
        let now: HashSet<_> = self.ops.iter().map(id).collect();
        if old.ops.iter().all(|o| now.contains(&id(o))) || !self.ops.iter().any(|o| o.kind == Kind::Delete) {
            return vec![];
        }
        let out: Vec<Op> = Ties::new(&old.ops)
            .widows(&self.ops.iter().collect::<Vec<_>>())
            .into_iter()
            .map(|d| old.ops[d].clone())
            .collect();
        self.ops.retain(|o| !out.contains(o));
        out
    }
}
