//! Katalogi, które można usunąć zamiast przenosić.
use crate::state::*;
use px_core::{fmt_size, Id};
use px_plan::{Kind, Op};

impl App {
    /// Katalogi, które odtwarza instalacja albo kompilacja, w przenoszonych folderach.
    pub(crate) fn junk(&mut self) {
        let mut add = vec![];
        for (&(d, id), &i) in &self.ov.mark {
            if self.plan.ops[i].kind != Kind::Move {
                continue;
            }
            let t = self.trees[d as usize].as_ref().unwrap();
            t.walk(id, &mut |k, n| {
                if k != id && self.ov.mark.contains_key(&(d, k)) {
                    return false;
                }
                if !n.is_dir() {
                    return false;
                }
                let has = |p: Id, f: &str| t.kids(p).iter().any(|&c| t.name(c).eq_ignore_ascii_case(f));
                let hit = match t.name(k) {
                    "node_modules" => true,
                    ".next" | ".nuxt" | ".turbo" => has(n.parent, "package.json"),
                    "target" => has(n.parent, "Cargo.toml"),
                    "__pycache__" => true,
                    _ => false,
                };
                if hit {
                    add.push((t.path(k), n.size))
                }
                !hit
            });
        }
        add.retain(|(p, _)| px_plan::protected(p, &self.s.protect).is_none());
        let (n, s) = (add.len() as u64, add.iter().map(|x| x.1).sum());
        if n == 0 {
            self.note(
                tr!("Nic do dodania", "Nothing to add"),
                tr!(
                    "W przenoszonych folderach nie ma node_modules, .next ani target.",
                    "The folders being moved have no node_modules, .next or target."
                ),
                false,
            );
            return;
        }
        if self.edit_plan(|p| {
            p.add_many(
                add.into_iter()
                    .map(|(x, _)| Op { kind: Kind::Delete, src: x, dst: String::new(), task: String::new() })
                    .collect(),
            )
        }) {
            self.note(
                &trf!(
                    "Do usunięcia: {n} {}, {}",
                    "To delete: {n} {}, {}",
                    trn!(n, "folder", "foldery", "folderów"; "folder", "folders"),
                    fmt_size(s)
                ),
                tr!(
                    "Odtworzy je instalacja albo kompilacja. Ctrl+Z cofa.",
                    "An install or a build recreates them. Ctrl+Z undoes it."
                ),
                false,
            )
        }
    }
}
