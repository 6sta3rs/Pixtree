use crate::{path::*, sys, Issue, Kind, Level, Op, Plan, State};
use px_core::{fmt_size, inside, norm, Tree};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::{fs, path::Path};

const KINDS: [(&str, Kind); 5] = [
    ("move", Kind::Move),
    ("copy", Kind::Copy),
    ("rename", Kind::Rename),
    ("delete", Kind::Delete),
    ("add", Kind::NewDir),
];
const STATUS: [&str; 3] = ["open", "doing", "done"];
impl Kind {
    /// Po operacji źródła już nie ma.
    pub(crate) fn takes(self) -> bool {
        matches!(self, Kind::Move | Kind::Rename | Kind::Delete)
    }
    pub(crate) fn moves(self) -> bool {
        matches!(self, Kind::Move | Kind::Rename)
    }
}
impl Op {
    pub(crate) fn target(&self) -> Option<&str> {
        match self.kind {
            Kind::Delete => None,
            Kind::NewDir => Some(&self.src),
            _ => Some(&self.dst),
        }
    }
}

/// (tekst, czy w cudzysłowie)
fn tokens(line: &str) -> Result<Vec<(String, bool)>, String> {
    let (mut v, mut s) = (vec![], line.trim());
    while !s.is_empty() {
        let at = if s.starts_with("@\"") { "@" } else { "" };
        if let Some(r) = s[at.len()..].strip_prefix('"') {
            let e = r.find('"').ok_or("brakuje końcowego cudzysłowu")?;
            v.push((format!("{at}{}", &r[..e]), true));
            s = &r[e + 1..];
            if !s.is_empty() && !s.starts_with(char::is_whitespace) {
                return Err("po cudzysłowie brakuje odstępu".into());
            }
        } else {
            let e = s.find(char::is_whitespace).unwrap_or(s.len());
            if s[..e].contains('"') {
                return Err("cudzysłów w środku ścieżki".into());
            }
            v.push((s[..e].to_string(), false));
            s = &s[e..];
        }
        s = s.trim_start();
    }
    Ok(v)
}
/// Pełna ścieżka z zapisu w planie; `dst`: w celu "D/Projekty/x" oznacza "D:\Projekty\x" (zapis z filemap).
fn resolve(t: &str, base: &str, dst: bool) -> Result<String, String> {
    let s = t.replace('/', "\\");
    let b = s.as_bytes();
    if b.get(1) == Some(&b':') || s.starts_with(r"\\") {
        return clean(&s);
    }
    if s.starts_with('\\') {
        return Err(format!("ścieżka bez litery dysku: {t}"));
    }
    if dst && b.get(1) == Some(&b'\\') && sys::drive_exists(b[0] as char) {
        return clean(&format!("{}:{}", b[0] as char, &s[1..]));
    }
    if s.is_empty() {
        return Err("pusta ścieżka".into());
    }
    clean(&format!("{base}\\{s}"))
}
fn parse_line(line: &str, base: &str, plan: &mut Plan) -> Result<(), String> {
    let (act, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
    let rest = rest.trim();
    if act == "task" {
        let (id, t) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        if id.is_empty() {
            return Err("brakuje nazwy zadania".into());
        }
        let (w, r) = t.trim().split_once(char::is_whitespace).unwrap_or((t.trim(), ""));
        let title = if STATUS.contains(&w) { r } else { t }.trim().to_string();
        plan.tasks.retain(|x| x.0 != id);
        plan.tasks.push((id.into(), title));
        return Ok(());
    }
    let kind = KINDS.iter().find(|k| k.0 == act).ok_or(format!("nieznana operacja „{act}”"))?.1;
    let mut w = tokens(rest)?;
    let task = if w.len() > 1 && w.last().is_some_and(|t| t.0.starts_with('@')) {
        w.pop().unwrap().0[1..].to_string()
    } else {
        String::new()
    };
    let two = !matches!(kind, Kind::Delete | Kind::NewDir);
    let ok = if two { w.len() == 3 && w[1] == ("->".to_string(), false) } else { w.len() == 1 };
    if !ok {
        return Err(format!(
            "oczekiwano: {act} \"ścieżka\"{} (ścieżka ze spacją musi być w cudzysłowie)",
            if two { " -> \"cel\"" } else { "" }
        ));
    }
    let a = &w[0].0;
    // w filemap `add plik.md` oznaczało nowy plik; pixtree tworzy tylko foldery, więc taki krok pomija
    if kind == Kind::NewDir
        && !w[0].1
        && !a.contains(':')
        && !a.ends_with(['/', '\\'])
        && name(&a.replace('/', "\\")).contains('.')
    {
        return Ok(());
    }
    let src = resolve(a, base, false)?;
    let dst = if two { resolve(&w[2].0, base, true)? } else { String::new() };
    plan.ops.push(Op { kind, src, dst, task });
    Ok(())
}

/// Reszta `path` za folderem `dir` (z początkowym `\`), gdy `path` w nim leży albo nim jest. Bez alokacji.
fn rest<'a>(path: &'a str, dir: &str) -> Option<&'a str> {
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
            return Err("Cel jest taki sam jak źródło".into());
        }
        if norm(&op.src) != norm(&op.dst) && inside(&op.dst, &op.src) {
            return Err("Nie można umieścić folderu w nim samym".into());
        }
    }
    let k = norm(&op.src);
    if matches!(op.kind, Kind::Delete | Kind::NewDir)
        && ups(&k).filter_map(|u| by.get(u)).flatten().any(|&i| all[i].as_ref().is_some_and(|o| o.kind == Kind::Delete))
    {
        return if op.kind == Kind::Delete { Ok(()) } else { Err("Ten folder jest w planie do usunięcia".into()) };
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
    pub fn parse(text: &str, base: &Path) -> Result<Plan, String> {
        let b = std::path::absolute(base).map_err(|_| "Zły folder bazowy planu".to_string())?;
        let b = show(&b);
        let mut p = Plan::default();
        for (i, l) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            parse_line(l, &b, &mut p).map_err(|e| format!("Linia {}: {e}", i + 1))?;
        }
        Ok(p)
    }
    pub fn to_text(&self) -> String {
        let one = |s: &str| s.split(['\n', '\r']).collect::<Vec<_>>().join(" ").trim().to_string();
        let mut o = String::new();
        for (id, t) in &self.tasks {
            let t = one(t);
            let guard = if STATUS.contains(&t.split_whitespace().next().unwrap_or("")) { "open " } else { "" };
            o += format!("task {} {guard}{t}", id.split_whitespace().collect::<Vec<_>>().join("_")).trim_end();
            o.push('\n');
        }
        for p in &self.ops {
            let act = KINDS.iter().find(|k| k.1 == p.kind).unwrap().0;
            o += &match p.kind {
                Kind::Delete => format!("{act} \"{}\"", p.src),
                Kind::NewDir => format!("{act} \"{}\\\"", p.src.trim_end_matches('\\')),
                _ => format!("{act} \"{}\" -> \"{}\"", p.src, p.dst),
            };
            let t = p.task.split_whitespace().collect::<Vec<_>>().join("_").replace('"', "");
            if !t.is_empty() {
                o += &format!(" @{t}")
            }
            o.push('\n');
        }
        o
    }
    pub fn load(p: &Path) -> Result<Plan, String> {
        let b = fs::read(p).map_err(|e| {
            format!("Nie mogę odczytać planu {}: {}", p.display(), crate::run::why(&e, &p.to_string_lossy()))
        })?;
        let bad = |_| "Plan musi być zapisany w UTF-8".to_string();
        let t = match b.strip_prefix(&[0xff, 0xfe]) {
            // PowerShell 5 zapisuje w UTF-16
            Some(u) => {
                String::from_utf16(&u.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
                    .map_err(|_| bad(()))?
            }
            _ => String::from_utf8(b).map_err(|_| bad(()))?,
        };
        Plan::parse(&t, p.parent().unwrap_or(Path::new(".")))
    }
    pub fn save(&self, p: &Path) -> Result<(), String> {
        let tmp = p.with_extension("plan-tmp");
        if let Some(d) = p.parent() {
            let _ = fs::create_dir_all(d);
        }
        fs::write(&tmp, self.to_text())
            .and_then(|_| fs::rename(&tmp, p))
            .map_err(|e| format!("Nie mogę zapisać planu: {}", crate::run::why(&e, &p.to_string_lossy())))
    }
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

/// Zależności między operacjami, policzone na rzeczywistych ścieżkach.
pub struct Graph {
    /// bezpieczna kolejność; operacji zapętlonych tu nie ma
    pub order: Vec<usize>,
    /// jeśli któraś z tych się nie udała, operacji nie wolno wykonać
    pub hard: Vec<Vec<usize>>,
    pub issues: Vec<Issue>,
    /// operacje zabierające coś z wnętrza i-tego folderu, zanim on ruszy
    inner: Vec<Vec<usize>>,
}
fn err(op: usize, title: &str, text: String) -> Issue {
    Issue { level: Level::Error, op: Some(op), title: title.into(), text }
}
pub fn exists(p: &str) -> bool {
    fs::symlink_metadata(vp(p)).is_ok()
}

pub fn graph(ops: &[Op]) -> Graph {
    let n = ops.len();
    let (mut issues, mut bad) = (vec![], vec![false; n]);
    let mut src: Vec<Option<String>> = vec![None; n];
    let mut dst = src.clone();
    let (mut smap, mut tmap) = (HashMap::new(), HashMap::new());
    for (i, o) in ops.iter().enumerate() {
        let paths: Vec<&str> = match o.kind {
            Kind::Delete | Kind::NewDir => vec![&o.src],
            _ => vec![&o.src, &o.dst],
        };
        if let Some(e) = paths.iter().find_map(|p| match clean(p) {
            Err(e) => Some(e),
            Ok(c) if c != **p => Some(format!("zapis ścieżki nie jest pełny: {p}")),
            _ => None,
        }) {
            issues.push(err(i, "Nieprawidłowa ścieżka", e));
            bad[i] = true;
            continue;
        }
        if o.kind != Kind::NewDir {
            src[i] = Some(key(&o.src))
        }
        dst[i] = o.target().map(key);
        if let Some(s) = &src[i] {
            if let Some(j) = smap.insert(s.clone(), i) {
                issues.push(err(
                    i,
                    "Dwie operacje na tym samym elemencie",
                    format!("{} występuje w planie dwa razy", o.src),
                ));
                smap.insert(s.clone(), j);
                (bad[i], src[i], dst[i]) = (true, None, None);
                continue;
            }
        }
        if let Some(t) = &dst[i] {
            if let Some(j) = tmap.insert(t.clone(), i) {
                let t2 = o.target().unwrap_or("");
                for k in [j, i] {
                    issues.push(err(
                        k,
                        "Ten sam cel dwa razy",
                        format!("Dwie operacje mają trafić w to samo miejsce: {t2}"),
                    ))
                }
                tmap.insert(t.clone(), j);
            }
        }
    }
    let mut after: Vec<Vec<usize>> = vec![vec![]; n]; // i -> operacje czekające na i
    let (mut hard, mut inner) = (vec![vec![]; n], vec![vec![]; n]);
    for i in 0..n {
        let o = &ops[i];
        if bad[i] {
            // zepsuta operacja też miała coś uratować, więc folderu nad nią nie wolno usunąć
            if !matches!(o.kind, Kind::Delete | Kind::NewDir) {
                for u in ups(&key(&o.src)) {
                    if let Some(&j) = smap.get(u).filter(|&&j| ops[j].kind == Kind::Delete) {
                        hard[j].push(i)
                    }
                }
            }
            continue;
        }
        if let Some(s) = &src[i] {
            let mut near = true;
            for u in ups(s) {
                if let Some(&j) = smap.get(u) {
                    let with_j = dst[i].as_ref().zip(dst[j].as_ref()).is_some_and(|(a, b)| a != b && inside(a, b));
                    match ops[j].kind {
                        Kind::Copy => {
                            if o.kind != Kind::Copy {
                                after[j].push(i);
                                if o.kind == Kind::Delete {
                                    hard[i].push(j)
                                }
                            }
                        }
                        Kind::Delete => {
                            after[i].push(j);
                            if o.kind != Kind::Delete {
                                hard[j].push(i)
                            }
                        }
                        // np. A -> B oraz A\x -> B\y: najpierw cały folder, potem zmiana w nowym miejscu
                        _ if with_j => {}
                        _ => after[i].push(j),
                    }
                    if near && o.kind.takes() && ops[j].kind.takes() {
                        near = false;
                        if !with_j {
                            inner[j].push(i)
                        }
                    }
                }
            }
        }
        if let Some(t) = &dst[i] {
            if let Some(s) = &src[i] {
                if s != t && inside(t, s) {
                    issues.push(err(
                        i,
                        "Cel leży w przenoszonym folderze",
                        format!("Nie można umieścić {} w nim samym", o.src),
                    ))
                }
            }
            if let Some(&j) = smap.get(t) {
                if j != i && ops[j].kind.takes() {
                    after[j].push(i)
                }
            }
            for u in ups(t) {
                if let Some(&j) = smap.get(u) {
                    if j != i {
                        match ops[j].kind {
                            Kind::Copy => after[j].push(i),
                            Kind::Delete => issues.push(err(
                                i,
                                "Cel leży w usuwanym folderze",
                                format!("{} ma zostać usunięty", ops[j].src),
                            )),
                            _ => after[i].push(j),
                        }
                    }
                }
                if let Some(&j) = tmap.get(u) {
                    if j != i {
                        after[j].push(i);
                        hard[i].push(j);
                        // to samo miejsce zajmie już plik, który przyjedzie razem z folderem
                        if let (Some(b), Some(a)) = (&dst[j], &src[j]) {
                            let from = format!("{a}{}", &t[b.len()..]);
                            let gone = ops[j].kind != Kind::Copy
                                && std::iter::once(from.as_str())
                                    .chain(ups(&from))
                                    .take_while(|x| x.len() > a.len())
                                    .any(|x| smap.get(x).is_some_and(|&k| ops[k].kind.takes()));
                            if !gone && src[i].as_deref() != Some(&from) && exists(&from) {
                                issues.push(err(
                                    i,
                                    "Cel już istnieje",
                                    format!(
                                        "{} będzie już zajęte po przeniesieniu {}",
                                        o.target().unwrap_or(""),
                                        ops[j].src
                                    ),
                                ))
                            }
                        }
                    }
                }
            }
        }
    }
    let mut wait = vec![0; n];
    for &k in after.iter().flatten() {
        wait[k] += 1
    }
    let mut ready: BTreeSet<usize> = (0..n).filter(|&i| wait[i] == 0).collect();
    let mut order = vec![];
    while let Some(i) = ready.pop_first() {
        order.push(i);
        for &k in &after[i] {
            wait[k] -= 1;
            if wait[k] == 0 {
                ready.insert(k);
            }
        }
    }
    for i in (0..n).filter(|&i| wait[i] > 0) {
        issues.push(err(
            i,
            "Operacje zależą od siebie nawzajem",
            format!("Nie da się ustalić kolejności dla {}. Przenieś najpierw jedną z nich w inne miejsce", ops[i].src),
        ))
    }

    for (i, o) in ops.iter().enumerate().filter(|(i, _)| !bad[*i]) {
        if o.kind != Kind::NewDir && !exists(&o.src) {
            issues.push(err(i, "Nie ma źródła", format!("{} nie istnieje", o.src)));
            continue;
        }
        if o.kind.takes() {
            if let Some(w) = protected(&o.src, &[]) {
                issues.push(err(i, "Miejsce chronione", format!("{}: {w}", o.src)))
            }
        }
        let Some(t) = o.target() else { continue };
        if let Some(w) = protected(t, &[]) {
            issues.push(err(i, "Miejsce chronione", format!("{t}: {w}")))
        }
        if !sys::drive_exists(t.chars().next().unwrap_or('?')) {
            issues.push(err(i, "Nie ma dysku docelowego", format!("Dysk {} nie jest podłączony", &t[..2])));
            continue;
        }
        if o.kind == Kind::NewDir {
            if exists(t) && !Path::new(&vp(t)).is_dir() {
                issues.push(err(i, "Cel już istnieje", format!("{t} jest plikiem")))
            }
            continue;
        }
        if o.src == *t || o.kind == Kind::Copy && src[i] == dst[i] {
            issues.push(err(i, "Cel taki sam jak źródło", o.src.clone()));
            continue;
        }
        let vacated = smap.get(dst[i].as_deref().unwrap_or("")).is_some_and(|&j| ops[j].kind.takes());
        if exists(t) && !vacated {
            issues.push(err(i, "Cel już istnieje", format!("{t} już istnieje, nic nie zostanie nadpisane")))
        }
    }
    Graph { order, hard, issues, inner }
}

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
        let mut need: HashMap<String, (u64, String)> = HashMap::new();
        for (i, o) in ops.iter().enumerate().filter(|(i, _)| good(i)) {
            let Some(v) = &vols[i].1 else { continue };
            if !(hop(i) || o.kind == Kind::Copy) {
                continue;
            }
            let less: u64 = g.inner[i].iter().filter(|k| good(k)).map(|&k| size(&ops[k].src)).sum();
            need.entry(v.id.clone()).or_insert((0, v.root.clone())).0 += size(&o.src).saturating_sub(less);
        }
        for (n, root) in need.values() {
            let free = sys::free_space(&vp(root)).unwrap_or(0);
            if *n > free {
                out.push(Issue {
                    level: Level::Error,
                    op: None,
                    title: format!("Za mało miejsca na {root}"),
                    text: format!(
                        "Potrzeba {}, wolne jest {}. Zabraknie {}",
                        fmt_size(*n),
                        fmt_size(free),
                        fmt_size(n - free)
                    ),
                })
            }
        }

        let mut warn = |op, title: &str, text| out.push(Issue { level: Level::Warn, op, title: title.into(), text });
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
                            "Projekt trafi na wolniejszy dysk",
                            format!("{}: budowanie i praca z kodem będą tam wyraźnie wolniejsze", name(&o.src)),
                        )
                    }
                }
            }
            if o.kind == Kind::Delete || hop(i) {
                let lone: Vec<String> =
                    repos(&o.src, trees).into_iter().filter(|r| no_remote(r) == Some(true)).collect();
                if let Some(r) = lone.first() {
                    let more = if lone.len() > 1 { format!(" (i {} innych)", lone.len() - 1) } else { String::new() };
                    warn(
                        Some(i),
                        "Repozytorium bez kopii w sieci",
                        format!(
                            "{r}{more} nie ma zdalnego repozytorium. {}",
                            if o.kind == Kind::Delete {
                                "Po usunięciu historia zmian przepadnie"
                            } else {
                                "Ta kopia jest jedyna"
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
                        "Skróty przestaną działać",
                        format!(
                            "Na Pulpicie lub w menu Start: {}",
                            hit.iter().take(5).copied().collect::<Vec<_>>().join(", ")
                        ),
                    )
                }
            }
            if o.kind != Kind::Delete && o.target().is_some_and(|t| t.encode_utf16().count() >= 260) {
                warn(Some(i), "Bardzo długa ścieżka", "Część programów nie otworzy plików w tym miejscu".into())
            }
        }
        for (root, v) in usb {
            warn(
                if v.len() == 1 { Some(v[0]) } else { None },
                "Cel jest na dysku zewnętrznym",
                format!("{root} to dysk USB. Pliki będą dostępne tylko, gdy jest podłączony"),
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
