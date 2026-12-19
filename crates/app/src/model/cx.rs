//! Pytania o wiersz: rozmiar, nazwa, ścieżka, rodzic i dzieci, z uwzględnieniem planu.
use crate::model::*;
use px_core::{Id, Tree, ROOT};
use px_plan::{Kind, Plan};

pub struct Cx<'a> {
    pub trees: &'a Trees,
    pub ov: &'a Overlay,
    pub plan: &'a Plan,
}
impl<'a> Cx<'a> {
    pub fn tree(&self, d: u8) -> &'a Tree {
        self.trees[d as usize].as_ref().expect("wiersz bez drzewa")
    }
    /// Prawdziwy węzeł stojący za wierszem.
    pub fn real(&self, k: Key) -> Option<(u8, Id)> {
        match k.1 {
            RKey::Real(i) => Some((k.0, i)),
            RKey::Ghost(d, i) => Some((d, i)),
            RKey::Virt(h) => self.ov.virt.get(&h)?.src,
        }
    }
    pub fn size(&self, k: Key, after: bool) -> (u64, u64) {
        match k.1 {
            RKey::Virt(h) => self.ov.virt.get(&h).map(|v| (v.size, v.files)).unwrap_or_default(),
            RKey::Real(i) | RKey::Ghost(_, i) => {
                let d = if let RKey::Ghost(d, _) = k.1 { d } else { k.0 };
                let n = self.tree(d).get(i);
                let (mut s, mut f) = (n.size, n.files as u64);
                if after || matches!(k.1, RKey::Ghost(..)) {
                    let p = self.ov.part.get(&(d, i)).copied().unwrap_or_default();
                    s = s.saturating_sub(p.mv + p.rm);
                    f = f.saturating_sub(p.files);
                }
                if let RKey::Real(_) = k.1 {
                    let e = self.ov.extra.get(&(d, i)).copied().unwrap_or_default();
                    s += e.0;
                    f += e.1
                }
                (s, f)
            }
        }
    }
    pub fn is_dir(&self, k: Key) -> bool {
        self.real(k).map_or(true, |(d, i)| self.tree(d).get(i).is_dir())
    }
    pub fn has_kids(&self, k: Key) -> bool {
        let r = self.real(k).is_some_and(|(d, i)| self.tree(d).get(i).has_kids());
        r || match k.1 {
            RKey::Virt(h) => self.ov.virt.get(&h).is_some_and(|v| !v.kids.is_empty()),
            RKey::Real(i) => self.ov.kids.contains_key(&(k.0, i)),
            _ => false,
        }
    }
    pub fn name(&self, k: Key) -> String {
        match k.1 {
            RKey::Virt(h) => self.ov.virt.get(&h).map(|v| v.name.clone()).unwrap_or_default(),
            _ => {
                let (d, i) = self.real(k).unwrap();
                self.tree(d).name(i).to_string()
            }
        }
    }
    pub fn exists(&self, k: Key) -> bool {
        match k.1 {
            RKey::Virt(h) => self.ov.virt.contains_key(&h),
            _ => {
                let (d, i) = self.real(k).unwrap();
                let Some(t) = self
                    .trees
                    .get(d as usize)
                    .and_then(|t| t.as_ref())
                    .filter(|t| (i as usize) < t.nodes.len() && !t.get(i).is_gone())
                else {
                    return false;
                };
                // duch istnieje tylko wewnątrz czegoś, co plan gdzieś przenosi
                let RKey::Ghost(..) = k.1 else { return true };
                let mut p = i;
                loop {
                    if self.ov.place.contains_key(&(d, p)) {
                        return true;
                    }
                    if p == ROOT {
                        return false;
                    }
                    p = t.get(p).parent
                }
            }
        }
    }
    /// Ścieżka wiersza; dla miejsc z planu ścieżka docelowa.
    pub fn path(&self, k: Key) -> String {
        match k.1 {
            RKey::Real(i) => self.tree(k.0).path(i),
            RKey::Virt(h) => self.ov.virt.get(&h).map(|v| v.path.clone()).unwrap_or_default(),
            RKey::Ghost(d, i) => self.planned(d, i).unwrap_or_else(|| self.tree(d).path(i)),
        }
    }
    /// Dokąd trafi węzeł po planie (uwzględnia przodków).
    pub fn planned(&self, d: u8, id: Id) -> Option<String> {
        let t = self.tree(d);
        let (i, a) = self.ov.op_of(t, d, id)?;
        let op = &self.plan.ops[i];
        if !matches!(op.kind, Kind::Move | Kind::Copy) {
            return None;
        }
        let (full, base) = (t.path(id), t.path(a));
        Some(op.dst.trim_end_matches('\\').to_string() + &full[base.len()..])
    }
    pub fn parent(&self, k: Key) -> Option<Key> {
        match k.1 {
            RKey::Real(ROOT) => None,
            RKey::Real(i) => Some((k.0, RKey::Real(self.tree(k.0).get(i).parent))),
            RKey::Ghost(_, ROOT) => None,
            RKey::Ghost(d, i) => {
                let p = self.tree(d).get(i).parent;
                Some((k.0, self.ov.place.get(&(d, p)).map_or(RKey::Ghost(d, p), |h| RKey::Virt(*h))))
            }
            RKey::Virt(h) => {
                let v = self.ov.virt.get(&h)?;
                self.at(v.path.rsplit_once('\\')?.0)
            }
        }
    }
    /// Wiersz o podanej ścieżce: prawdziwy albo z planu.
    pub fn at(&self, path: &str) -> Option<Key> {
        let h = hash(path);
        if let Some(v) = self.ov.virt.get(&h) {
            return Some((v.disk, RKey::Virt(h)));
        }
        (0..self.trees.len())
            .filter_map(|d| Some((d, self.trees[d].as_ref()?)))
            .filter(|(_, t)| px_core::inside(path, &t.root))
            .max_by_key(|(_, t)| t.root.len())
            .and_then(|(d, t)| Some((d as u8, RKey::Real(t.find(path)?))))
    }
    pub fn kids(&self, k: Key, after: bool) -> Vec<RKey> {
        let mut v: Vec<RKey> = vec![];
        if let Some((d, i)) = self.real(k) {
            let t = self.tree(d);
            let ghost = !matches!(k.1, RKey::Real(_));
            let hide = (ghost || after) && !self.ov.mark.is_empty();
            v.extend(
                t.kids(i)
                    .iter()
                    .filter(|&&c| {
                        !t.get(c).is_gone()
                            && !(hide
                                && self
                                    .ov
                                    .mark
                                    .get(&(d, c))
                                    .is_some_and(|&o| matches!(self.plan.ops[o].kind, Kind::Move | Kind::Delete)))
                    })
                    .map(|&c| if ghost { RKey::Ghost(d, c) } else { RKey::Real(c) }),
            );
        }
        match k.1 {
            RKey::Virt(h) => {
                if let Some(x) = self.ov.virt.get(&h) {
                    v.extend(x.kids.iter().map(|h| RKey::Virt(*h)))
                }
            }
            RKey::Real(i) => {
                if let Some(x) = self.ov.kids.get(&(k.0, i)) {
                    v.extend(x.iter().map(|h| RKey::Virt(*h)))
                }
            }
            _ => {}
        }
        v
    }
}
