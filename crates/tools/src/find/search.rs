//! Szukanie w drzewie.
use super::{
    ext,
    par_walk::{par_walk, V},
    query::{contains, glob, lower, parse},
};
use px_core::{tr, Id, Node, Tree, ROOT};
use rayon::prelude::*;
use std::{
    cmp::Reverse,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

/// Zapytanie: "node_modules" (dokładna nazwa, gdy istnieje taki folder, inaczej fragment), "*.mp4", ">1GB", "<10MB", "ext:zip",
/// "dir:" / "file:"; człony łączone spacją = i. Trafienie w folder zatrzymuje szukanie w jego wnętrzu.
/// Sam rozmiar (">1GB") dotyczy plików, bo inaczej wynikiem byłyby tylko C:\Users i C:\Windows; foldery: "dir: >1GB".
pub fn search(t: &Tree, query: &str) -> Result<Vec<Id>, String> {
    if query.trim().is_empty() {
        return Ok(vec![]);
    }
    let mut q = parse(query)?;
    if !q.exts.is_empty() || (q.dir.is_none() && q.words.is_empty() && q.globs.is_empty()) {
        if q.dir == Some(true) {
            return Err(tr!(
                "Folder nie ma rozszerzenia, usuń dir: albo ext:",
                "A folder has no extension, remove dir: or ext:"
            )
            .into());
        }
        q.dir = Some(false);
    }
    let size = |n: &Node| n.size >= q.lo && n.size <= q.hi;
    let mut v = vec![];
    let mut exact = false;
    if let ([w], true, true) = (&q.words[..], q.globs.is_empty(), q.dir != Some(false)) {
        let seen = AtomicBool::new(false);
        v = par_walk(t, ROOT, |(b, v): &mut (String, V), i, n| {
            if !n.is_dir() || i == ROOT || lower(t.name(i), b) != w {
                return true;
            }
            seen.store(true, Relaxed);
            if size(n) {
                v.push((Reverse(n.size), i))
            }
            !size(n)
        });
        exact = seen.into_inner();
    }
    if !exact {
        v = par_walk(t, ROOT, |(b, v): &mut (String, V), i, n| {
            if i == ROOT || q.dir.is_some_and(|d| d != n.is_dir()) || !size(n) {
                return true;
            }
            let s = lower(t.name(i), b);
            if !(q.exts.is_empty() || q.exts.iter().any(|e| e == ext(s)))
                || !q.words.iter().all(|w| contains(s, w))
                || !q.globs.iter().all(|g| glob(g, s))
            {
                return true;
            }
            v.push((Reverse(n.size), i));
            false
        });
    }
    let mut v: V = v.into_par_iter().flat_map_iter(|x| x.1).collect();
    v.par_sort_unstable();
    Ok(v.into_iter().map(|x| x.1).collect())
}
