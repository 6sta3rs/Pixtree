//! Losowe małe plany na małym drzewie. Po każdym: cała treść gdzieś leży, chyba że objęło ją udane usunięcie,
//! a usunięcie nie rusza, gdy nie udał się ratunek z jego wnętrza. Ziarno jest stałe, więc `cargo test` sprawdza zawsze to samo.
//! Zmienne: PIXTREE_FUZZ (ile planów), PIXTREE_FUZZ_SEED (od którego ziarna), PIXTREE_FUZZ_BIN (co ile planów prawdziwy Kosz,
//! 0 wcale; nigdy przy PIXTREE_TEST_FAR, bo Kosz drugiego dysku może być czyjś), PIXTREE_FUZZ_KILL (ile awarii w osobnym procesie).
mod killed;
mod plans;
mod rest;

use super::*;
use std::collections::{BTreeMap, BTreeSet};

struct Rng(u64);
impl Rng {
    fn n(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n
    }
    fn hit(&mut self, percent: usize) -> bool {
        self.n(100) < percent
    }
}
fn var(k: &str, d: usize) -> usize {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}
/// (ścieżka rzeczywista, treść) każdego pliku, bez wchodzenia w dowiązania.
fn walk(roots: &[&str]) -> BTreeMap<String, String> {
    let (mut out, mut st) = (BTreeMap::new(), roots.iter().map(|r| r.to_string()).collect::<Vec<_>>());
    while let Some(d) = st.pop() {
        for e in fs::read_dir(vp(&d)).into_iter().flatten().flatten() {
            let (p, m) = (format!("{d}\\{}", e.file_name().to_string_lossy()), fs::symlink_metadata(e.path()).unwrap());
            if m.is_symlink() {
                continue;
            } else if m.is_dir() {
                st.push(p)
            } else {
                out.insert(p.clone(), fs::read_to_string(vp(&p)).unwrap_or_else(|e| format!("? {p} {e}")));
            }
        }
    }
    out
}
const NAMES: [&str; 5] = ["a", "b", "c", "RACK-042 cold storage", "d.log"];
struct Case {
    ops: Vec<Op>,
    before: BTreeMap<String, String>,
    link: Option<String>,
}
fn path(r: &mut Rng, t: &T, deep: usize) -> String {
    let mut p = if r.hit(75) { t.0.clone() } else { t.1.clone() };
    for _ in 0..1 + r.n(deep) {
        p += "\\";
        p += NAMES[r.n(NAMES.len())]
    }
    p
}
/// Ta sama ścieżka zapisana inaczej: wielkość liter, krótka nazwa 8.3, przez dowiązanie, z kropką na końcu.
fn alias(r: &mut Rng, p: String, link: &Option<(String, String)>) -> String {
    match r.n(12) {
        0 => p.to_uppercase(),
        1 => p.replace("RACK-042 cold storage", "RACK-0~1"),
        2 | 3 => match link {
            Some((l, to)) if p.starts_with(&format!("{to}\\")) => format!("{l}{}", &p[to.len()..]),
            _ => p,
        },
        4 if r.hit(15) => p + ".",
        5 if r.hit(15) => p.replace('\\', "/"),
        _ => p,
    }
}
fn case(r: &mut Rng, t: &T) -> Case {
    for i in 0..3 + r.n(8) {
        let p = path(r, t, 3);
        // plik nie stanie w miejscu folderu ani pod plikiem
        let _ = fs::create_dir_all(vp(parent(&p).unwrap()));
        let _ = fs::OpenOptions::new().write(true).create_new(true).open(vp(&p)).map(|mut f| {
            use std::io::Write;
            f.write_all(format!("treść {i} {}", "x".repeat(r.n(3) * 5000)).as_bytes()).unwrap()
        });
    }
    let link = r.hit(15).then(|| (t.c("link"), t.c(NAMES[r.n(3)]))).filter(|l| Path::new(&l.1).is_dir());
    if let Some((l, to)) = &link {
        junction(l, to)
    }
    let before = walk(&[&t.0, &t.1]);
    let known: Vec<String> = before.keys().cloned().collect();
    let some = |r: &mut Rng| {
        if known.is_empty() || r.hit(15) {
            return path(r, t, 3);
        }
        // istniejący plik albo któryś folder nad nim
        let mut p = known[r.n(known.len())].clone();
        while r.hit(45) && parent(&p).is_some_and(|q| q.len() > t.0.len().max(t.1.len())) {
            p = parent(&p).unwrap().to_string()
        }
        p
    };
    let mut ops: Vec<Op> = vec![];
    for _ in 0..2 + r.n(6) {
        let src = some(r);
        let kind = [Move, Move, Move, Copy, Rename, Delete, Delete, Delete, NewDir][r.n(9)];
        let dst = match (kind, r.n(4)) {
            (Delete | NewDir, _) => String::new(),
            (_, 0) => some(r),
            (_, 1) if !ops.is_empty() => {
                // cel w celu albo w źródle innej operacji: łańcuchy i zamiany
                let o = &ops[r.n(ops.len())];
                let base = if o.dst.is_empty() || r.hit(50) { o.src.clone() } else { o.dst.clone() };
                if r.hit(50) {
                    base
                } else {
                    format!("{base}\\{}", NAMES[r.n(NAMES.len())])
                }
            }
            (Rename, _) => format!("{}\\{}", parent(&src).unwrap(), NAMES[r.n(NAMES.len())]),
            _ => path(r, t, 3),
        };
        let (src, dst) = (alias(r, src, &link), if dst.is_empty() { dst } else { alias(r, dst, &link) });
        ops.push(op(kind, &src, &dst))
    }
    // większość planów ma ruszyć: odpada to, co i tak zatrzymałoby sprawdzanie
    if r.hit(80) {
        for _ in 0..2 {
            let g = crate::plan::graph(&ops).issues;
            let bad: BTreeSet<usize> =
                g.iter().filter(|i| i.level == Level::Error && i.why != Why::Held).filter_map(|i| i.op).collect();
            let mut k = 0;
            ops.retain(|_| {
                k += 1;
                !bad.contains(&(k - 1)) || r.hit(10)
            })
        }
    }
    Case { ops, before, link: link.map(|l| l.0) }
}
/// Klucze źródła i celu każdej operacji, zanim plan ruszy.
fn keys(ops: &[Op]) -> Vec<(String, String)> {
    ops.iter().map(|o| (plain(&o.src), if o.dst.is_empty() { String::new() } else { plain(&o.dst) })).collect()
}
/// Czy coś zajmuje miejsce usuniętego: takie usunięcie zawsze idzie do Kosza.
fn swaps(ops: &[Op], keys: &[(String, String)]) -> bool {
    let to = |i: usize| if ops[i].kind == NewDir { &keys[i].0 } else { &keys[i].1 };
    let n = ops.len();
    (0..n).filter(|&d| ops[d].kind == Delete).any(|d| (0..n).any(|i| i != d && *to(i) == keys[d].0))
}
fn plain(p: &str) -> String {
    key(p.replace('/', "\\").trim_end_matches('.'))
}
/// Co zniknęło bez pokrycia. `st` puste po awarii: wtedy każde usunięcie mogło się udać.
fn lost(c: &Case, keys: &[(String, String)], st: &[Status], after: &BTreeMap<String, String>) -> Vec<String> {
    let have: BTreeSet<&String> = after.values().collect();
    let ran = |i: usize| {
        c.ops[i].kind == Delete
            && st.get(i).is_none_or(|s| *s == Status::Done || matches!(s, Status::Failed(Why::Part, _)))
    };
    let n = c.ops.len();
    let mut out = vec![];
    for (p, text) in c.before.iter().filter(|x| !have.contains(x.1)) {
        let p = px_core::norm(p);
        let over = |i: usize| px_core::inside(&p, &keys[i].0);
        // najgłębsza operacja, która ten plik zabiera albo kopiuje, rozstrzyga o jego losie
        let ok = (0..n).filter(|&d| ran(d) && over(d)).any(|d| {
            !(0..n).any(|r| {
                matches!(c.ops[r].kind, Move | Rename | Copy)
                    && over(r)
                    && keys[r].0 != keys[d].0
                    && px_core::inside(&keys[r].0, &keys[d].0)
            })
        });
        if !ok {
            out.push(format!("ZGINĄŁ {p}: {}", &text[..text.len().min(12)]))
        }
    }
    // usunięcie ruszyło, choć ratunek z jego wnętrza się nie udał
    for d in (0..n).filter(|&d| ran(d) && !st.is_empty() && c.before.keys().any(|p| px_core::inside(p, &keys[d].0))) {
        for r in (0..n).filter(|&r| st[r] != Status::Done && matches!(c.ops[r].kind, Move | Rename | Copy)) {
            if keys[r].0 != keys[d].0 && px_core::inside(&keys[r].0, &keys[d].0) {
                out.push(format!("usunięcie {d} ruszyło mimo nieudanego ratunku {r}"))
            }
        }
    }
    out
}
fn tell(t: &T, c: &Case, st: &[Status]) -> String {
    let s = |p: &str| {
        p.replace(&t.0, "C").replace(&t.1, "D").replace(&t.0.to_uppercase(), "C^").replace(&t.1.to_uppercase(), "D^")
    };
    let mut o = c.before.iter().map(|(p, x)| format!("  {} = {}\n", s(p), &x[..x.len().min(12)])).collect::<String>();
    if let Some(l) = &c.link {
        o += &format!("  dowiązanie {} -> {}\n", s(l), s(&real(l)))
    }
    for (i, p) in c.ops.iter().enumerate() {
        o += &format!(
            "  {i} {:?} {} -> {}   {}\n",
            p.kind,
            s(&p.src),
            s(&p.dst),
            st.get(i).map_or(String::new(), |x| s(&format!("{x:?}")))
        )
    }
    o
}
