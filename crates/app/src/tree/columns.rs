//! Szerokości kolumn: domyślne i przeciągnięte myszą.

#[derive(Clone, Copy)]
pub(crate) struct Cols {
    pub(crate) bar: Option<(f32, usize)>,
    pub(crate) pct: f32,
    pub(crate) size: f32,
    pub(crate) files: Option<f32>,
    pub(crate) plan: Option<f32>,
}
/// Najmniejsze szerokości kolumn: Folder, Udział, Rozmiar, Pliki.
pub(crate) const COL_MIN: [f32; 4] = [160.0, 48.0, 75.0, 60.0];
/// Szerokości przed kolumną Plan; None = kolumny nie ma.
pub(crate) fn widths(c: &Cols) -> [Option<f32>; 4] {
    let b = c.bar.map(|b| b.0);
    [b, b.map(|b| c.pct - b), b.map(|_| c.size - c.pct), c.files.map(|f| f - c.size)]
}
/// Domyślny układ z dodanymi szerokościami `d`, które ustawił użytkownik.
pub(crate) fn cols(width: f32, struct_right: bool, d: [f32; 4]) -> Cols {
    let base = default_cols(width, struct_right);
    if base.bar.is_none() {
        return base;
    } // wąski panel układa się sam
    let was = widths(&base);
    let mut v: [f32; 4] = std::array::from_fn(|i| was[i].map_or(0.0, |x| (x + d[i]).max(COL_MIN[i])));
    // za wąski panel na ustawione szerokości: ściskamy od lewej
    let mut over = v.iter().sum::<f32>() - (width - 40.0);
    for i in 0..4 {
        if was[i].is_some() && over > 0.0 {
            let cut = (v[i] - COL_MIN[i]).clamp(0.0, over);
            v[i] -= cut;
            over -= cut
        }
    }
    let pct = v[0] + v[1];
    let size = pct + v[2];
    let files = was[3].map(|_| size + v[3]);
    let gap = base.plan.map_or(0.0, |p| p - base.files.unwrap_or(base.size));
    Cols {
        bar: Some((v[0], ((v[1] - 47.0) / 5.0).clamp(0.0, 60.0) as usize)),
        pct,
        size,
        files,
        plan: base.plan.map(|_| files.unwrap_or(size) + gap),
    }
}
/// Miejsca podziału w nagłówku: (kolumna po lewej, położenie).
pub(crate) fn dividers(c: &Cols) -> impl Iterator<Item = (usize, f32)> {
    [c.bar.map(|b| b.0 - 8.0), c.bar.map(|_| c.pct + 8.0), c.bar.map(|_| c.size + 8.0), c.files.map(|f| f + 10.0)]
        .into_iter()
        .enumerate()
        .filter_map(|(i, x)| Some((i, x?)))
}
pub(crate) fn default_cols(w: f32, struct_right: bool) -> Cols {
    if struct_right && w > 620.0 {
        return Cols {
            bar: Some((w * 0.38, 11)),
            pct: w * 0.38 + 102.0,
            size: w * 0.38 + 180.0,
            files: None,
            plan: Some(w * 0.38 + 196.0),
        };
    }
    if w > 1000.0 {
        let k = (w - 1440.0).max(0.0) * 0.45;
        Cols {
            bar: Some((520.0 + k, 20)),
            pct: 668.0 + k,
            size: 756.0 + k,
            files: Some(846.0 + k),
            plan: Some(868.0 + k),
        }
    } else if w > 600.0 {
        Cols {
            bar: Some((w * 0.447, 11)),
            pct: w * 0.447 + 102.0,
            size: w * 0.447 + 180.0,
            files: None,
            plan: Some(w * 0.447 + 194.0),
        }
    } else {
        Cols { bar: None, pct: w - 112.0, size: w - 34.0, files: None, plan: None }
    }
}
