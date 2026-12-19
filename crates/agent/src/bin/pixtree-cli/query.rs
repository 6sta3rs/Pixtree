//! Odpowiedzi na pytania o skan, wspólne dla konsoli (`--json`) i MCP.
use px_core::{fmt_size, inside, norm, store, Builder, Id, Tree, DIR, ROOT};
use px_scan::{Mode, Progress};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

/// Wczytane zapisy skanów; plik zmieniony na dysku jest wczytywany ponownie.
#[derive(Default)]
pub struct Store {
    cache: Vec<(PathBuf, (SystemTime, u64), Arc<Tree>)>,
}
/// Pełny dysk to ok. 250 MB pamięci, więc trzymamy tylko ostatnio używane.
const CACHED: usize = 2;

fn stamp(p: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}
impl Store {
    fn load(&mut self, p: &Path) -> Option<Arc<Tree>> {
        let st = stamp(p)?;
        if let Some(i) = self.cache.iter().position(|c| c.0 == p && c.1 == st) {
            let c = self.cache.remove(i);
            self.cache.push(c);
        } else {
            self.cache.retain(|c| c.0 != p);
            if self.cache.len() >= CACHED {
                self.cache.remove(0);
            } // zwolnij przed wczytaniem następnego
            let t = Arc::new(Tree::load(p).ok()?);
            self.cache.push((p.into(), st, t));
        }
        Some(self.cache.last()?.2.clone())
    }
    /// Skan właśnie zapisany w `p`: bez ponownego czytania z dysku.
    pub fn put(&mut self, p: &Path, t: Arc<Tree>) {
        self.cache.retain(|c| c.0 != p);
        if self.cache.len() >= CACHED {
            self.cache.remove(0);
        }
        if let Some(st) = stamp(p) {
            self.cache.push((p.into(), st, t))
        }
    }
    /// Najnowszy zapis, który obejmuje `path`.
    pub fn covering(&mut self, path: &str) -> Option<Arc<Tree>> {
        let mut v: Vec<_> = Path::new(path)
            .ancestors()
            .map(|a| store::snapshot_path(&a.to_string_lossy()))
            .filter_map(|p| Some((stamp(&p)?.0, p)))
            .collect();
        v.sort();
        // nazwa pliku jest skrótem ścieżki, więc prawdziwy korzeń sprawdzamy w środku
        v.iter().rev().find_map(|(_, p)| self.load(p).filter(|t| inside(path, &t.root)))
    }
    pub fn newest(&mut self) -> Option<Arc<Tree>> {
        store::snapshots().iter().find_map(|p| self.load(p))
    }
}

/// Szybki skan tylko dla całego dysku i z uprawnieniami; gdy się nie uda, zwykły.
pub fn scan(root: &str, p: &Progress) -> Result<Tree, String> {
    // zapisany skan + dziennik zmian NTFS: zwykle poniżej paru sekund zamiast pełnego skanu
    if let Some(Ok(t)) = px_scan::load(root).ok().and_then(|t| px_scan::update(&t, p)) {
        return Ok(t);
    }
    if norm(root).len() == 2 && px_scan::is_admin() {
        if let Ok(t) = px_scan::scan(root, Mode::Fast, p) {
            return Ok(t);
        }
        if p.cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(px_core::tr!("przerwano", "cancelled").into());
        }
    }
    px_scan::scan(root, Mode::Normal, p)
}

/// "5 min", "3 h", "2 d": zrozumiałe po polsku i po angielsku.
pub fn age(t: &Tree) -> String {
    match px_agent::now().saturating_sub(t.scanned_at) {
        s @ 0..=59 => format!("{s} s"),
        s @ 60..=3599 => format!("{} min", s / 60),
        s @ 3600..=172799 => format!("{} h", s / 3600),
        s => format!("{} d", s / 86400),
    }
}
pub fn head(t: &Tree) -> Value {
    json!({ "root": t.root, "age": age(t), "scanned_at": t.scanned_at })
}
pub fn row(t: &Tree, id: Id) -> Value {
    let n = t.get(id);
    let mut v = json!({ "path": t.path(id), "dir": n.is_dir(), "bytes": n.size, "size": fmt_size(n.size) });
    if n.is_dir() {
        v["files"] = n.files.into()
    }
    for (f, k) in [(px_core::DENIED, "denied"), (px_core::LINK, "link"), (px_core::CLOUD, "cloud_only")] {
        if n.flags & f != 0 {
            v[k] = true.into()
        }
    }
    v
}
/// Najpierw największe. Nazwy zamiast pełnych ścieżek, bo `path` jest wspólna: odpowiedź jest o połowę krótsza.
/// `total`: limit dla całej odpowiedzi, żeby duża głębokość nie zalała agenta.
pub fn tree(t: &Tree, id: Id, limit: usize, depth: usize, total: usize) -> Value {
    fn kids(t: &Tree, id: Id, limit: usize, depth: usize, left: &mut usize) -> Vec<Value> {
        let live: Vec<Id> = t.kids(id).iter().copied().filter(|&k| !t.get(k).is_gone()).collect();
        let n = live.len().min(limit).min(*left);
        *left -= n; // cały poziom przed wchodzeniem głębiej
        let mut v: Vec<Value> = live[..n]
            .iter()
            .map(|&k| {
                let mut r = row(t, k);
                if let Some(o) = r.as_object_mut() {
                    o.remove("path");
                }
                r["name"] = t.name(k).into();
                if depth > 1 && t.get(k).has_kids() {
                    r["children"] = kids(t, k, limit, depth - 1, left).into()
                }
                r
            })
            .collect();
        if n < live.len() {
            let b: u64 = live[n..].iter().map(|&k| t.get(k).size).sum();
            v.push(json!({ "omitted": live.len() - n, "bytes": b, "size": fmt_size(b) }));
        }
        v
    }
    let mut v = row(t, id);
    v["scan"] = head(t);
    v["children"] = kids(t, id, limit, depth, &mut { total }).into();
    v
}
/// Samo poddrzewo jako osobne drzewo: szukanie w folderze nie zależy od tego, co leży poza nim.
fn subtree(t: &Tree, id: Id) -> Tree {
    let mut b = Builder::new(1024);
    let mut new = std::collections::HashMap::from([(id, ROOT)]);
    t.walk(id, &mut |i, n| {
        if i != id {
            let (s, a) = if n.is_dir() { (0, 0) } else { (n.size, n.alloc) };
            let k = b.push(new[&n.parent], t.name(i), s, a, n.mtime, n.flags);
            if n.flags & DIR != 0 {
                new.insert(i, k);
            }
        }
        true
    });
    let mut r = b.finish(&t.path(id));
    r.scanned_at = t.scanned_at;
    r
}
pub fn find(t: &Tree, within: Id, query: &str, limit: usize) -> Result<Value, String> {
    let sub;
    let s = if within == ROOT {
        t
    } else {
        sub = subtree(t, within);
        &sub
    };
    let v = px_tools::search(s, query)?; // od największych
    let b: u64 = v.iter().map(|&i| s.get(i).size).sum();
    Ok(
        json!({ "scan": head(t), "query": query, "within": t.path(within), "matches": v.len(), "bytes": b, "size": fmt_size(b),
        "shown": v.len().min(limit), "results": v.iter().take(limit).map(|&i| row(s, i)).collect::<Vec<_>>() }),
    )
}
pub fn types(t: &Tree, from: Id, limit: usize) -> Value {
    let v = px_tools::types(t, from);
    json!({ "scan": head(t), "path": t.path(from), "types": v.len(), "results": v.iter().take(limit).map(|r| json!({
        "ext": r.ext, "category": format!("{:?}", r.cat), "bytes": r.size, "size": fmt_size(r.size), "files": r.files })).collect::<Vec<_>>() })
}
pub fn largest(t: &Tree, from: Id, limit: usize) -> Value {
    json!({ "scan": head(t), "path": t.path(from), "results": px_tools::largest(t, from, limit).into_iter().map(|i| row(t, i)).collect::<Vec<_>>() })
}
pub fn drives() -> Value {
    px_scan::drives().iter().map(|d| {
        let used = d.total.saturating_sub(d.free);
        json!({ "root": d.root, "label": d.label, "fs": d.fs, "total_bytes": d.total, "total": fmt_size(d.total), "free_bytes": d.free, "free": fmt_size(d.free),
            "used_percent": if d.total > 0 { (used as f64 * 100.0 / d.total as f64).round() as u64 } else { 0 },
            "model": d.model, "bus": d.bus, "spinning": d.spinning, "removable": d.removable, "network": d.network,
            "last_scan_seconds_ago": stamp(&store::snapshot_path(&d.root)).and_then(|s| Some(s.0.elapsed().ok()?.as_secs())) })
    }).collect()
}
/// Podsumowanie skanu z największymi folderami.
pub fn summary(t: &Tree) -> Value {
    let mut v = tree(t, ROOT, 15, 1, 15);
    v["seconds"] = ((t.secs * 10.0).round() as f64 / 10.0).into();
    v["fast"] = t.fast.into();
    v["denied_folders"] = t.denied.len().into();
    v
}
