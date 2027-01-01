//! Usunięcie, które miało ruszyć dopiero po innej zmianie, nie zostaje w planie bez niej.
use super::graph;
use crate::{path::*, Kind, Op, Plan};
use px_core::norm;
use std::collections::{HashMap, HashSet};

/// Na co czekają usunięcia, według rzeczywistych ścieżek z chwili liczenia.
#[derive(Clone, Default)]
pub struct Ties {
    ops: Vec<Op>,
    /// (usunięcie, zmiana, na którą czeka, czy ona ma zająć zwolnione miejsce)
    ties: Vec<(usize, usize, bool)>,
}
fn id(o: &Op) -> (u8, &str, &str) {
    (o.kind as u8, &o.src, &o.dst)
}
impl Ties {
    pub fn new(ops: &[Op]) -> Self {
        // graf czyta dysk, a bez usunięć nie ma czego pilnować
        if !ops.iter().any(|o| o.kind == Kind::Delete) {
            return Ties { ops: ops.to_vec(), ties: vec![] };
        }
        let g = graph(ops);
        let del = g.hard.iter().enumerate().filter(|(d, _)| ops[*d].kind == Kind::Delete);
        let mut ties: Vec<_> = del.flat_map(|(d, v)| v.iter().map(move |&i| (d, i, false))).collect();
        ties.extend(g.swaps.iter().map(|&(d, i)| (d, i, true)));
        Ties { ops: ops.to_vec(), ties }
    }
    /// Czy policzono je dla dokładnie takich zmian.
    pub fn of(&self, ops: &[Op]) -> bool {
        self.ops == ops
    }
    /// Te zmiany razem z usunięciami, których nie wolno bez nich zostawić.
    pub fn with(&self, mine: &[usize]) -> Vec<usize> {
        let rest: Vec<&Op> = (0..self.ops.len()).filter(|i| !mine.contains(i)).map(|i| &self.ops[i]).collect();
        mine.iter().copied().chain(self.widows(&rest)).collect()
    }
    /// Usunięcia, które są jeszcze w `now`, choć nie ma tam już tego, na co czekały.
    fn widows(&self, now: &[&Op]) -> Vec<usize> {
        let same: HashSet<_> = now.iter().map(|o| id(o)).collect();
        // o tym samym elemencie decyduje już inna zmiana, albo co innego zajmie to miejsce
        let src: HashSet<String> = now.iter().filter(|o| o.kind != Kind::NewDir).map(|o| norm(&o.src)).collect();
        let dst: HashSet<String> = now.iter().filter_map(|o| o.target()).map(norm).collect();
        let lost = |d: usize, i: usize, swap: bool| {
            if same.contains(&id(&self.ops[i])) {
                false
            } else if swap {
                !dst.contains(&norm(&self.ops[d].src))
            } else {
                !src.contains(&norm(&self.ops[i].src))
            }
        };
        let mut out: Vec<usize> = self.ties.iter().filter(|t| lost(t.0, t.1, t.2)).map(|t| t.0).collect();
        out.sort();
        out.dedup();
        out.retain(|&d| same.contains(&id(&self.ops[d])));
        out
    }
}
impl Plan {
    /// Jedyne miejsce, przez które przechodzi każda zmiana planu, w której coś z niego odeszło: usuwa z planu usunięcia,
    /// które w `old` czekały na zmianę, której już nie ma. Zwraca je, żeby program mógł o nich powiedzieć.
    pub fn settle(&mut self, old: &Plan) -> Vec<Op> {
        let now: HashSet<_> = self.ops.iter().map(id).collect();
        if old.ops.iter().all(|o| now.contains(&id(o))) || !self.ops.iter().any(|o| o.kind == Kind::Delete) {
            return vec![];
        }
        self.settle_by(&Ties::new(&old.ops))
    }
    /// To samo według zależności policzonych wcześniej, na przykład zanim zniknęło dowiązanie, przez które szła ścieżka.
    pub fn settle_by(&mut self, ties: &Ties) -> Vec<Op> {
        let out = ties.widows(&self.ops.iter().collect::<Vec<_>>());
        let out: HashSet<_> = out.into_iter().map(|d| id(&ties.ops[d])).collect();
        self.take(|o| out.contains(&id(o)))
    }
    fn take(&mut self, out: impl FnMut(&Op) -> bool) -> Vec<Op> {
        let (gone, left) = std::mem::take(&mut self.ops).into_iter().partition(out);
        self.ops = left;
        gone
    }
}
/// Cofnięcie oddaje `back` na stare miejsca, więc z planów odchodzi każde usunięcie, które by coś z tego zabrało.
/// Zwraca te usunięcia, osobno dla każdego planu.
pub fn spare(plans: &mut [&mut Plan], back: &[String]) -> Vec<Vec<Op>> {
    let back: HashSet<String> = back.iter().map(|p| key(p)).collect();
    let over: HashSet<&str> = back.iter().flat_map(|k| ups(k)).collect();
    // samo to, coś nad tym albo część tego, co wróciło
    let takes = |k: &str| back.contains(k) || over.contains(k) || ups(k).any(|u| back.contains(u));
    // plany zwykle powtarzają te same usunięcia, a `key` pyta dysk
    let mut seen: HashMap<String, bool> = HashMap::new();
    let mut hit = |o: &Op| {
        o.kind == Kind::Delete && !back.is_empty() && *seen.entry(o.src.clone()).or_insert_with(|| takes(&key(&o.src)))
    };
    plans.iter_mut().map(|p| p.take(&mut hit)).collect()
}
