//! Szukanie po nazwie w pokazanych dyskach.
use crate::{model::*, state::*, work::*};
use px_core::ROOT;
use std::time::Instant;

impl App {
    /// Doszedł albo zniknął pokazany dysk, albo zmieniła się ochrona: trafienia trzeba policzyć od nowa.
    pub(crate) fn search_again(&mut self) {
        if !self.query.is_empty() {
            self.qwhen = Some(Instant::now())
        }
    }
    pub(crate) fn run_search(&mut self) {
        self.qseq += 1;
        let q = self.query.trim().to_string();
        if q.is_empty() {
            self.end_search();
            return;
        }
        let (seq, trees, prot) = (self.qseq, self.trees.clone(), self.s.protect.clone());
        let ds = self.shown();
        self.bg(move || Msg::Hits(seq, find(&trees, &ds, &q, &prot)));
    }
    /// Są trafienia, na których można pracować: tylko wtedy na dole jest pasek działań.
    pub(crate) fn any_hits(&self) -> bool {
        self.hits.as_ref().is_some_and(|h| !h.list.is_empty())
    }
    pub fn end_search(&mut self) {
        (self.hits, self.qerr, self.qmode) = (None, None, 0);
        self.query.clear();
        self.qold.clear();
        (self.qwhen, self.qenter) = (None, false);
        self.qseq += 1;
        self.rev += 1;
        for v in self.views.values_mut() {
            if let Some(o) = v.saved.take() {
                v.open = o;
                v.reveal = true;
                v.sel.clear()
            }
        } // Del nie może ruszyć czegoś, czego już nie widać
        for d in self.shown() {
            if let Some(k) = self.view(d).active {
                self.open_to(d, k)
            }
        }
    }
}
pub fn find(trees: &Trees, ds: &[u8], q: &str, prot: &[String]) -> Result<Hits, String> {
    let mut h = Hits::default();
    for &d in ds {
        let Some(t) = &trees[d as usize] else { continue };
        for id in px_tools::search(t, q)? {
            if id == ROOT {
                continue;
            }
            h.ids.insert((d, id));
            h.list.push((d, id));
            h.size += t.get(id).size;
        }
    }
    h.list.sort_by_key(|&(d, i)| std::cmp::Reverse(trees[d as usize].as_ref().unwrap().get(i).size));
    // foldery nad trafieniami, od największych trafień
    for &(d, id) in &h.list {
        let t = trees[d as usize].as_ref().unwrap();
        let mut p = t.get(id).parent;
        while h.up.insert((d, p)) {
            h.show.push((d, p));
            if p == ROOT {
                break;
            }
            p = t.get(p).parent
        }
    }
    // ponytail: ochronę sprawdzamy dla 20 000 największych; usuwanie i tak sprawdza każdą ścieżkę ponownie
    for &(d, i) in h.list.iter().take(20000) {
        if let Some(r) = px_plan::protected(&trees[d as usize].as_ref().unwrap().path(i), prot) {
            h.prot_size += trees[d as usize].as_ref().unwrap().get(i).size;
            h.prot.insert((d, i), r);
        }
    }
    for x in &h.list {
        if !h.prot.contains_key(x) {
            *h.free.entry(x.0).or_insert(0) += 1
        }
    }
    Ok(h)
}
