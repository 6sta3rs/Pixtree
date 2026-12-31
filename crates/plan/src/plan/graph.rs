//! Zależności między operacjami: kolejność wykonania i konflikty.
use crate::{path::*, sys, Issue, Kind, Level, Op};
use px_core::{inside, tr, trf};
use std::collections::{BTreeSet, HashMap};
use std::{fs, path::Path};

/// Zależności między operacjami, policzone na rzeczywistych ścieżkach.
pub struct Graph {
    /// bezpieczna kolejność; operacji zapętlonych tu nie ma
    pub order: Vec<usize>,
    /// jeśli któraś z tych się nie udała, operacji nie wolno wykonać
    pub hard: Vec<Vec<usize>>,
    pub issues: Vec<Issue>,
    /// operacje zabierające coś z wnętrza i-tego folderu, zanim on ruszy
    pub(super) inner: Vec<Vec<usize>>,
}
fn err(op: usize, title: &str, text: String) -> Issue {
    Issue { level: Level::Error, op: Some(op), title: title.into(), text }
}
pub fn exists(p: &str) -> bool {
    fs::symlink_metadata(vp(p)).is_ok()
}

pub fn graph(ops: &[Op]) -> Graph {
    let n = ops.len();
    let (mut issues, mut bad) = (vec![], vec![false; n]);
    let mut src: Vec<Option<String>> = vec![None; n];
    let mut dst = src.clone();
    let (mut smap, mut tmap) = (HashMap::new(), HashMap::new());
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
            issues.push(err(i, tr!("Nieprawidłowa ścieżka", "Invalid path"), e));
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
                        tr!("Dwie operacje na tym samym elemencie", "Two operations on the same item"),
                        trf!("{} występuje w planie dwa razy", "{} appears in the plan twice", o.src),
                    ))
                }
                smap.insert(s.clone(), j);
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
                        tr!("Ten sam cel dwa razy", "Same target twice"),
                        trf!(
                            "Dwie operacje mają trafić w to samo miejsce: {t2}",
                            "Two operations go to the same place: {t2}"
                        ),
                    ))
                }
                tmap.insert(t.clone(), j);
            }
        }
    }
    let mut after: Vec<Vec<usize>> = vec![vec![]; n]; // i -> operacje czekające na i
    let (mut hard, mut inner) = (vec![vec![]; n], vec![vec![]; n]);
    for i in 0..n {
        let o = &ops[i];
        if bad[i] {
            // zepsuta operacja też miała coś uratować, więc folderu nad nią nie wolno usunąć
            if !matches!(o.kind, Kind::Delete | Kind::NewDir) {
                for u in ups(&key(&o.src)) {
                    if let Some(&j) = smap.get(u).filter(|&&j| ops[j].kind == Kind::Delete) {
                        hard[j].push(i)
                    }
                }
            }
            continue;
        }
        if let Some(s) = &src[i] {
            let mut near = true;
            for u in ups(s) {
                if let Some(&j) = smap.get(u) {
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
                        Kind::Delete => {
                            after[i].push(j);
                            if o.kind != Kind::Delete {
                                hard[j].push(i)
                            }
                        }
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
            if let Some(s) = &src[i] {
                if s != t && inside(t, s) {
                    issues.push(err(
                        i,
                        tr!("Cel leży w przenoszonym folderze", "Target is inside the moved folder"),
                        trf!("Nie można umieścić {} w nim samym", "Cannot put {} inside itself", o.src),
                    ))
                }
            }
            if let Some(&j) = smap.get(t) {
                if j != i && ops[j].kind.takes() {
                    after[j].push(i)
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
                            let gone = ops[j].kind != Kind::Copy
                                && std::iter::once(from.as_str())
                                    .chain(ups(&from))
                                    .take_while(|x| x.len() > a.len())
                                    .any(|x| smap.get(x).is_some_and(|&k| ops[k].kind.takes()));
                            if !gone && src[i].as_deref() != Some(&from) && exists(&from) {
                                issues.push(err(
                                    i,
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
    let mut before: Vec<Vec<usize>> = vec![vec![]; n]; // odwrotność `after`
    for (i, v) in after.iter().enumerate() {
        for &k in v {
            before[k].push(i)
        }
    }
    let mut wait: Vec<usize> = before.iter().map(Vec::len).collect();
    // najpierw usuwanie (0), potem to, na co usuwanie czeka (1), na końcu reszta (2)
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
    let mut ready: BTreeSet<(u8, usize)> = (0..n).filter(|&i| wait[i] == 0).map(|i| (class[i], i)).collect();
    let mut order = vec![];
    while let Some((_, i)) = ready.pop_first() {
        order.push(i);
        for &k in &after[i] {
            wait[k] -= 1;
            if wait[k] == 0 {
                ready.insert((class[k], k));
            }
        }
    }
    for i in (0..n).filter(|&i| wait[i] > 0) {
        issues.push(err(
            i,
            tr!("Operacje zależą od siebie nawzajem", "Operations depend on each other"),
            trf!(
                "Nie da się ustalić kolejności dla {}. Przenieś najpierw jedną z nich w inne miejsce",
                "No order works for {}. Move one of them somewhere else first",
                ops[i].src
            ),
        ))
    }

    for (i, o) in ops.iter().enumerate().filter(|(i, _)| !bad[*i]) {
        if o.kind != Kind::NewDir && !exists(&o.src) {
            issues.push(err(
                i,
                tr!("Nie ma źródła", "Source is missing"),
                trf!("{} nie istnieje", "{} does not exist", o.src),
            ));
            continue;
        }
        if o.kind.takes() {
            if let Some(w) = protected(&o.src, &[]) {
                issues.push(err(i, tr!("Miejsce chronione", "Protected place"), format!("{}: {w}", o.src)))
            }
        }
        let Some(t) = o.target() else { continue };
        if let Some(w) = protected(t, &[]) {
            issues.push(err(i, tr!("Miejsce chronione", "Protected place"), format!("{t}: {w}")))
        }
        if !sys::drive_exists(t.chars().next().unwrap_or('?')) {
            issues.push(err(
                i,
                tr!("Nie ma dysku docelowego", "Target drive is missing"),
                trf!("Dysk {} nie jest podłączony", "Drive {} is not connected", &t[..2]),
            ));
            continue;
        }
        if o.kind == Kind::NewDir {
            if exists(t) && !Path::new(&vp(t)).is_dir() {
                issues.push(err(
                    i,
                    tr!("Cel już istnieje", "Target already exists"),
                    trf!("{t} jest plikiem", "{t} is a file"),
                ))
            }
            continue;
        }
        if o.src == *t || o.kind == Kind::Copy && src[i] == dst[i] {
            issues.push(err(i, tr!("Cel taki sam jak źródło", "Target same as source"), o.src.clone()));
            continue;
        }
        let vacated = smap.get(dst[i].as_deref().unwrap_or("")).is_some_and(|&j| ops[j].kind.takes());
        if exists(t) && !vacated {
            issues.push(err(
                i,
                tr!("Cel już istnieje", "Target already exists"),
                trf!("{t} już istnieje, nic nie zostanie nadpisane", "{t} already exists, nothing will be overwritten"),
            ))
        }
    }
    Graph { order, hard, issues, inner }
}
