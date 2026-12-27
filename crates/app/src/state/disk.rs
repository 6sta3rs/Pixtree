//! Dysk (albo dodany folder) i trwający na nim skan.
use crate::map::MapState;
use crate::state::*;
use px_scan::{Drive, Mode, Progress};
use std::sync::Arc;
use std::time::Instant;

pub struct Job {
    pub p: Arc<Progress>,
    pub mode: Mode,
    pub start: Instant,
    pub load: bool,
    /// usunięte w trakcie skanu, który mógł je jeszcze zobaczyć
    pub gone: Vec<String>,
}
pub struct Disk {
    pub d: Drive,
    pub job: Option<Job>,
    pub err: Option<String>,
    pub map: MapState,
    pub stale: bool,
    pub gone: bool,
    pub snap: bool,
}
impl Disk {
    /// "C:", a dla dodanego folderu jego nazwa
    pub fn letter(&self) -> String {
        let r = self.d.root.trim_end_matches('\\');
        if r.len() > 2 { r.rsplit('\\').next().unwrap_or(r) } else { r }.to_string()
    }
    /// "C: Dysk lokalny"
    pub fn title(&self) -> String {
        if self.d.root.len() > 3 {
            return tail(&short(&self.d.root), 26);
        }
        let l = if !self.d.label.is_empty() {
            &self.d.label
        } else if self.d.network {
            tr!("Dysk sieciowy", "Network Drive")
        } else if self.d.removable {
            tr!("Dysk wymienny", "Removable Disk")
        } else {
            tr!("Dysk lokalny", "Local Disk")
        };
        format!("{} {l}", self.letter())
    }
    pub fn kind(&self) -> String {
        let s = match self.d.spinning {
            Some(true) => tr!("talerzowy", "HDD"),
            Some(false) => "SSD",
            None => "",
        };
        match (s, self.d.bus.as_str()) {
            ("", b) => b.to_string(),
            (s, "") => s.to_string(),
            (s, b) if self.d.spinning == Some(true) => trf!("{s}, przez {b}", "{s}, via {b}"),
            (s, b) => format!("{s}, {b}"),
        }
    }
}
