//! Suma wg typu i największe pliki.
use super::{
    category, ext,
    par_walk::{par_walk, V},
    query::lower,
};
use crate::TypeRow;
use px_core::{Id, Tree, LINK};
use rayon::prelude::*;
use std::{cmp::Reverse, collections::HashMap};

/// Suma wg rozszerzenia, od największej.
pub fn types(t: &Tree, from: Id) -> Vec<TypeRow> {
    type M = HashMap<String, (u64, u64)>;
    let m = par_walk(t, from, |(b, m): &mut (String, M), i, n| {
        if !n.is_dir() && n.flags & LINK == 0 {
            let e = lower(ext(t.name(i)), b);
            if let Some(x) = m.get_mut(e) {
                x.0 += n.size;
                x.1 += 1
            } else {
                m.insert(e.into(), (n.size, 1));
            }
        }
        true
    })
    .into_par_iter()
    .map(|x| x.1)
    .reduce(M::new, |a, b| {
        let (mut a, b) = if a.len() < b.len() { (b, a) } else { (a, b) };
        for (k, v) in b {
            let x = a.entry(k).or_default();
            x.0 += v.0;
            x.1 += v.1
        }
        a
    });
    let mut v: Vec<_> = m
        .into_iter()
        .map(|(ext, (size, files))| TypeRow { cat: category(&format!("x.{ext}")), ext, size, files })
        .collect();
    v.sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.ext.cmp(&b.ext)));
    v
}

/// `n` największych plików.
pub fn largest(t: &Tree, from: Id, n: usize) -> Vec<Id> {
    if n == 0 {
        return vec![];
    }
    let cut = |v: &mut V| {
        if v.len() > n {
            v.select_nth_unstable(n - 1);
            v.truncate(n)
        }
    };
    let mut v: V = par_walk(t, from, |v: &mut V, i, x| {
        if !x.is_dir() && x.flags & LINK == 0 {
            v.push((Reverse(x.size), i));
            if v.len() >= n.saturating_mul(2).max(1024) {
                cut(v)
            }
        }
        true
    })
    .into_iter()
    .flatten()
    .collect();
    cut(&mut v);
    v.par_sort_unstable();
    v.into_iter().map(|x| x.1).collect()
}
