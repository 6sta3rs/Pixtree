//! Wiersze drzewa i nakładka planu: co skąd znika i co gdzie przybywa, zanim cokolwiek ruszy na dysku.
use px_core::{norm, Id, Tree, ROOT};
use px_plan::{Kind, Plan};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RKey {
    Real(Id),
    /// folder, którego jeszcze nie ma: nowy albo miejsce po przeniesieniu (skrót ścieżki)
    Virt(u64),
    /// zawartość przenoszonego folderu pokazana w miejscu docelowym (dysk, węzeł źródła)
    Ghost(u8, Id),
}
/// (dysk, na którym widać wiersz; węzeł)
pub type Key = (u8, RKey);
pub type Trees = Vec<Option<Arc<Tree>>>;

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
pub fn hash(path: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    norm(path).hash(&mut h);
    h.finish()
}
/// Dysk (albo dodany folder), w którym leży ścieżka; najdłuższy pasujący korzeń wygrywa.
pub fn disk_of(roots: &[String], path: &str) -> Option<usize> {
    (0..roots.len()).filter(|&i| px_core::inside(path, &roots[i])).max_by_key(|&i| roots[i].len())
}

impl Overlay {
    pub fn build(plan: &Plan, roots: &[String], trees: &Trees) -> Overlay {
        let mut o = Overlay { sum: vec![Sum::default(); roots.len()], ..Default::default() };
        for (i, op) in plan.ops.iter().enumerate() {
            if op.kind == Kind::NewDir {
                continue;
            }
            if let Some(d) = disk_of(roots, &op.src) {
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
                Kind::Move | Kind::Copy => {
                    (&op.dst, disk_of(roots, &op.src).and_then(|d| Some((d as u8, trees[d].as_ref()?.find(&op.src)?))))
                }
                _ => continue,
            };
            let Some(d) = disk_of(roots, path) else { continue };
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

#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Sort {
    #[default]
    Size,
    Name,
    Files,
}
#[derive(Clone, Debug)]
pub struct Row {
    pub key: Key,
    pub depth: u16,
    /// które poziomy wyżej mają jeszcze rodzeństwo (pionowe linie)
    pub mask: u128,
    pub last: bool,
    pub open: bool,
    pub exp: bool,
    /// >0: zwinięte "pozostałe mniejsze" w folderze `key`
    pub more: u32,
    pub frac: f32,
    pub size: u64,
    pub files: u64,
}
pub struct Cx<'a> {
    pub trees: &'a Trees,
    pub ov: &'a Overlay,
    pub plan: &'a Plan,
}
#[derive(Default)]
pub struct Hits {
    pub ids: HashSet<(u8, Id)>,
    pub up: HashSet<(u8, Id)>,
    pub list: Vec<(u8, Id)>,
    pub prot: HashMap<(u8, Id), String>,
    pub size: u64,
    /// foldery do rozwinięcia, od tych z największymi trafieniami; suma chronionych; ile niechronionych na dysku
    pub show: Vec<(u8, Id)>,
    pub prot_size: u64,
    pub free: HashMap<u8, usize>,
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

pub struct Spec<'a> {
    pub open: &'a HashSet<Key>,
    pub full: &'a HashSet<Key>,
    pub sort: Sort,
    pub asc: bool,
    pub after: bool,
    /// bez miejsc, których jeszcze nie ma
    pub now: bool,
    pub hits: Option<&'a Hits>,
}
pub fn flatten(cx: &Cx, roots: &[Key], s: &Spec) -> Vec<Row> {
    let mut out = vec![];
    for &r in roots {
        if cx.trees.get(r.0 as usize).is_none_or(|t| t.is_none()) || !cx.exists(r) {
            continue;
        }
        let (size, files) = cx.size(r, s.after);
        let open = s.open.contains(&r);
        out.push(Row {
            key: r,
            depth: 0,
            mask: 0,
            last: true,
            open,
            exp: cx.has_kids(r),
            more: 0,
            frac: 1.0,
            size,
            files,
        });
        if open {
            descend(cx, r, 1, 0, size, s, &mut out)
        }
    }
    out
}
fn descend(cx: &Cx, p: Key, depth: u16, mask: u128, total: u64, s: &Spec, out: &mut Vec<Row>) {
    if depth > 120 {
        return;
    }
    let mut v: Vec<(RKey, u64, u64)> = cx
        .kids(p, s.after)
        .into_iter()
        .filter(|k| !s.now || !matches!(k, RKey::Virt(_)))
        .map(|k| {
            let (a, b) = cx.size((p.0, k), s.after);
            (k, a, b)
        })
        .collect();
    match s.sort {
        Sort::Size => v.sort_by_key(|x| std::cmp::Reverse(x.1)),
        Sort::Files => v.sort_by_key(|x| std::cmp::Reverse(x.2)),
        Sort::Name => v.sort_by_cached_key(|x| (!cx.is_dir((p.0, x.0)), cx.name((p.0, x.0)).to_lowercase())),
    }
    if s.asc {
        v.reverse()
    }
    // drobnica (poniżej 0,5 % folderu) zwija się w jeden wiersz, dopóki ktoś go nie kliknie
    let (mut rest, mut rs, mut rf) = (0u32, 0, 0);
    if s.sort == Sort::Size && !s.asc && !s.full.contains(&p) && v.len() > 14 {
        let lim = total / 200;
        let mut i = 0;
        v.retain(|x| {
            i += 1;
            let hit =
                s.hits.is_some_and(|h| cx.real((p.0, x.0)).is_some_and(|r| h.ids.contains(&r) || h.up.contains(&r)));
            let marked = matches!(x.0, RKey::Virt(_))
                || cx.real((p.0, x.0)).is_some_and(|r| cx.ov.mark.contains_key(&r) || cx.ov.part.contains_key(&r));
            let keep = i <= 12 || x.1 >= lim.max(1) && i <= 400 || hit || marked;
            if !keep {
                rest += 1;
                rs += x.1;
                rf += x.2
            }
            keep
        });
    }
    let n = v.len();
    let pct = |x: u64| if total == 0 { 0.0 } else { x as f32 / total as f32 };
    for (i, (k, size, files)) in v.into_iter().enumerate() {
        let key = (p.0, k);
        let last = i + 1 == n && rest == 0;
        let open = s.open.contains(&key);
        out.push(Row { key, depth, mask, last, open, exp: cx.has_kids(key), more: 0, frac: pct(size), size, files });
        if open {
            descend(cx, key, depth + 1, if last { mask } else { mask | 1 << depth }, size, s, out)
        }
    }
    if rest > 0 {
        out.push(Row {
            key: p,
            depth,
            mask,
            last: true,
            open: false,
            exp: false,
            more: rest,
            frac: pct(rs),
            size: rs,
            files: rf,
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use px_core::{Builder, DIR};
    use px_plan::Op;
    pub fn two() -> (Vec<String>, Trees) {
        let mut b = Builder::new(8);
        let a = b.push(ROOT, "A", 0, 0, 0, DIR);
        let p = b.push(a, "proj", 0, 0, 0, DIR);
        b.push(p, "film.mp4", 100, 100, 0, 0);
        let nm = b.push(p, "node_modules", 0, 0, 0, DIR);
        b.push(nm, "x.js", 40, 40, 0, 0);
        b.push(a, "inne", 7, 7, 0, 0);
        let c = b.finish("C:\\");
        let mut b = Builder::new(4);
        let v = b.push(ROOT, "Dane", 0, 0, 0, DIR);
        b.push(v, "stare", 10, 10, 0, 0);
        (vec!["C:\\".into(), "D:\\".into()], vec![Some(Arc::new(c)), Some(Arc::new(b.finish("D:\\")))])
    }
    pub fn op(kind: Kind, src: &str, dst: &str) -> Op {
        Op { kind, src: src.into(), dst: dst.into(), task: String::new() }
    }
    #[test]
    fn overlay_moves_sizes_between_disks() {
        let (roots, trees) = two();
        let plan = Plan {
            ops: vec![
                op(Kind::Move, "C:\\A\\proj", "D:\\dane\\Nowy\\proj"),
                op(Kind::Delete, "C:\\A\\proj\\node_modules", ""),
                op(Kind::NewDir, "D:\\Pusty", ""),
            ],
            tasks: vec![],
        };
        let ov = Overlay::build(&plan, &roots, &trees);
        let cx = Cx { trees: &trees, ov: &ov, plan: &plan };
        assert_eq!(ov.sum, [Sum { out: 100, del: 40, inn: 0 }, Sum { out: 0, del: 0, inn: 100 }]);
        assert_eq!(ov.part[&(0, ROOT)], Part { mv: 100, rm: 40, files: 2 });
        assert_eq!(ov.free_after(0, 1000), (1100, 1140));
        assert_eq!(ov.free_after(1, 1000).0, 900);
        assert_eq!(cx.size((1, RKey::Real(ROOT)), false).0, 110);
        assert_eq!(cx.size((0, RKey::Real(ROOT)), true).0, 7);
        let p = cx.at("D:\\Dane\\Nowy\\proj").unwrap();
        assert_eq!(cx.size(p, false), (100, 1));
        assert_eq!(cx.kids(p, false).len(), 1, "usuwane node_modules nie jedzie na D:");
        let film = trees[0].as_ref().unwrap().find("C:\\A\\proj\\film.mp4").unwrap();
        assert_eq!(cx.path((1, RKey::Ghost(0, film))), "D:\\dane\\Nowy\\proj\\film.mp4");
        assert_eq!(cx.parent((1, RKey::Ghost(0, film))), Some(p));
        assert_eq!(cx.parent(cx.parent(p).unwrap()), cx.at("D:\\Dane"));
        let mut open = HashSet::new();
        open.insert((1, RKey::Real(ROOT)));
        open.insert(cx.at("D:\\Dane").unwrap());
        open.insert(cx.parent(p).unwrap());
        let rows = flatten(
            &cx,
            &[(1, RKey::Real(ROOT))],
            &Spec {
                open: &open,
                full: &HashSet::new(),
                sort: Sort::Size,
                asc: false,
                now: false,
                after: false,
                hits: None,
            },
        );
        let names: Vec<_> = rows.iter().map(|r| cx.name(r.key)).collect();
        assert_eq!(names, ["D:", "Dane", "Nowy", "proj", "stare", "Pusty"]);
        assert_eq!(rows.iter().map(|r| r.depth).collect::<Vec<_>>(), [0, 1, 2, 3, 2, 1]);
        assert_eq!(rows[3].mask, 1 << 1 | 1 << 2);
    }
}
