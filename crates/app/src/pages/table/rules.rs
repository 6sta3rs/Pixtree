//! Reguły podziału: jaki folder na który dysk.
use crate::{model::*, state::*};
use px_plan::Op;
use px_tools::Cat;

/// Klucze reguł w okno.json, w każdym języku te same.
pub const RULES: [&str; 4] = ["wideo i media", "kopie zapasowe", "projekty i kod", "archiwa"];
/// (nazwa reguły na ekranie, domyślny folder)
pub fn rule_text(i: usize) -> (&'static str, &'static str) {
    [
        (tr!("wideo i media", "video and media"), tr!("Wideo", "Video")),
        (tr!("kopie zapasowe", "backups"), tr!("Kopie", "Backups")),
        (tr!("projekty i kod", "projects and code"), tr!("Projekty", "Projects")),
        (tr!("archiwa", "archives"), tr!("Archiwum", "Archive")),
    ][i]
}
/// Do której reguły pasuje folder: po nazwie, znanych plikach projektu i przeważającym typie.
pub fn class(a: &App, src: &str) -> Option<usize> {
    let n = src.rsplit('\\').next().unwrap_or("").to_lowercase();
    if n.contains("backup") || n.contains("kopi") {
        return Some(1);
    }
    let k = a.cx().at(src)?;
    let (d, i) = a.cx().real(k)?;
    let t = a.cx().tree(d);
    let proj = |i| {
        t.kids(i)
            .iter()
            .any(|&c| matches!(t.name(c), "package.json" | "Cargo.toml" | ".git" | "pyproject.toml" | "go.mod"))
    };
    if proj(i) {
        return Some(2);
    }
    let mut by = [0u64; 3];
    let mut left = 200_000;
    t.walk(i, &mut |c, n| {
        left -= 1;
        if !n.is_dir() {
            match px_tools::category(t.name(c)) {
                Cat::Video | Cat::Image | Cat::Audio => by[0] += n.size,
                Cat::Code => by[1] += n.size * 20,
                Cat::Archive => by[2] += n.size,
                _ => {}
            }
        }
        left > 0
    });
    let m = (0..3).max_by_key(|&x| by[x]).filter(|&x| by[x] > 0)?;
    Some([0, 2, 3][m])
}
/// Cel operacji po zmianie dysku: folder z reguły tego dysku albo ta sama ścieżka co dotąd.
pub fn on_disk(a: &App, o: &Op, root: &str) -> String {
    let name = o.dst.rsplit('\\').next().unwrap_or("").to_string();
    if let Some(c) = class(a, &o.src) {
        if let Some((_, d)) = a.s.rules.iter().find(|r| r.0 == RULES[c] && px_core::inside(&r.1, root)) {
            return format!("{}\\{name}", d.trim_end_matches('\\'));
        }
    }
    let roots = a.roots();
    let rel = disk_of(&roots, &a.trees, &o.dst)
        .map_or(name.as_str(), |d| o.dst[roots[d].trim_end_matches('\\').len()..].trim_start_matches('\\'));
    format!("{}\\{rel}", root.trim_end_matches('\\'))
}
