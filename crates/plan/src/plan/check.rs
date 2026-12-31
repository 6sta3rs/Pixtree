//! Sprawdzanie planu przed wykonaniem: miejsce na dyskach i ostrzeżenia.
use super::{edit::rest, graph};
use crate::{path::*, sys, Issue, Kind, Level, Plan, Why};
use px_core::{fmt_size, tr, trf, Tree};
use std::collections::{HashMap, HashSet};
use std::fs;

use super::exists;

/// Najbliższy istniejący folder nad ścieżką (albo ona sama).
pub fn standing(p: &str) -> String {
    let mut p = p;
    while !vp(p).exists() {
        match parent(p) {
            Some(q) if q != p => p = q,
            _ => break,
        }
    }
    p.to_string()
}
pub fn vol_of(p: &str) -> Option<sys::Vol> {
    sys::volume(&vp(&real(&standing(p))))
}

/// Czy repozytorium git w tym folderze nie ma żadnego zdalnego (None: to nie repozytorium).
fn no_remote(dir: &str) -> Option<bool> {
    let g = vp(&format!("{dir}\\.git"));
    let mut d = g.clone();
    if fs::metadata(&g).ok()?.is_file() {
        let t = fs::read_to_string(&g).ok()?;
        d = vp(dir).join(t.trim().strip_prefix("gitdir:")?.trim().replace('/', "\\"));
        if let Ok(c) = fs::read_to_string(d.join("commondir")) {
            d = d.join(c.trim().replace('/', "\\"))
        }
        if let Ok(c) = fs::canonicalize(&d) {
            d = c
        }
    }
    let c = fs::read(d.join("config")).ok()?;
    Some(!String::from_utf8_lossy(&c).contains("[remote \""))
}

impl Plan {
    pub fn validate(&self, trees: &[&Tree]) -> Vec<Issue> {
        let ops = &self.ops;
        let g = graph(ops);
        let mut out = g.issues;
        // `out` ma na razie same błędy i operacje, w których nie ma nic do zrobienia
        let broken: HashSet<usize> = out.iter().filter_map(|i| i.op).collect();
        let good = |i: &usize| !broken.contains(i);
        let vols: Vec<_> = ops
            .iter()
            .enumerate()
            .map(|(i, o)| {
                if good(&i) && o.kind != Kind::NewDir {
                    (vol_of(&o.src), o.target().and_then(vol_of))
                } else {
                    (None, None)
                }
            })
            .collect();
        let hop = |i: usize| matches!(&vols[i], (Some(a), Some(b)) if a.id != b.id);
        let size = |p: &str| -> u64 {
            trees
                .iter()
                .find_map(|t| t.find(p).map(|i| t.get(i).size.max(t.get(i).alloc)))
                .unwrap_or_else(|| crate::run::measure(p).0)
        };
        // miejsce na dyskach docelowych; pliki w Koszu nadal zajmują miejsce, więc nic nie odejmujemy
        let mut need: HashMap<String, (u64, String, (u64, usize))> = HashMap::new();
        for (i, o) in ops.iter().enumerate().filter(|(i, _)| good(i)) {
            let Some(v) = &vols[i].1 else { continue };
            if !(hop(i) || o.kind == Kind::Copy) {
                continue;
            }
            let less: u64 = g.inner[i].iter().filter(|k| good(k)).map(|&k| size(&ops[k].src)).sum();
            let mine = size(&o.src).saturating_sub(less);
            let e = need.entry(v.id.clone()).or_insert((0, v.root.clone(), (0, i)));
            e.0 += mine;
            e.2 = e.2.max((mine, i));
        }
        for (n, root, (_, top)) in need.values() {
            let free = sys::free_space(&vp(root)).unwrap_or(0);
            if *n > free {
                // nie błąd: wykona się to, co się zmieści, a usuwanie idzie pierwsze
                out.push(Issue {
                    level: Level::Warn,
                    why: Why::Space,
                    op: Some(*top),
                    title: trf!("Za mało miejsca na {root}", "Not enough space on {root}"),
                    text: trf!(
                        "Potrzeba {}, wolne jest {}. Zabraknie {}",
                        "Needs {}, {} free. Short by {}",
                        fmt_size(*n),
                        fmt_size(free),
                        fmt_size(n - free)
                    ),
                })
            }
        }

        let mut warn = |op, title: &str, text| {
            out.push(Issue { level: Level::Warn, why: Why::Other, op, title: title.into(), text })
        };
        let mut disks: HashMap<String, (bool, bool)> = HashMap::new();
        let mut usb: HashMap<&str, Vec<usize>> = HashMap::new();
        let links =
            if ops.iter().enumerate().any(|(i, o)| good(&i) && o.kind.moves()) { sys::shortcuts() } else { vec![] };
        for (i, o) in ops.iter().enumerate().filter(|(i, _)| good(i)) {
            if let (Some(v), true) = (&vols[i].1, hop(i) || o.kind == Kind::Copy) {
                let to = *disks.entry(v.root.clone()).or_insert_with(|| sys::disk_kind(&v.root));
                if to.0 {
                    usb.entry(&v.root).or_default().push(i);
                }
                if let Some(a) = vols[i].0.as_ref().filter(|_| to.0 || to.1) {
                    let from = *disks.entry(a.root.clone()).or_insert_with(|| sys::disk_kind(&a.root));
                    if !from.0 && !from.1 && has_code(&o.src, trees) {
                        warn(
                            Some(i),
                            tr!("Projekt trafi na wolniejszy dysk", "Project goes to a slower drive"),
                            trf!(
                                "{}: budowanie i praca z kodem będą tam wyraźnie wolniejsze",
                                "{}: builds and coding will be noticeably slower there",
                                name(&o.src)
                            ),
                        )
                    }
                }
            }
            if o.kind == Kind::Delete || hop(i) {
                let lone: Vec<String> =
                    repos(&o.src, trees).into_iter().filter(|r| no_remote(r) == Some(true)).collect();
                if let Some(r) = lone.first() {
                    let more = if lone.len() > 1 {
                        trf!(" (i {} innych)", " (and {} more)", lone.len() - 1)
                    } else {
                        String::new()
                    };
                    warn(
                        Some(i),
                        tr!("Repozytorium bez kopii w sieci", "Repository without an online copy"),
                        trf!(
                            "{r}{more} nie ma zdalnego repozytorium. {}",
                            "{r}{more} has no remote repository. {}",
                            if o.kind == Kind::Delete {
                                tr!("Po usunięciu historia zmian przepadnie", "Deleting it loses the history")
                            } else {
                                tr!("Ta kopia jest jedyna", "This is the only copy")
                            }
                        ),
                    )
                }
            }
            if o.kind.moves() {
                let hit: Vec<&str> =
                    links.iter().filter(|(_, t)| rest(t, &o.src).is_some()).map(|l| l.0.as_str()).collect();
                if !hit.is_empty() {
                    warn(
                        Some(i),
                        tr!("Skróty przestaną działać", "Shortcuts will stop working"),
                        trf!(
                            "Na Pulpicie lub w menu Start: {}",
                            "On the Desktop or in the Start menu: {}",
                            hit.iter().take(5).copied().collect::<Vec<_>>().join(", ")
                        ),
                    )
                }
            }
            if o.kind != Kind::Delete && o.target().is_some_and(|t| t.encode_utf16().count() >= 260) {
                warn(
                    Some(i),
                    tr!("Bardzo długa ścieżka", "Very long path"),
                    tr!("Część programów nie otworzy plików w tym miejscu", "Some programs cannot open files there")
                        .into(),
                )
            }
        }
        for (root, v) in usb {
            warn(
                if v.len() == 1 { Some(v[0]) } else { None },
                tr!("Cel jest na dysku zewnętrznym", "Target is on an external drive"),
                trf!(
                    "{root} to dysk USB. Pliki będą dostępne tylko, gdy jest podłączony",
                    "{root} is a USB drive. The files are available only while it is connected"
                ),
            )
        }
        out
    }
}
/// Foldery z `.git`: z drzewa skanu cały podfolder, bez skanu tylko sam folder.
fn repos(p: &str, trees: &[&Tree]) -> Vec<String> {
    let Some((t, id)) = trees.iter().find_map(|t| t.find(p).map(|i| (t, i))) else { return vec![p.to_string()] };
    let mut v = vec![];
    t.walk(id, &mut |i, n| {
        let nm = t.name(i);
        if nm.eq_ignore_ascii_case(".git") {
            v.push(t.path(n.parent));
            return false;
        }
        !nm.eq_ignore_ascii_case("node_modules")
    });
    v
}
fn has_code(p: &str, trees: &[&Tree]) -> bool {
    const M: [&str; 3] = [".git", "node_modules", "target"];
    let Some((t, id)) = trees.iter().find_map(|t| t.find(p).map(|i| (t, i))) else {
        return M[..2].iter().chain(&["Cargo.toml"]).any(|m| exists(&format!("{p}\\{m}")));
    };
    let mut hit = false;
    t.walk(id, &mut |i, n| {
        let nm = t.name(i);
        hit |= n.is_dir() && M[..2].contains(&nm) || nm == "Cargo.toml";
        !hit
    });
    hit
}
