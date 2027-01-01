//! Kolejność operacji: klasy, pętle i to, co stoi przez błąd innej.
use super::graph::err;
use crate::{Issue, Kind, Level, Op, Why};
use px_core::{tr, trf};

/// Klasa każdej operacji; pętle trafiają do `issues`.
pub(super) fn order(ops: &[Op], after: &[Vec<usize>], issues: &mut Vec<Issue>) -> Vec<u8> {
    let n = ops.len();
    let mut before: Vec<Vec<usize>> = vec![vec![]; n];
    for (i, v) in after.iter().enumerate() {
        for &k in v {
            before[k].push(i)
        }
    }
    let mut class: Vec<u8> = ops.iter().map(|o| if o.kind == Kind::Delete { 0 } else { 2 }).collect();
    let mut todo: Vec<usize> = (0..n).filter(|&i| class[i] == 0).collect();
    while let Some(k) = todo.pop() {
        for &i in &before[k] {
            if class[i] == 2 {
                class[i] = 1;
                todo.push(i)
            }
        }
    }
    // odpada to, co nie czeka na pętlę, potem to, na co pętla nie czeka; zostają same pętle
    let mut left = vec![true; n];
    for (to, from) in [(&before[..], after), (after, &before[..])] {
        let count = |i: usize| to[i].iter().filter(|&&k| left[k]).count();
        let mut wait: Vec<usize> = (0..n).map(count).collect();
        let mut todo: Vec<usize> = (0..n).filter(|&i| left[i] && wait[i] == 0).collect();
        while let Some(i) = todo.pop() {
            left[i] = false;
            for &k in &from[i] {
                wait[k] -= 1;
                if left[k] && wait[k] == 0 {
                    todo.push(k)
                }
            }
        }
    }
    for i in (0..n).filter(|&i| left[i]) {
        issues.push(err(
            i,
            Why::Loop,
            tr!("Zmiany zależą od siebie nawzajem", "Changes depend on each other"),
            trf!(
                "Nie da się ustalić kolejności dla {}. Przenieś najpierw jedną z nich w inne miejsce",
                "No order works for {}. Move one of them somewhere else first",
                ops[i].src
            ),
        ))
    }
    class
}
/// Dopisuje operacje, które same są w porządku, ale nie ruszą przez błąd innej.
pub(super) fn held(ops: &[Op], hard: &[Vec<usize>], swaps: &[(usize, usize)], issues: &mut Vec<Issue>) {
    let mut stuck = vec![false; ops.len()];
    let mut waits: Vec<Vec<usize>> = vec![vec![]; ops.len()]; // odwrotność `hard`
    for (i, v) in hard.iter().enumerate() {
        v.iter().for_each(|&j| waits[j].push(i))
    }
    // starego nie wolno usunąć, gdy nowe na pewno go nie zastąpi
    swaps.iter().for_each(|&(old, new)| waits[new].push(old));
    let mut todo: Vec<usize> = issues.iter().filter(|i| i.level == Level::Error).filter_map(|i| i.op).collect();
    todo.iter().for_each(|&i| stuck[i] = true);
    while let Some(j) = todo.pop() {
        for &i in &waits[j] {
            if !std::mem::replace(&mut stuck[i], true) {
                todo.push(i);
                issues.push(err(
                    i,
                    Why::Held,
                    tr!("Czeka na inną zmianę", "Waits for another change"),
                    trf!("{} może ruszyć dopiero po: {}", "{} can start only after: {}", ops[i].src, ops[j].src),
                ))
            }
        }
    }
}
