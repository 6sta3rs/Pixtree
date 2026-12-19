//! Drzewo w płaskich tablicach: 3 mln plików mieści się w ok. 250 MB, a dzieci każdego folderu leżą obok siebie.
pub type Id = u32;
pub const ROOT: Id = 0;

pub const DIR: u16 = 1;
pub const DENIED: u16 = 2; // brak dostępu, rozmiar nieznany
pub const LINK: u16 = 4; // junction / symlink: widoczny, ale nie wchodzimy
pub const CLOUD: u16 = 8; // plik tylko w chmurze
pub const GONE: u16 = 16; // usunięty po skanie

#[derive(Clone, Copy, Debug, Default)]
pub struct Node {
    name_off: u32,
    name_len: u16,
    pub flags: u16,
    pub parent: Id,
    /// liczba plików w środku (plik = 1)
    pub files: u32,
    kids_off: u32,
    kids_len: u32,
    /// sekundy od 1970, 0 = nieznane
    pub mtime: u32,
    /// rozmiar logiczny; dla folderu suma
    pub size: u64,
    /// miejsce zajęte na dysku; dla folderu suma
    pub alloc: u64,
}
impl Node {
    pub fn is_dir(&self) -> bool {
        self.flags & DIR != 0
    }
    pub fn is_gone(&self) -> bool {
        self.flags & GONE != 0
    }
    pub fn has_kids(&self) -> bool {
        self.kids_len > 0
    }
}

#[derive(Default)]
/// Składanie drzewa w dowolnej kolejności (rodzic może przyjść po dziecku), na końcu `finish`.
pub struct Builder {
    nodes: Vec<Node>,
    names: Vec<u8>,
    map: Vec<Id>,
}
impl Builder {
    /// `root`: "C:\\" albo "D:\\Folder"
    pub fn new(cap: usize) -> Self {
        let mut b = Builder { nodes: Vec::with_capacity(cap + 1), names: Vec::with_capacity(cap * 40), map: vec![] };
        b.push(ROOT, "", 0, 0, 0, DIR);
        b
    }
    pub fn push(&mut self, parent: Id, name: &str, size: u64, alloc: u64, mtime: u32, flags: u16) -> Id {
        let id = self.nodes.len() as Id;
        let name = if name.len() > u16::MAX as usize { "?" } else { name };
        let off = self.names.len();
        assert!(off + name.len() < u32::MAX as usize && id < u32::MAX, "za dużo plików");
        self.names.extend_from_slice(name.as_bytes());
        self.nodes.push(Node {
            name_off: off as u32,
            name_len: name.len() as u16,
            flags,
            parent,
            files: (flags & DIR == 0) as u32,
            size,
            alloc,
            mtime,
            ..Default::default()
        });
        id
    }
    pub fn set_parent(&mut self, id: Id, parent: Id) {
        self.nodes[id as usize].parent = parent
    }
    pub fn node_mut(&mut self, id: Id) -> &mut Node {
        &mut self.nodes[id as usize]
    }
    fn seen(&self, old: Id) -> Id {
        self.map[old as usize]
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.len() <= 1
    }

    pub fn finish(self, root: &str) -> Tree {
        let mut lap = std::time::Instant::now();
        let Builder { mut nodes, names, .. } = self;
        let n = nodes.len();
        for x in nodes.iter_mut() {
            if x.parent as usize >= n {
                x.parent = ROOT
            }
        }
        for i in 1..n {
            let p = nodes[i].parent as usize;
            nodes[p].kids_len += 1
        }
        let mut off = 0;
        for x in nodes.iter_mut() {
            x.kids_off = off;
            off += x.kids_len;
            x.kids_len = 0
        }
        let mut kids = vec![0; off as usize];
        for i in 1..n {
            let p = nodes[i].parent as usize;
            kids[(nodes[p].kids_off + nodes[p].kids_len) as usize] = i as Id;
            nodes[p].kids_len += 1;
        }
        crate::lap(&mut lap, "finish: dzieci");
        // kolejność od korzenia; węzły w pętli (uszkodzone dane) nie są osiągalne i nie wejdą do sumy
        let up = |nodes: &mut Vec<Node>, i: usize| {
            let x = nodes[i];
            let p = &mut nodes[x.parent as usize];
            p.size += x.size;
            p.alloc += x.alloc;
            p.files += x.files
        };
        if (1..n).all(|i| (nodes[i].parent as usize) < i) {
            // rodzic zawsze przed dzieckiem (zwykły skan, zapisany skan): pętli nie ma, wystarczy przejść od końca
            for i in (1..n).rev() {
                up(&mut nodes, i)
            }
        } else {
            let mut order = Vec::with_capacity(n);
            order.push(ROOT);
            let mut i = 0;
            while i < order.len() {
                let x = nodes[order[i] as usize];
                order.extend(
                    kids[x.kids_off as usize..(x.kids_off + x.kids_len) as usize].iter().filter(|&&k| k != ROOT),
                );
                i += 1;
            }
            for &i in order.iter().skip(1).rev() {
                up(&mut nodes, i as usize)
            }
        }
        crate::lap(&mut lap, "finish: sumy");
        let mut t = Tree {
            root: root.to_string(),
            nodes,
            names,
            kids,
            denied: vec![],
            secs: 0.0,
            fast: false,
            scanned_at: 0,
            journal: (0, 0),
            serial: 0,
            dirs: vec![],
        };
        for i in 0..n as Id {
            t.sort_kids(i)
        }
        crate::lap(&mut lap, "finish: sortowanie");
        t
    }
}

#[derive(Clone, Default)]
pub struct Tree {
    pub root: String,
    pub nodes: Vec<Node>,
    names: Vec<u8>,
    kids: Vec<Id>,
    /// ścieżki bez dostępu
    pub denied: Vec<String>,
    pub secs: f32,
    pub fast: bool,
    /// sekundy od 1970
    pub scanned_at: u64,
    /// dziennik zmian NTFS w chwili skanu: (numer dziennika, następny wpis); zera = odświeżyć się nie da
    pub journal: (u64, i64),
    /// numer seryjny woluminu, żeby skan jednego pendrive'a nie udawał drugiego pod tą samą literą
    pub serial: u32,
    /// foldery po numerze rekordu NTFS, posortowane
    pub dirs: Vec<(u32, Id)>,
}
impl Tree {
    pub fn get(&self, id: Id) -> &Node {
        &self.nodes[id as usize]
    }
    pub fn name(&self, id: Id) -> &str {
        if id == ROOT {
            return self.root.trim_end_matches('\\');
        }
        let n = self.get(id);
        std::str::from_utf8(&self.names[n.name_off as usize..][..n.name_len as usize]).unwrap_or("?")
    }
    /// Dzieci od największego, z usuniętymi włącznie (sprawdź `is_gone`).
    pub fn kids(&self, id: Id) -> &[Id] {
        let n = self.get(id);
        &self.kids[n.kids_off as usize..][..n.kids_len as usize]
    }
    fn sort_kids(&mut self, id: Id) {
        let n = self.nodes[id as usize];
        if n.kids_len < 2 {
            return;
        }
        let nodes = &self.nodes;
        self.kids[n.kids_off as usize..][..n.kids_len as usize]
            .sort_unstable_by(|a, b| nodes[*b as usize].size.cmp(&nodes[*a as usize].size).then(a.cmp(b)));
    }
    pub fn path(&self, id: Id) -> String {
        let mut v = vec![];
        let mut i = id;
        while i != ROOT {
            v.push(self.name(i));
            i = self.get(i).parent
        }
        if v.is_empty() {
            return self.root.clone();
        }
        v.reverse();
        format!("{}\\{}", self.root.trim_end_matches('\\'), v.join("\\"))
    }
    /// Szuka bez wielkości liter; "C:\\Users" -> Some(id)
    pub fn find(&self, path: &str) -> Option<Id> {
        if !crate::inside(path, &self.root) {
            return None;
        }
        let p = path.replace('/', "\\");
        let rest = p.trim_end_matches('\\').get(self.root.trim_end_matches('\\').len()..)?.to_string();
        let mut id = ROOT;
        for c in rest.split('\\').filter(|c| !c.is_empty()) {
            let c = c.to_lowercase();
            id = *self.kids(id).iter().find(|&&k| !self.get(k).is_gone() && self.name(k).to_lowercase() == c)?;
        }
        Some(id)
    }
    /// Łańcuch od korzenia do `id` włącznie.
    pub fn chain(&self, id: Id) -> Vec<Id> {
        let mut v = vec![id];
        let mut i = id;
        while i != ROOT {
            i = self.get(i).parent;
            v.push(i)
        }
        v.reverse();
        v
    }
    /// Odejmuje poddrzewo od sum przodków i oznacza jako usunięte. `restore` cofa.
    pub fn remove(&mut self, id: Id) {
        if id != ROOT && !self.get(id).is_gone() {
            self.shift(id, true)
        }
    }
    pub fn restore(&mut self, id: Id) {
        if id != ROOT && self.get(id).is_gone() {
            self.shift(id, false)
        }
    }
    fn shift(&mut self, id: Id, del: bool) {
        self.nodes[id as usize].flags ^= GONE;
        let x = self.nodes[id as usize];
        let mut p = x.parent;
        loop {
            let q = &mut self.nodes[p as usize];
            if del {
                q.size -= x.size;
                q.alloc -= x.alloc;
                q.files -= x.files
            } else {
                q.size += x.size;
                q.alloc += x.alloc;
                q.files += x.files
            }
            let stop = p == ROOT || q.is_gone();
            let up = q.parent;
            self.sort_kids(p);
            if stop {
                break;
            }
            p = up;
        }
    }
    fn root_rec(&self) -> u32 {
        self.dirs.iter().find(|x| x.1 == ROOT).map_or(u32::MAX, |x| x.0)
    }
    /// Czy węzeł i wszystkie foldery nad nim nadal istnieją.
    pub fn alive(&self, mut id: Id) -> bool {
        loop {
            if self.get(id).is_gone() {
                return false;
            }
            if id == ROOT {
                return true;
            }
            id = self.get(id).parent
        }
    }
    /// Wszystkie żywe węzły poddrzewa (z `id`). Zwrócenie false z `f` pomija wnętrze.
    pub fn walk(&self, id: Id, f: &mut impl FnMut(Id, &Node) -> bool) {
        let mut st = vec![id];
        while let Some(i) = st.pop() {
            let n = self.get(i);
            if n.is_gone() {
                continue;
            }
            if f(i, n) {
                st.extend(self.kids(i).iter().rev())
            }
        }
    }
    /// Nowe drzewo bez usuniętych węzłów, z dołożonymi folderami `dirs` i poddrzewami `add` (cel, skąd, węzeł).
    /// Po wykonaniu planu pokazuje stan dysku bez ponownego skanu.
    pub fn graft(&self, dirs: &[String], add: &[(String, &Tree, Id)]) -> Tree {
        let mut b = Builder::new(self.nodes.len());
        let mut known = std::collections::HashMap::new();
        copy(&mut b, self, ROOT, ROOT);
        let base = self.root.trim_end_matches('\\').len();
        let mut mk = |b: &mut Builder, path: &str| -> Id {
            // folder z odczytanego drzewa odnajdujemy po kolei, nowe pamiętamy w `known`
            let (mut at, mut old, mut full) = (ROOT, Some(ROOT), self.root.trim_end_matches('\\').to_lowercase());
            for c in path.get(base..).unwrap_or("").split('\\').filter(|c| !c.is_empty()) {
                full = format!("{full}\\{}", c.to_lowercase());
                old = old.and_then(|o| {
                    self.kids(o)
                        .iter()
                        .copied()
                        .find(|&k| !self.get(k).is_gone() && self.name(k).to_lowercase() == c.to_lowercase())
                });
                at = *known.entry(full.clone()).or_insert_with(|| match old {
                    Some(o) => b.seen(o),
                    None => b.push(at, c, 0, 0, 0, DIR),
                });
            }
            at
        };
        for d in dirs {
            mk(&mut b, d);
        }
        for (dst, t, id) in add {
            let dst = dst.trim_end_matches('\\');
            let (dir, name) = dst.rsplit_once('\\').unwrap_or(("", dst));
            let n = *t.get(*id);
            if n.is_dir() {
                let at = mk(&mut b, dst);
                copy(&mut b, t, *id, at);
            } else {
                let at = mk(&mut b, dir);
                b.push(at, name, n.size, n.alloc, n.mtime, n.flags & !GONE);
            }
        }
        let map = std::mem::take(&mut b.map);
        let mut t = b.finish(&self.root);
        t.dirs = self
            .dirs
            .iter()
            .map(|&(r, i)| (r, map[i as usize]))
            .filter(|x| x.1 != ROOT || x.0 == self.root_rec())
            .collect();
        (t.journal, t.serial) = (self.journal, self.serial);
        (t.denied, t.secs, t.fast, t.scanned_at) = (self.denied.clone(), self.secs, self.fast, self.scanned_at);
        t
    }
}
/// Zawartość `from` trafia do `to`. Pierwsze kopiowanie (całe drzewo) zapamiętuje stary numer -> nowy.
fn copy(b: &mut Builder, t: &Tree, from: Id, to: Id) {
    let first = b.map.is_empty();
    if first {
        b.map = vec![ROOT; t.nodes.len()]
    }
    let mut st = vec![(from, to)];
    while let Some((o, n)) = st.pop() {
        for &k in t.kids(o) {
            let x = t.get(k);
            if x.is_gone() {
                continue;
            }
            let d = x.is_dir();
            let id = b.push(n, t.name(k), if d { 0 } else { x.size }, if d { 0 } else { x.alloc }, x.mtime, x.flags);
            if first {
                b.map[k as usize] = id
            }
            if d {
                st.push((k, id))
            }
        }
    }
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn graft_adds_moved_folder() {
        let (mut c, a, _) = sample();
        let d = sample().0;
        let mut g = d.graft(
            &["C:\\A\\Pusty".into()],
            &[("C:\\a\\nowy\\A2".into(), &c, a), ("C:\\x2".into(), &c, c.find("C:\\x").unwrap())],
        );
        assert_eq!((g.get(ROOT).size, g.get(ROOT).files), (112 + 107 + 5, 6));
        assert!(g.find("C:\\A\\nowy\\A2\\Sub\\duży.bin").is_some() && g.find("C:\\A\\Pusty").is_some());
        assert_eq!(g.get(g.find("C:\\A").unwrap()).size, 214);
        c.remove(a);
        g = c.graft(&[], &[]);
        assert_eq!(g.get(ROOT).size, 5);
    }
    fn sample() -> (Tree, Id, Id) {
        let mut b = Builder::new(8);
        let f = b.push(99, "duży.bin", 100, 128, 1, 0); // rodzic ustawiony później
        let a = b.push(ROOT, "A", 0, 0, 0, DIR);
        let s = b.push(a, "Sub", 0, 0, 0, DIR);
        b.set_parent(f, s);
        b.push(a, "mały", 7, 8, 1, 0);
        b.push(ROOT, "x", 5, 8, 1, 0);
        (b.finish("C:\\"), a, f)
    }
    #[test]
    fn sums_paths_remove() {
        let (mut t, a, f) = sample();
        assert_eq!((t.get(ROOT).size, t.get(ROOT).files, t.get(a).size), (112, 3, 107));
        assert_eq!(t.path(f), "C:\\A\\Sub\\duży.bin");
        assert_eq!(t.find("c:/a/SUB/DUŻY.bin"), Some(f));
        assert_eq!(t.find("C:\\"), Some(ROOT));
        assert_eq!(t.kids(ROOT)[0], a);
        t.remove(f);
        assert_eq!((t.get(ROOT).size, t.get(a).files), (12, 1));
        assert_eq!(t.find("C:\\A\\Sub\\duży.bin"), None);
        t.remove(a);
        assert_eq!(t.get(ROOT).size, 5);
        t.restore(a);
        t.restore(f);
        assert_eq!((t.get(ROOT).size, t.get(ROOT).files), (112, 3));
    }
    #[test]
    fn loop_in_data_does_not_hang() {
        let mut b = Builder::new(2);
        let x = b.push(2, "x", 1, 1, 0, DIR);
        b.push(x, "y", 1, 1, 0, DIR);
        assert_eq!(b.finish("C:\\").get(ROOT).size, 0);
    }
}
