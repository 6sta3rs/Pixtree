//! Nakładka planu: rozmiary i nowe miejsca po wszystkich operacjach.
use crate::model::*;
use px_core::{Id, Tree, ROOT};
use px_plan::{Kind, Plan};
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct VNode {
    pub name: String,
    pub path: String,
    pub disk: u8,
    pub kids: Vec<u64>,
    pub size: u64,
    pub files: u64,
    pub src: Option<(u8, Id)>,
    pub op: Option<usize>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Part {
    pub mv: u64,
    pub rm: u64,
    pub files: u64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sum {
    pub out: u64,
    pub del: u64,
    pub inn: u64,
}
#[derive(Default)]
pub struct Overlay {
    pub virt: HashMap<u64, VNode>,
    pub kids: HashMap<(u8, Id), Vec<u64>>,
    pub extra: HashMap<(u8, Id), (u64, u64)>,
    pub mark: HashMap<(u8, Id), usize>,
    /// ile naprawdę dotyczy operacji, po odjęciu tego, co w środku ma własną operację
    pub net: HashMap<usize, (u64, u64)>,
    pub part: HashMap<(u8, Id), Part>,
    /// źródło -> miejsce docelowe
    pub place: HashMap<(u8, Id), u64>,
    pub sum: Vec<Sum>,
    /// dyski docelowe po kolei; kolejność daje kolor
    pub targets: Vec<u8>,
    /// dysk docelowy każdej operacji
    pub dst: HashMap<usize, u8>,
}
impl Overlay {
    pub fn build(plan: &Plan, roots: &[String], trees: &Trees) -> Overlay {
        let mut o = Overlay { sum: vec![Sum::default(); roots.len()], ..Default::default() };
        for (i, op) in plan.ops.iter().enumerate() {
            if op.kind == Kind::NewDir {
                continue;
            }
            if let Some(d) = disk_of(roots, trees, &op.src) {
                if let Some(id) = trees[d].as_ref().and_then(|t| t.find(&op.src)).filter(|&id| id != ROOT) {
                    o.mark.insert((d as u8, id), i);
                }
            }
        }
        // od najgłębszych: rodzic odejmuje to, co dzieci już zabrały
        let mut marks: Vec<_> = o
            .mark
            .iter()
            .map(|(&(d, id), &i)| (d, id, i, trees[d as usize].as_ref().unwrap().chain(id).len()))
            .collect();
        marks.sort_by_key(|m| std::cmp::Reverse(m.3));
        for &(d, id, i, _) in &marks {
            let t = trees[d as usize].as_ref().unwrap();
            let n = t.get(id);
            let p = o.part.get(&(d, id)).copied().unwrap_or_default();
            let net = (n.size - (p.mv + p.rm).min(n.size), (n.files as u64).saturating_sub(p.files));
            o.net.insert(i, net);
            let k = plan.ops[i].kind;
            if !matches!(k, Kind::Move | Kind::Delete) {
                continue;
            }
            let mut at = id;
            while at != ROOT {
                at = t.get(at).parent;
                let q = o.part.entry((d, at)).or_default();
                if k == Kind::Move {
                    q.mv += net.0
                } else {
                    q.rm += net.0
                }
                q.files += net.1;
            }
            if k == Kind::Delete {
                o.sum[d as usize].del += net.0
            }
        }
        for (i, op) in plan.ops.iter().enumerate() {
            let (path, src) = match op.kind {
                Kind::NewDir => (&op.src, None),
                Kind::Move | Kind::Copy => (
                    &op.dst,
                    disk_of(roots, trees, &op.src).and_then(|d| Some((d as u8, trees[d].as_ref()?.find(&op.src)?))),
                ),
                _ => continue,
            };
            let Some(d) = disk_of(roots, trees, path) else { continue };
            if op.kind != Kind::NewDir {
                o.dst.insert(i, d as u8);
                if !o.targets.contains(&(d as u8)) {
                    o.targets.push(d as u8)
                }
            }
            let (size, files) = o.net.get(&i).copied().unwrap_or_default();
            if let Some((s, _)) = src {
                // przeniesienie w obrębie jednego woluminu nie zmienia wolnego miejsca
                let vol = |d: usize| roots[d].get(..2).map(|v| v.to_lowercase());
                if vol(s as usize) != vol(d) || op.kind == Kind::Copy {
                    o.sum[d].inn += size;
                    if op.kind == Kind::Move {
                        o.sum[s as usize].out += size
                    }
                }
            }
            let Some(t) = &trees[d] else { continue };
            o.insert(d as u8, t, path, size, files, src, i);
        }
        o.targets.sort();
        o
    }
    #[allow(clippy::too_many_arguments)]
    fn insert(&mut self, d: u8, t: &Tree, path: &str, size: u64, files: u64, src: Option<(u8, Id)>, op: usize) {
        let base = t.root.trim_end_matches('\\');
        let rest = path.trim_end_matches('\\').get(base.len()..).unwrap_or("");
        let mut chain = vec![RKey::Real(ROOT)];
        let mut full = base.to_string();
        let comps: Vec<&str> = rest.split('\\').filter(|c| !c.is_empty()).collect();
        for (i, c) in comps.iter().enumerate() {
            full = format!("{full}\\{c}");
            let h = hash(&full);
            let leaf = i + 1 == comps.len() && src.is_some();
            let cur = *chain.last().unwrap();
            if let (RKey::Real(p), false) = (cur, leaf) {
                let lc = c.to_lowercase();
                if let Some(&k) = t.kids(p).iter().find(|&&k| !t.get(k).is_gone() && t.name(k).to_lowercase() == lc) {
                    chain.push(RKey::Real(k));
                    continue;
                }
            }
            if !self.virt.contains_key(&h) {
                self.virt.insert(h, VNode { name: c.to_string(), path: full.clone(), disk: d, ..Default::default() });
                match cur {
                    RKey::Real(p) => self.kids.entry((d, p)).or_default().push(h),
                    RKey::Virt(p) => self.virt.get_mut(&p).unwrap().kids.push(h),
                    _ => {}
                }
            }
            chain.push(RKey::Virt(h));
        }
        if let (Some(&RKey::Virt(h)), Some(s)) = (chain.last(), src) {
            let v = self.virt.get_mut(&h).unwrap();
            (v.src, v.op) = (src, Some(op));
            self.place.insert(s, h);
        } else if let Some(&RKey::Virt(h)) = chain.last() {
            self.virt.get_mut(&h).unwrap().op.get_or_insert(op);
        }
        for k in chain {
            match k {
                RKey::Real(p) => {
                    let e = self.extra.entry((d, p)).or_default();
                    e.0 += size;
                    e.1 += files
                }
                RKey::Virt(h) => {
                    let v = self.virt.get_mut(&h).unwrap();
                    v.size += size;
                    v.files += files
                }
                _ => {}
            }
        }
    }
    /// Najbliższa operacja nad węzłem (on sam albo przodek): (indeks, węzeł z operacją).
    pub fn op_of(&self, t: &Tree, d: u8, id: Id) -> Option<(usize, Id)> {
        if self.mark.is_empty() {
            return None;
        }
        let mut at = id;
        loop {
            if let Some(&i) = self.mark.get(&(d, at)) {
                return Some((i, at));
            }
            if at == ROOT {
                return None;
            }
            at = t.get(at).parent;
        }
    }
    /// Wolne miejsce po planie: (zaraz po wykonaniu z Koszem, po opróżnieniu Kosza).
    pub fn free_after(&self, d: usize, free: u64) -> (u64, u64) {
        let s = self.sum.get(d).copied().unwrap_or_default();
        let a = (free + s.out).saturating_sub(s.inn);
        (a, a + s.del)
    }
}
