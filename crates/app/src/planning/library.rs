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
        let Ok(b) = std::fs::read(index()) else { return Self::default() };
        serde_json::from_slice(&b).unwrap_or_else(|_| {
            // uszkodzona lista zostaje obok do ręcznego odzyskania; pliki planów w plany\ są nietknięte
            let _ = std::fs::copy(index(), index().with_extension("json.bad"));
            Self::default()
        })
    }
    pub fn save(&self) -> Result<(), String> {
        let _ = std::fs::create_dir_all(px_core::data_dir().join("plany"));
        let j = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        // przez plik tymczasowy: przerwany zapis nie zostawia połowy listy
        let tmp = index().with_extension("json.tmp");
        std::fs::write(&tmp, j).and_then(|_| std::fs::rename(&tmp, index())).map_err(|e| e.to_string())
    }
    /// Zapisuje otwarty plan do `main` (plan.filemap) i do jego kopii na liście.
    /// Plan bez wpisu dostaje go (z nazwą `name`) przy pierwszej zmianie.
    pub fn store(&mut self, plan: &Plan, main: &Path, name: &str, now: u64) -> Result<(), String> {
        if self.current().is_none() {
            self.active = (!plan.ops.is_empty()).then(|| self.add(name, now))
        }
        let mut r = plan.save(main);
        if let Some(id) = self.active.clone() {
            r = r.and(plan.save(&file(&id)));
            if let Some(e) = self.get_mut(&id) {
                e.when = now;
                e.ops = plan.ops.len();
                e.route = route(plan)
            }
            r = r.and(self.save())
        }
        r
    }
    /// Plan na start programu. plan.filemap jest ważniejszy (po przerwanym wykonaniu ma już tylko resztę planu);
    /// gdy go brak albo jest uszkodzony, wraca kopia otwartego planu z listy.
    /// Uszkodzony plik zostaje obok jako `.bad`, bo następny zapis go nadpisze; drugi wynik to błąd do pokazania.
    pub fn startup(&self, main: &Path) -> (Plan, Option<String>) {
        let mut bad = None;
        for p in std::iter::once(main.to_path_buf()).chain(self.current().map(|e| file(&e.id))) {
            if !p.exists() {
                continue;
            }
            match Plan::load(&p) {
                Ok(x) => return (x, bad),
                Err(e) => {
                    let _ = std::fs::copy(&p, p.with_extension("filemap.bad"));
                    bad.get_or_insert(e);
                }
            }
        }
        (Plan::default(), bad)
    }
    /// Czy plan.filemap i kopia otwartego planu na liście mają to samo co `plan`.
    pub fn in_sync(&self, plan: &Plan, main: &Path) -> bool {
        let same = |p: &Path| Plan::load(p).ok().as_ref() == Some(plan);
        same(main) && self.current().is_none_or(|e| same(&file(&e.id)))
    }
    /// Usuwa plan z listy razem z jego plikiem. Otwarty plan trzeba najpierw zamknąć.
    pub fn remove(&mut self, id: &str) {
        if self.get(id).is_some() && self.active.as_deref() != Some(id) {
            let _ = std::fs::remove_file(file(id));
            self.list.retain(|e| e.id != id)
        }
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
/// Numery operacji, których źródła nie będzie w chwili wykonania: nie ma go na dysku
/// i nie zrobi go wcześniejsza, wykonalna operacja tego samego planu. Razem z usunięciami, które na nie czekały.
pub fn missing(p: &Plan, exists: impl Fn(&str) -> bool) -> Vec<usize> {
    // (cel, źródło) wcześniejszych operacji; nowy folder nie ma źródła
    let mut made: Vec<(&str, Option<&str>)> = vec![];
    let mut out = vec![];
    for (i, o) in p.ops.iter().enumerate() {
        if o.kind == Kind::NewDir {
            made.push((&o.src, None))
        } else if !there(&o.src, &made, &exists) {
            // jej celu też nie będzie, więc dalsze operacje na nim również odpadają
            out.push(i)
        } else if !o.dst.is_empty() {
            made.push((&o.dst, Some(&o.src)))
        }
    }
    // folder, z którego brakująca pozycja miała coś zabrać: może to tam nadal leżeć pod inną nazwą
    out = super::problems::with_deletes(&p.ops, &out);
    out.sort();
    out
}
/// Czy `path` będzie istnieć: jest na dysku albo trafi tam z istniejącego źródła wcześniejszej operacji.
fn there(path: &str, made: &[(&str, Option<&str>)], exists: &impl Fn(&str) -> bool) -> bool {
    if exists(path) {
        return true;
    }
    // ostatnia operacja, w której celu leży ścieżka
    let Some(at) = made.iter().rposition(|m| inside(path, m.0)) else { return false };
    let cut = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_string();
    match made[at] {
        // sam nowy folder powstanie; plik w nim musiałaby tam przenieść inna operacja
        (dir, None) => px_core::norm(path) == px_core::norm(dir),
        // "D:\\x\\a\\f" po `move C:\\a -> D:\\x\\a` to dziś "C:\\a\\f"
        (dst, Some(src)) => match cut(path).get(cut(dst).len()..) {
            Some(rest) => there(&format!("{}{rest}", cut(src)), &made[..at], exists),
            None => false,
        },
    }
}
/// Nazwa planu z nazwy pliku: "pixtree-plan-C-na-D.filemap" -> "pixtree-plan-C-na-D".
pub fn name_of(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Plan".into())
}
