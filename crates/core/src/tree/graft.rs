//! Drzewo po wykonaniu planu: bez usuniętych, z dołożonymi folderami i poddrzewami.
use super::{tick, Builder, Id, Tree, DIR, GONE, ROOT};

impl Tree {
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
        (t.journal, t.serial, t.order) = (self.journal, self.serial, (self.order.0, tick()));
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
                b.node_mut(id).rec = x.rec; // drzewo z innego dysku ma inne numery
                b.map[k as usize] = id
            }
            if d {
                st.push((k, id))
            }
        }
    }
}
