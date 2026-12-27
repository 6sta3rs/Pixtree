//! Gdzie leżą rzeczy z planu, gdy część operacji jest już wykonana.
use super::edit::rest;
use crate::{Kind, Plan, Status};

/// Ścieżka po wykonanych przeniesieniach. `below`: tylko gdy leży głębiej niż przeniesiony folder,
/// bo sama jego dawna ścieżka jako cel oznacza już nową rzecz w zwolnionym miejscu.
pub fn follow<'a>(path: &str, below: bool, went: impl Iterator<Item = &'a (usize, String, String)>) -> String {
    went.fold(path.to_string(), |s, (_, a, b)| match rest(&s, a) {
        Some(r) if !below || !r.is_empty() => format!("{}{r}", b.trim_end_matches('\\')),
        _ => s,
    })
}
impl Plan {
    /// Niewykonana reszta planu. Przeniesiony folder zabrał ze sobą to, czego dotyczą dalsze operacje,
    /// a pod dawną ścieżką może już leżeć coś innego, więc ich ścieżki idą za nim.
    pub fn left(&self, st: &[Status], went: &[(usize, String, String)]) -> Plan {
        let done = |i: usize| st.get(i) == Some(&Status::Done);
        let mut p = self.clone();
        p.ops.clear();
        for (_, o) in self.ops.iter().enumerate().filter(|(i, _)| !done(*i)) {
            let (mut o, went) = (o.clone(), || went.iter().filter(|w| done(w.0)));
            o.src = follow(&o.src, o.kind == Kind::NewDir, went());
            if !o.dst.is_empty() {
                o.dst = follow(&o.dst, true, went())
            }
            p.ops.push(o)
        }
        p
    }
}
