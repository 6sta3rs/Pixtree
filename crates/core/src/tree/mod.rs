//! Drzewo w płaskich tablicach: 3 mln plików mieści się w ok. 250 MB, a dzieci każdego folderu leżą obok siebie.
mod builder;
mod graft;
#[cfg(test)]
mod tests;
pub use builder::Builder;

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
    /// plik na NTFS: numer rekordu, wspólny dla wszystkich nazw (twardych linków); 0 = nieznany
    pub rec: u32,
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
    /// (który skan, która zmiana w nim) w tym procesie: po tym `save` poznaje starsze drzewo
    pub(crate) order: (u64, u64),
}
/// Kolejny numer zmiany. Zegar się nie nadaje, bo Windows może go cofnąć.
fn tick() -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}
impl Tree {
    /// Drzewo pokazuje stan dysku z tej chwili: jest nowsze od każdego wcześniejszego skanu, także zmienionego później.
    pub fn stamp(&mut self) {
        self.scanned_at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        self.order = (tick(), 0);
    }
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
        self.order.1 = tick();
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
}
