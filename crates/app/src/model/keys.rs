//! Czym jest wiersz i na którym dysku leży ścieżka.
use px_core::{norm, Id, Tree};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RKey {
    Real(Id),
    /// folder, którego jeszcze nie ma: nowy albo miejsce po przeniesieniu (skrót ścieżki)
    Virt(u64),
    /// zawartość przenoszonego folderu pokazana w miejscu docelowym (dysk, węzeł źródła)
    Ghost(u8, Id),
}
/// (dysk, na którym widać wiersz; węzeł)
pub type Key = (u8, RKey);
pub type Trees = Vec<Option<Arc<Tree>>>;
pub fn hash(path: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    norm(path).hash(&mut h);
    h.finish()
}
/// Dysk (albo dodany folder), w którym leży ścieżka; najdłuższy pasujący korzeń wygrywa,
/// ale przed dodanym kiedyś folderem bez wczytanego skanu jest dysk, którego drzewo widać.
pub fn disk_of(roots: &[String], trees: &Trees, path: &str) -> Option<usize> {
    (0..roots.len()).filter(|&i| px_core::inside(path, &roots[i])).max_by_key(|&i| (trees[i].is_some(), roots[i].len()))
}
/// Wczytane drzewa, w których widać tę ścieżkę: dysk, a czasem też dodany folder na nim.
pub fn seen_in<'a>(roots: &'a [String], trees: &'a Trees, path: &'a str) -> impl Iterator<Item = usize> + 'a {
    (0..roots.len()).filter(move |&d| trees[d].is_some() && px_core::inside(path, &roots[d]))
}
