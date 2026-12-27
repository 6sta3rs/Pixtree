//! Składanie drzewa z rekordów w dowolnej kolejności.
use super::{merge, Rec, META, NONE, REF, ROOT_REC};
use crate::{flags, name_hash, rank, Progress, REC_MAX};
use px_core::{Builder, Id, Tree, DIR, ROOT};
use std::{collections::HashMap, sync::atomic::Ordering::Relaxed};

pub(super) struct Acc {
    b: Builder,
    /// numer kolejny rodzica dla każdego węzła (wykrywa odwołania do folderu, którego już nie ma)
    pseq: Vec<u16>,
    /// rekord -> węzeł folderu / numer kolejny rekordu
    node: Vec<Id>,
    seq: Vec<u16>,
    /// pliki z kilkoma nazwami: (pierwszy węzeł, liczba nazw), węzły obok siebie
    links: Vec<(Id, u32)>,
    parts: HashMap<u32, Vec<Rec>>,
}
impl Acc {
    pub(super) fn new(records: usize) -> Self {
        Acc {
            b: Builder::new(records),
            pseq: vec![0],
            node: vec![NONE; records],
            seq: vec![0; records],
            links: vec![],
            parts: HashMap::new(),
        }
    }
    /// Przyjmuje rekord; zwraca (pliki, bajty) do licznika.
    pub(super) fn add(&mut self, no: usize, r: Rec) -> (u64, u64) {
        if r.base != 0 || r.list {
            let key = if r.base != 0 { (r.base & REF).min(NONE as u64) as u32 } else { no as u32 };
            self.parts.entry(key).or_default().push(r);
            return (0, 0);
        }
        self.emit(no, r)
    }
    fn emit(&mut self, no: usize, mut r: Rec) -> (u64, u64) {
        if no >= self.node.len() {
            return (0, 0);
        }
        if no == ROOT_REC {
            (self.node[no], self.seq[no]) = (ROOT, r.seq);
            return (0, 0);
        }
        if r.names.iter().any(|n| !n.1) {
            r.names.retain(|n| !n.1)
        } else {
            r.names.truncate(1)
        }
        if r.names.is_empty() {
            if no < 24 {
                return (0, 0);
            } // zarezerwowane przez NTFS
            r.names.push((0, false, format!("#{no}")));
        }
        let f = flags(r.dir, r.attr, r.tag);
        if no < 16 {
            if no == 8 {
                r.alloc = 0
            } // $BadClus udaje plik wielkości dysku
            r.size = r.alloc;
        }
        let (mut size, mut alloc) = if r.dir { (0, 0) } else { (r.size, r.alloc) };
        let out = (if r.dir { 0 } else { r.names.len() as u64 }, alloc);
        let first = self.b.len() as Id;
        if r.dir {
            r.names.truncate(1);
            (self.node[no], self.seq[no]) = (first, r.seq)
        } else if r.names.len() > 1 {
            self.links.push((first, r.names.len() as u32))
        }
        for (p, _, name) in &r.names {
            let parent = if no < 16 { META } else { (p & REF).min(NONE as u64) as u32 };
            // skrót nazwy folderu czeka w `size` na liczenie rang, potem jest zerowany
            let id = self.b.push(parent, name, if r.dir { name_hash(name) } else { size }, alloc, r.mtime, f);
            if !r.dir && no < REC_MAX {
                self.b.node_mut(id).rec = no as u32
            }
            self.pseq.push((p >> 48) as u16);
            (size, alloc) = (0, 0);
        }
        out
    }
    pub(super) fn finish(mut self, root: &str, p: &Progress) -> Tree {
        for (no, parts) in std::mem::take(&mut self.parts) {
            let Some(r) = merge(parts) else { continue };
            let (f, by) = self.emit(no as usize, r);
            p.files.fetch_add(f, Relaxed);
            p.bytes.fetch_add(by, Relaxed);
        }
        let Acc { mut b, pseq, node, seq, links, .. } = self;
        let n = b.len() as Id;
        let meta = b.push(ROOT, "$NTFS", 0, 0, 0, DIR);
        let mut lost = vec![];
        for i in 1..n {
            let x = b.node_mut(i);
            let p = x.parent as usize;
            x.parent = match node.get(p) {
                _ if x.parent == META => meta,
                Some(&d) if d != NONE && (seq[p] == pseq[i as usize] || pseq[i as usize] == 0) => d,
                _ => {
                    lost.push(i);
                    ROOT
                }
            };
        }
        drop((pseq, seq));
        // foldery wskazujące na siebie nawzajem (uszkodzony dysk) też są zgubione
        let mut seen = vec![0u32; n as usize + 1];
        for &d in node.iter().filter(|&&d| d != NONE && d != ROOT) {
            let mut i = d;
            while i != ROOT && seen[i as usize] == 0 {
                seen[i as usize] = d;
                i = b.node_mut(i).parent
            }
            if i != ROOT && seen[i as usize] == d {
                // wróciliśmy do węzła z tego samego przejścia
                b.node_mut(i).parent = ROOT;
                lost.push(i);
            }
        }
        drop(seen);
        let dirs: Vec<(u32, Id)> = node
            .iter()
            .enumerate()
            .filter(|&(i, &d)| d != NONE && i >= 16 || i == ROOT_REC)
            .map(|(i, &d)| (i as u32, if i == ROOT_REC { ROOT } else { d }))
            .collect();
        drop(node);
        if !lost.is_empty() {
            let o = b.push(ROOT, "$Orphans", 0, 0, 0, DIR);
            for i in lost {
                b.node_mut(i).parent = o
            }
        }
        for (first, k) in links {
            let best = (first..first + k)
                .min_by_key(|&i| {
                    let (mut p, mut v) = (b.node_mut(i).parent, vec![]);
                    while p != ROOT {
                        let x = b.node_mut(p);
                        v.push(x.size);
                        p = x.parent
                    }
                    v.iter().rev().fold(0, |r, &h| rank(r, h))
                })
                .unwrap();
            let x = b.node_mut(first);
            let s = (std::mem::take(&mut x.size), std::mem::take(&mut x.alloc));
            let x = b.node_mut(best);
            (x.size, x.alloc) = s;
        }
        for i in 0..b.len() as Id {
            let x = b.node_mut(i);
            if x.is_dir() {
                x.size = 0
            }
        }
        let mut t = b.finish(root);
        t.dirs = dirs;
        t.dirs.retain(|d| t.nodes[d.1 as usize].flags & px_core::LINK == 0);
        t.dirs.shrink_to_fit();
        t
    }
}
