//! Ustawienia zapamiętane w okno.json.
use crate::panes::Lay;
use px_tools::BenchResult;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 0 język Windows, 1 polski, 2 angielski (czyta to też pixtree-cli)
    pub lang: u8,
    /// język odpowiedzi AI: 0 jak program, 1 polski, 2 angielski
    pub ai_lang: u8,
    /// nazwy proponowane przez AI: 0 jak program, 1 polskie, 2 angielskie, 3 bez zmian
    pub ai_names: u8,
    /// model czatu, np. "claude:sonnet" (px_agent::ai::Model::id)
    pub ai_model: String,
    pub dense: u8,
    pub plan_pos: u8,
    pub plan_open: bool,
    pub tri: bool,
    pub soft: bool,
    pub new_disk: u8,
    pub map_start: u8,
    pub map_open: bool,
    pub map_h: f32,
    pub map_plan: bool,
    /// kolumny przeciągnięte myszą, osobno dla każdego dysku: o ile px szersze niż domyślnie (Folder, Udział, Rozmiar, Pliki)
    pub cols: HashMap<String, [f32; 4]>,
    /// 0 pytaj, 1 szybki, 2 zwykły
    pub scan: u8,
    /// Del: 0 do Kosza, 1 do planu
    pub del_key: u8,
    pub hash: bool,
    pub permanent: bool,
    pub protect: Vec<String>,
    pub rules: Vec<(String, String)>,
    pub folders: Vec<String>,
    pub shown: Vec<String>,
    pub lay: Option<Lay>,
    /// duplikaty w planie: (ścieżka, rozmiar, data) i kopie, z których jedna musi zostać
    #[allow(clippy::type_complexity)]
    pub guard: Vec<((String, u64, u32), Vec<(String, u64, u32)>)>,
    pub bench: HashMap<String, Vec<BenchResult>>,
    /// tempo zmierzone przy wykonywaniu planu, osobno dla każdej drogi między dyskami
    pub rates: HashMap<String, crate::planning::eta::Rate>,
    pub known: Vec<String>,
    pub size: (f32, f32),
    pub update_check: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            lang: 0,
            ai_lang: 0,
            ai_names: 3,
            ai_model: "claude:sonnet".into(),
            dense: 0,
            plan_pos: 3,
            plan_open: true,
            tri: false,
            soft: false,
            new_disk: 0,
            map_start: 0,
            map_open: false,
            map_h: 0.42,
            map_plan: false,
            cols: HashMap::new(),
            scan: 0,
            del_key: 0,
            hash: true,
            permanent: false,
            protect: vec![],
            rules: vec![],
            folders: vec![],
            shown: vec![],
            lay: None,
            guard: vec![],
            bench: HashMap::new(),
            rates: HashMap::new(),
            known: vec![],
            size: (1440.0, 900.0),
            update_check: true,
        }
    }
}
impl Settings {
    fn path() -> std::path::PathBuf {
        px_core::data_dir().join("okno.json")
    }
    /// Ustawienia i błąd, gdy plik jest, ale nie da się go wczytać; jego kopia zostaje obok jako `.bad`.
    pub fn load() -> (Self, Option<String>) {
        let r = match std::fs::read(Self::path()) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Default::default(),
            Err(e) => Err(e.to_string()),
            Ok(b) => serde_json::from_slice(&b).map_err(|e| e.to_string()),
        };
        match r {
            Ok(s) => (s, None),
            Err(e) => {
                let _ = std::fs::copy(Self::path(), Self::path().with_extension("json.bad"));
                (Self::default(), Some(e))
            }
        }
    }
    pub fn save(&self) {
        let t = Self::path().with_extension("tmp");
        if std::fs::write(&t, serde_json::to_vec_pretty(self).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(t, Self::path());
        }
    }
}
