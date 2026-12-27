//! Dodawanie i usuwanie operacji oraz stan ścieżki w planie.
use crate::{path::*, Kind, Op, Plan, State};
use px_core::{inside, norm, tr};
use std::collections::{BTreeMap, HashMap};

/// Reszta `path` za folderem `dir` (z początkowym `\`), gdy `path` w nim leży albo nim jest. Bez alokacji.
pub(super) fn rest<'a>(path: &'a str, dir: &str) -> Option<&'a str> {
    let d = dir.trim_end_matches('\\');
    let n = d.len();
    if d.is_empty() || path.len() < n || path.len() > n && path.as_bytes()[n] != b'\\' {
        return None;
    }
    // najczęstsza odmowa bez czytania całości: inna ostatnia litera
    let (x, y) = (path.as_bytes()[n - 1], d.as_bytes()[n - 1]);
    if x.is_ascii() && y.is_ascii() && !x.eq_ignore_ascii_case(&y) {
        return None;
    }
    let (a, b) = (path.get(..n)?, &path[n..]);
    if a.eq_ignore_ascii_case(d)
        || !a.is_ascii() && a.chars().flat_map(char::to_lowercase).eq(d.chars().flat_map(char::to_lowercase))
    {
        Some(b)
    } else {
        None
    }
}
/// Szybkie `state` dla dużych planów: buduj raz na zmianę planu.
pub struct Index<'a> {
    plan: &'a Plan,
    map: HashMap<String, usize>,
}
impl<'a> Index<'a> {
    pub fn state(&self, path: &str) -> State<'a> {
        let k = norm(path);
        let hit = self.map.get(k.as_str()).or_else(|| ups(&k).find_map(|u| self.map.get(u)));
        hit.map_or(State::None, |&i| self.plan.state_by(i, path))
    }
}

fn add_one(all: &mut Vec<Option<Op>>, by: &mut BTreeMap<String, Vec<usize>>, mut op: Op) -> Result<(), String> {
    op.src = clean(&op.src)?;
    if matches!(op.kind, Kind::Delete | Kind::NewDir) {
        op.dst.clear()
    } else {
        op.dst = clean(&op.dst)?;
        if op.src == op.dst || op.kind == Kind::Copy && norm(&op.src) == norm(&op.dst) {
            return Err(tr!("Cel jest taki sam jak źródło", "The target is the same as the source").into());
        }
        if norm(&op.src) != norm(&op.dst) && inside(&op.dst, &op.src) {
            return Err(tr!("Nie można umieścić folderu w nim samym", "Cannot put a folder inside itself").into());
        }
    }
    let k = norm(&op.src);
    if matches!(op.kind, Kind::Delete | Kind::NewDir)
        && ups(&k).filter_map(|u| by.get(u)).flatten().any(|&i| all[i].as_ref().is_some_and(|o| o.kind == Kind::Delete))
    {
        return if op.kind == Kind::Delete {
            Ok(())
        } else {
            Err(tr!("Ten folder jest w planie do usunięcia", "This folder is planned for deletion").into())
        };
    }
    for i in by.remove(&k).into_iter().flatten() {
        all[i] = None
    }
    if op.kind == Kind::Delete {
        let dir = format!("{k}\\");
        // wszystko, co zaczyna się od `dir`; `]` to następny znak po `\`
        for v in by.range_mut(dir.clone()..format!("{k}]")).map(|x| x.1) {
            v.retain(|&i| {
                let rescue = all[i]
                    .as_ref()
                    .is_some_and(|o| !matches!(o.kind, Kind::Delete | Kind::NewDir) && !norm(&o.dst).starts_with(&dir));
                if !rescue {
                    all[i] = None
                }
                rescue
            });
        }
    }
    by.insert(k, vec![all.len()]);
    all.push(Some(op));
    Ok(())
}

impl Plan {
    /// Dodaje albo zastępuje operację na tej samej ścieżce. Z usuwanego folderu znikają operacje, które same nic z niego nie ratują.
    pub fn add(&mut self, op: Op) -> Result<(), String> {
        self.add_many(vec![op])
    }
    /// Jak `add` po kolei dla każdej, tylko szybko. Przy błędzie plan zostaje bez zmian.
    pub fn add_many(&mut self, ops: Vec<Op>) -> Result<(), String> {
        let mut all: Vec<Option<Op>> = self.ops.iter().cloned().map(Some).collect();
        let mut by: BTreeMap<String, Vec<usize>> = BTreeMap::new(); // źródło -> miejsca w `all`
        for (i, o) in self.ops.iter().enumerate() {
            by.entry(norm(&o.src)).or_default().push(i)
        }
        for op in ops {
            add_one(&mut all, &mut by, op)?
        }
        self.ops = all.into_iter().flatten().collect();
        Ok(())
    }
    /// Błąd, gdy któraś ścieżka jest taka, że zapisany plan już by się nie wczytał.
    pub fn check_paths(&self) -> Result<(), String> {
        let all = self.ops.iter().flat_map(|o| [&o.src, &o.dst]);
        all.filter(|p| !p.is_empty()).try_for_each(|p| clean(p).map(drop))
    }
    pub fn remove(&mut self, path: &str) {
        let k = norm(&clean(path).unwrap_or(path.into()));
        self.ops.retain(|o| norm(&o.src) != k);
    }
    /// Stan ścieżki w planie: najdłuższy pasujący prefiks wygrywa. Przy setkach operacji użyj `index`.
    pub fn state(&self, path: &str) -> State<'_> {
        let path = path.trim_end_matches('\\');
        let hit = self
            .ops
            .iter()
            .enumerate()
            .filter(|(_, o)| o.kind != Kind::NewDir && rest(path, &o.src).is_some())
            .max_by_key(|(_, o)| o.src.len());
        hit.map_or(State::None, |(i, _)| self.state_by(i, path))
    }
    pub fn index(&self) -> Index<'_> {
        Index {
            plan: self,
            map: self
                .ops
                .iter()
                .enumerate()
                .filter(|(_, o)| o.kind != Kind::NewDir)
                .map(|(i, o)| (norm(&o.src), i))
                .collect(),
        }
    }
    fn state_by(&self, i: usize, path: &str) -> State<'_> {
        let op = &self.ops[i];
        if op.kind == Kind::Delete {
            return State::Delete(op);
        }
        // cel w folderze, który sam się potem przenosi: jedzie razem z nim
        let (mut dst, mut at) = (op.dst.trim_end_matches('\\').to_string(), i);
        for _ in 0..16 {
            let up = self
                .ops
                .iter()
                .enumerate()
                .filter(|(k, o)| *k != at && o.kind.moves() && rest(&dst, &o.src).is_some_and(|r| !r.is_empty()))
                .max_by_key(|(_, o)| o.src.len());
            let Some((k, o)) = up else { break };
            dst = format!("{}{}", o.dst.trim_end_matches('\\'), rest(&dst, &o.src).unwrap());
            at = k;
        }
        dst += rest(path.trim_end_matches('\\'), &op.src).unwrap_or("");
        match op.kind {
            Kind::Copy => State::Copy(dst, op),
            Kind::Rename => State::Rename(dst, op),
            _ => State::Move(dst, op),
        }
    }
}
