//! Biblioteka planów: wiele planów z nazwą i kolorem flagi.
//! Otwarty plan zawsze leży w plan.filemap (czytają go agenci), jego kopia w plany\<id>.filemap.
use px_core::inside;
use px_plan::{Kind, Plan};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub color: u8,
    /// ostatnia zmiana, sekundy od 1970
    pub when: u64,
    #[serde(skip)]
    pub ops: usize,
    /// np. "C: → D:"
    #[serde(skip)]
    pub route: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub active: Option<String>,
    pub list: Vec<Entry>,
}

fn index() -> PathBuf {
    px_core::data_dir().join("plany.json")
}
pub fn file(id: &str) -> PathBuf {
    px_core::data_dir().join("plany").join(format!("{id}.filemap"))
}

impl Library {
    pub fn load() -> Self {
        std::fs::read(index()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) -> Result<(), String> {
        let _ = std::fs::create_dir_all(px_core::data_dir().join("plany"));
        let j = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(index(), j).map_err(|e| e.to_string())
    }
    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.list.iter().find(|e| e.id == id)
    }
    pub fn get_mut(&mut self, id: &str) -> Option<&mut Entry> {
        self.list.iter_mut().find(|e| e.id == id)
    }
    pub fn current(&self) -> Option<&Entry> {
        self.active.as_deref().and_then(|a| self.get(a))
    }
    /// Nowy wpis z kolejnym kolorem flagi; zwraca jego id.
    pub fn add(&mut self, name: &str, now: u64) -> String {
        let mut id = format!("p{now}");
        while self.get(&id).is_some() {
            id.push('x')
        }
        let color = (0..8u8).find(|c| !self.list.iter().any(|e| e.color == *c)).unwrap_or(self.list.len() as u8 % 8);
        self.list.insert(0, Entry { id: id.clone(), name: name.into(), color, when: now, ..Default::default() });
        id
    }
    /// Liczba zmian i dyski z pliku każdego planu (do kart w okienku).
    pub fn refresh(&mut self) {
        for e in &mut self.list {
            let p = Plan::load(&file(&e.id)).unwrap_or_default();
            e.ops = p.ops.len();
            e.route = route(&p)
        }
    }
}
/// "C: → D:", "C: → D:, E:" albo "C:" gdy plan nic nie przenosi na inny dysk.
pub fn route(p: &Plan) -> String {
    let drive = |s: &str| s.get(..2).unwrap_or("").to_uppercase();
    let mut from: Vec<String> = vec![];
    let mut to: Vec<String> = vec![];
    for o in &p.ops {
        let a = drive(&o.src);
        if !from.contains(&a) {
            from.push(a.clone())
        }
        let b = drive(&o.dst);
        if !o.dst.is_empty() && b != a && !to.contains(&b) {
            to.push(b)
        }
    }
    let f = from.join(", ");
    if to.is_empty() {
        f
    } else {
        format!("{f} → {}", to.join(", "))
    }
}
/// Numery operacji, których źródła już nie ma na dysku, a nie powstaje ono wcześniej w tym samym planie.
pub fn missing(p: &Plan, exists: impl Fn(&str) -> bool) -> Vec<usize> {
    let mut made: Vec<&str> = vec![];
    let mut out = vec![];
    for (i, o) in p.ops.iter().enumerate() {
        if o.kind == Kind::NewDir {
            made.push(&o.src);
            continue;
        }
        if !exists(&o.src) && !made.iter().any(|m| inside(&o.src, m)) {
            out.push(i)
        }
        if !o.dst.is_empty() {
            made.push(&o.dst)
        }
    }
    out
}
/// Nazwa planu z nazwy pliku: "pixtree-plan-C-na-D.filemap" -> "pixtree-plan-C-na-D".
pub fn name_of(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Plan".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use px_plan::Op;
    fn op(kind: Kind, src: &str, dst: &str) -> Op {
        Op { kind, src: src.into(), dst: dst.into(), task: String::new() }
    }
    #[test]
    fn missing_skips_what_the_plan_makes_itself() {
        let p = Plan {
            ops: vec![
                op(Kind::Move, "C:\\a", "D:\\x\\a"),
                op(Kind::Rename, "D:\\x\\a", "D:\\x\\b"),
                op(Kind::Delete, "C:\\gone", ""),
                op(Kind::NewDir, "D:\\n", ""),
                op(Kind::Move, "D:\\n\\f", "D:\\m"),
            ],
            tasks: vec![],
        };
        assert_eq!(missing(&p, |s| s == "C:\\a"), vec![2]);
        assert_eq!(route(&Plan { ops: p.ops[..1].to_vec(), tasks: vec![] }), "C: → D:");
        assert_eq!(route(&Plan { ops: p.ops[2..3].to_vec(), tasks: vec![] }), "C:");
    }
    #[test]
    fn new_plans_get_different_flags() {
        let mut l = Library::default();
        let a = l.add("A", 1);
        let b = l.add("B", 1);
        assert_ne!(a, b);
        assert_ne!(l.get(&a).unwrap().color, l.get(&b).unwrap().color);
    }
}
