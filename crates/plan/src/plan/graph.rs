//! Zależności między operacjami: co na co czeka i konflikty.
use super::{
    order::{held, order},
    places::places,
};
use crate::{path::*, Issue, Kind, Level, Op, Why};
use px_core::{inside, tr, trf};
use std::collections::HashMap;
use std::fs;

/// Zależności między operacjami, policzone na rzeczywistych ścieżkach.
pub struct Graph {
    /// i -> operacje, które wolno zacząć dopiero po końcu i-tej (udanym albo nie)
    pub after: Vec<Vec<usize>>,
    /// jeśli któraś z tych się nie udała, operacji nie wolno wykonać
    pub hard: Vec<Vec<usize>>,
    /// 0 usuwanie, 1 to, na co usuwanie czeka, 2 reszta
    pub class: Vec<u8>,
    /// (usuwanie, operacja, która zajmie zwolnione miejsce): zamiana starego na nowe
    pub swaps: Vec<(usize, usize)>,
    pub issues: Vec<Issue>,
    /// operacje zabierające coś z wnętrza i-tego folderu, zanim on ruszy
    pub(super) inner: Vec<Vec<usize>>,
}
pub(super) fn err(op: usize, why: Why, title: &str, text: String) -> Issue {
    Issue { level: Level::Error, why, op: Some(op), title: title.into(), text }
}
pub fn exists(p: &str) -> bool {
    fs::symlink_metadata(vp(p)).is_ok()
}
/// Na pewno nie ma: dysk odpowiada i mówi, że nie zna tej ścieżki.
pub fn gone(p: &str) -> bool {
    p.get(..3).is_some_and(exists)
        && fs::symlink_metadata(vp(p)).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

pub fn graph(ops: &[Op]) -> Graph {
    let n = ops.len();
    let (mut issues, mut bad) = (vec![], vec![false; n]);
    let mut src: Vec<Option<String>> = vec![None; n];
    let mut dst = src.clone();
    let (mut smap, mut tmap) = (HashMap::new(), HashMap::new());
    // dalsze zmiany tego samego elementu, choćby pod inną nazwą; `smap` zna tylko pierwszą
    let mut twins: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, o) in ops.iter().enumerate() {
        let paths: Vec<&str> = match o.kind {
            Kind::Delete | Kind::NewDir => vec![&o.src],
            _ => vec![&o.src, &o.dst],
        };
        if let Some(e) = paths.iter().find_map(|p| match clean(p) {
            Err(e) => Some(e),
            Ok(c) if c != **p => Some(trf!("zapis ścieżki nie jest pełny: {p}", "not a full path: {p}")),
            _ => None,
        }) {
            issues.push(err(i, Why::Path, tr!("Nieprawidłowa ścieżka", "Invalid path"), e));
            bad[i] = true;
            continue;
        }
        if o.kind != Kind::NewDir {
            src[i] = Some(key(&o.src))
        }
        dst[i] = o.target().map(key);
        if let Some(s) = &src[i] {
            if let Some(j) = smap.insert(s.clone(), i) {
                // obie: nie wiadomo, o którą chodziło, a jedną z nich może być usunięcie
                for k in [j, i] {
                    issues.push(err(
                        k,
                        Why::Twice,
                        tr!("Dwie zmiany tego samego elementu", "Two changes to the same item"),
                        trf!("{} występuje w planie dwa razy", "{} appears in the plan twice", o.src),
                    ))
                }
                smap.insert(s.clone(), j);
                twins.entry(j).or_default().push(i);
                (bad[i], src[i], dst[i]) = (true, None, None);
                continue;
            }
        }
        if let Some(t) = &dst[i] {
            if let Some(j) = tmap.insert(t.clone(), i) {
                let t2 = o.target().unwrap_or("");
                for k in [j, i] {
                    issues.push(err(
                        k,
                        Why::SameTarget,
                        tr!("Ten sam cel dwa razy", "Same target twice"),
                        trf!(
                            "Dwie zmiany mają trafić w to samo miejsce: {t2}",
                            "Two changes go to the same place: {t2}"
                        ),
                    ))
                }
                tmap.insert(t.clone(), j);
            }
        }
    }
    let mut after: Vec<Vec<usize>> = vec![vec![]; n];
    let (mut hard, mut inner, mut swaps) = (vec![vec![]; n], vec![vec![]; n], vec![]);
    // wszystkie usunięcia elementu, który zmienia `j`
    let dels = |j: usize| {
        let all = std::iter::once(j).chain(twins.get(&j).into_iter().flatten().copied());
        all.filter(|&k| ops[k].kind == Kind::Delete).collect::<Vec<_>>()
    };
    for i in 0..n {
        let o = &ops[i];
        if bad[i] {
            // drugie usunięcie tego samego też czeka na kopię folderu, w którym to leży
            if o.kind == Kind::Delete {
                let k = key(&clean(&o.src).unwrap_or(o.src.clone()));
                hard[i].extend(ups(&k).filter_map(|u| smap.get(u)).filter(|&&j| ops[j].kind == Kind::Copy))
            }
            // zepsuta operacja też miała coś uratować, więc folderu nad nią nie wolno usunąć
            if !matches!(o.kind, Kind::Delete | Kind::NewDir) {
                for u in ups(&key(&clean(&o.src).unwrap_or(o.src.clone()))) {
                    if let Some(&j) = smap.get(u) {
                        dels(j).into_iter().for_each(|d| hard[d].push(i))
                    }
                }
                // a starego, którego miejsce miała zająć, nikt by nie zastąpił
                if let Some(&j) = smap.get(&key(&clean(&o.dst).unwrap_or(o.dst.clone()))) {
                    swaps.extend(dels(j).into_iter().map(|d| (d, i)))
                }
            }
            continue;
        }
        if let Some(s) = &src[i] {
            let mut near = true;
            for u in ups(s) {
                if let Some(&j) = smap.get(u) {
                    if o.kind != Kind::Delete {
                        dels(j).into_iter().for_each(|d| hard[d].push(i))
                    }
                    let with_j = dst[i].as_ref().zip(dst[j].as_ref()).is_some_and(|(a, b)| a != b && inside(a, b));
                    match ops[j].kind {
                        Kind::Copy => {
                            if o.kind != Kind::Copy {
                                after[j].push(i);
                                if o.kind == Kind::Delete {
                                    hard[i].push(j)
                                }
                            }
                        }
                        Kind::Delete => after[i].push(j),
                        // np. A -> B oraz A\x -> B\y: najpierw cały folder, potem zmiana w nowym miejscu
                        _ if with_j => {}
                        _ => after[i].push(j),
                    }
                    if near && o.kind.takes() && ops[j].kind.takes() {
                        near = false;
                        if !with_j {
                            inner[j].push(i)
                        }
                    }
                }
            }
        }
        if let Some(t) = &dst[i] {
            if src[i].as_ref().is_some_and(|s| s != t && inside(t, s)) {
                issues.push(err(
                    i,
                    Why::Inside,
                    tr!("Cel leży w przenoszonym folderze", "Target is inside the moved folder"),
                    trf!("Nie można umieścić {} w nim samym", "Cannot put {} inside itself", o.src),
                ))
            }
            if let Some(&j) = smap.get(t) {
                if j != i && ops[j].kind.takes() {
                    // miejsce, którego nikt nie zwolnił, jest zajęte
                    after[j].push(i);
                    hard[i].push(j);
                    swaps.extend(dels(j).into_iter().map(|d| (d, i)))
                }
            }
            for u in ups(t) {
                if let Some(&j) = smap.get(u) {
                    if j != i {
                        match ops[j].kind {
                            Kind::Copy => after[j].push(i),
                            // usunięcie też stoi: inaczej zniknąłby folder, do którego coś miało trafić
                            Kind::Delete => {
                                let title = tr!("Cel leży w usuwanym folderze", "Target is inside a deleted folder");
                                for k in [i, j] {
                                    issues.push(err(
                                        k,
                                        Why::Doomed,
                                        title,
                                        trf!("{} ma zostać usunięty", "{} is going to be deleted", ops[j].src),
                                    ))
                                }
                            }
                            _ => after[i].push(j),
                        }
                    }
                }
                if let Some(&j) = tmap.get(u) {
                    if j != i {
                        after[j].push(i);
                        hard[i].push(j);
                        // to samo miejsce zajmie już plik, który przyjedzie razem z folderem
                        if let (Some(b), Some(a)) = (&dst[j], &src[j]) {
                            let from = format!("{a}{}", &t[b.len()..]);
                            let left = ops[j].kind != Kind::Copy
                                && std::iter::once(from.as_str())
                                    .chain(ups(&from))
                                    .take_while(|x| x.len() > a.len())
                                    .any(|x| smap.get(x).is_some_and(|&k| ops[k].kind.takes()));
                            if !left && src[i].as_deref() != Some(&from) && exists(&from) {
                                issues.push(err(
                                    i,
                                    Why::Taken,
                                    tr!("Cel już istnieje", "Target already exists"),
                                    trf!(
                                        "{} będzie już zajęte po przeniesieniu {}",
                                        "{} will already be taken after moving {}",
                                        o.target().unwrap_or(""),
                                        ops[j].src
                                    ),
                                ))
                            }
                        }
                    }
                }
            }
        }
    }
    let class = order(ops, &after, &mut issues);
    let free = |i: usize| smap.get(dst[i].as_deref().unwrap_or("")).is_some_and(|&j| ops[j].kind.takes());
    places(ops, &|i| !bad[i], &|i| src[i] == dst[i], &free, &mut issues);
    held(ops, &hard, &swaps, &mut issues);
    Graph { after, hard, class, swaps, issues, inner }
}
