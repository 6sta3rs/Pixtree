//! Spłaszczanie drzewa na listę wierszy i wynik szukania.
use crate::model::*;
use px_core::Id;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Sort {
    #[default]
    Size,
    Name,
    Files,
}
#[derive(Clone, Debug)]
pub struct Row {
    pub key: Key,
    pub depth: u16,
    /// które poziomy wyżej mają jeszcze rodzeństwo (pionowe linie)
    pub mask: u128,
    pub last: bool,
    pub open: bool,
    pub exp: bool,
    /// >0: zwinięte "pozostałe mniejsze" w folderze `key`
    pub more: u32,
    pub frac: f32,
    pub size: u64,
    pub files: u64,
}
#[derive(Default)]
pub struct Hits {
    pub ids: HashSet<(u8, Id)>,
    pub up: HashSet<(u8, Id)>,
    pub list: Vec<(u8, Id)>,
    pub prot: HashMap<(u8, Id), String>,
    pub size: u64,
    /// foldery do rozwinięcia, od tych z największymi trafieniami; suma chronionych; ile niechronionych na dysku
    pub show: Vec<(u8, Id)>,
    pub prot_size: u64,
    pub free: HashMap<u8, usize>,
}
pub struct Spec<'a> {
    pub open: &'a HashSet<Key>,
    pub full: &'a HashSet<Key>,
    pub sort: Sort,
    pub asc: bool,
    pub after: bool,
    /// bez miejsc, których jeszcze nie ma
    pub now: bool,
    pub hits: Option<&'a Hits>,
}
pub fn flatten(cx: &Cx, roots: &[Key], s: &Spec) -> Vec<Row> {
    let mut out = vec![];
    for &r in roots {
        if cx.trees.get(r.0 as usize).is_none_or(|t| t.is_none()) || !cx.exists(r) {
            continue;
        }
        let (size, files) = cx.size(r, s.after);
        let open = s.open.contains(&r);
        out.push(Row {
            key: r,
            depth: 0,
            mask: 0,
            last: true,
            open,
            exp: cx.has_kids(r),
            more: 0,
            frac: 1.0,
            size,
            files,
        });
        if open {
            descend(cx, r, 1, 0, size, s, &mut out)
        }
    }
    out
}
fn descend(cx: &Cx, p: Key, depth: u16, mask: u128, total: u64, s: &Spec, out: &mut Vec<Row>) {
    if depth > 120 {
        return;
    }
    let mut v: Vec<(RKey, u64, u64)> = cx
        .kids(p, s.after)
        .into_iter()
        .filter(|k| !s.now || !matches!(k, RKey::Virt(_)))
        .map(|k| {
            let (a, b) = cx.size((p.0, k), s.after);
            (k, a, b)
        })
        .collect();
    match s.sort {
        Sort::Size => v.sort_by_key(|x| std::cmp::Reverse(x.1)),
        Sort::Files => v.sort_by_key(|x| std::cmp::Reverse(x.2)),
        Sort::Name => v.sort_by_cached_key(|x| (!cx.is_dir((p.0, x.0)), cx.name((p.0, x.0)).to_lowercase())),
    }
    if s.asc {
        v.reverse()
    }
    // drobnica (poniżej 0,5 % folderu) zwija się w jeden wiersz, dopóki ktoś go nie kliknie
    let (mut rest, mut rs, mut rf) = (0u32, 0, 0);
    if s.sort == Sort::Size && !s.asc && !s.full.contains(&p) && v.len() > 14 {
        let lim = total / 200;
        let mut i = 0;
        v.retain(|x| {
            i += 1;
            let hit =
                s.hits.is_some_and(|h| cx.real((p.0, x.0)).is_some_and(|r| h.ids.contains(&r) || h.up.contains(&r)));
            let marked = matches!(x.0, RKey::Virt(_))
                || cx.real((p.0, x.0)).is_some_and(|r| cx.ov.mark.contains_key(&r) || cx.ov.part.contains_key(&r));
            let keep = i <= 12 || x.1 >= lim.max(1) && i <= 400 || hit || marked;
            if !keep {
                rest += 1;
                rs += x.1;
                rf += x.2
            }
            keep
        });
    }
    let n = v.len();
    let pct = |x: u64| if total == 0 { 0.0 } else { x as f32 / total as f32 };
    for (i, (k, size, files)) in v.into_iter().enumerate() {
        let key = (p.0, k);
        let last = i + 1 == n && rest == 0;
        let open = s.open.contains(&key);
        out.push(Row { key, depth, mask, last, open, exp: cx.has_kids(key), more: 0, frac: pct(size), size, files });
        if open {
            descend(cx, key, depth + 1, if last { mask } else { mask | 1 << depth }, size, s, out)
        }
    }
    if rest > 0 {
        out.push(Row {
            key: p,
            depth,
            mask,
            last: true,
            open: false,
            exp: false,
            more: rest,
            frac: pct(rs),
            size: rs,
            files: rf,
        })
    }
}
