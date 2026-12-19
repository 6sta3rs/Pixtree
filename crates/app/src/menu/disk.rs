//! Menu dysku i karta z jego parametrami.
use super::*;
use super::{items::*, list::place};
use crate::icons::Ic;
use crate::menu::Menu;
use eframe::egui::{self, vec2, Align2, Color32, Pos2, Rect};
use px_core::{fmt_num, fmt_size, ROOT};

pub fn disk_menu(a: &App, d: u8, at: Pos2) -> Menu {
    use Cmd::*;
    let x = &a.disks[d as usize];
    let root = x.d.root.clone();
    let mut v = vec![
        act(Ic::Gauge, "Testuj wydajność…", "Ctrl+B", Bench(vec![root.clone()], true)),
        act(Ic::Scan, "Skanuj ponownie", "F5", Scan(d, None)),
        act(Ic::Folder, "Pokaż w Eksploratorze", "Ctrl+E", ExplorerPath(root.clone())),
        act(Ic::Treemap, "Pokaż treemapę dysku", "M", MapZoom(d, ROOT)),
        act(Ic::Plus, "Nowy folder na dysku", "Ctrl+N", NewDir(Some((d, RKey::Real(ROOT))))),
        Item::Sep,
    ];
    v.extend(bench_info(a, &root));
    v.push(Item::Sep);
    v.push(on(a.shown().len() > 1, act(Ic::Cross, "Zamknij panel dysku", "Ctrl+W", Toggle(d))));
    v.push(act(Ic::File, "Właściwości dysku", "Alt+Enter", Props));
    Menu::new(at, v)
}
pub(crate) fn bench_info(a: &App, root: &str) -> Vec<Item> {
    let i = |l: &str, r: String, c| Item::Info(l.into(), r, c);
    match a.s.bench.get(root).and_then(|b| b.first()) {
        None => vec![Item::Head("Wydajność".into()), i("jeszcze nie mierzona", String::new(), DIM)],
        Some(b) => {
            let mut v = vec![Item::Head(format!("Wydajność, test {}", when(b.when)))];
            for (k, l, c) in [
                (0, "odczyt ciągły", RD),
                (1, "zapis ciągły", WR),
                (2, "odczyt losowy 1 MB", RD),
                (3, "odczyt losowy 64 KB", RD),
            ] {
                v.push(i(l, mbs(b.mbs[k]), c))
            }
            v.push(i("czas dostępu", b.access_ms.map_or("—".into(), |m| format!("{m:.1} ms").replace('.', ",")), WH));
            v
        }
    }
}
pub fn mbs(v: Option<f32>) -> String {
    v.map_or("—".into(), |m| {
        if m >= 100.0 {
            format!("{} MB/s", fmt_num(m.round() as u64))
        } else {
            format!("{m:.1} MB/s").replace('.', ",")
        }
    })
}
/// Parametry dysku: zmierzone prędkości i dane z systemu.
pub fn disk_card(a: &App, p: &egui::Painter, at: Pos2, d: u8) {
    let k = &a.disks[d as usize];
    let mut v: Vec<(String, String, Color32)> = vec![];
    for i in bench_info(a, &k.d.root) {
        if let Item::Info(l, r, c) = i {
            v.push((l, r, c))
        }
    }
    let n = v.len();
    for (l, r) in [
        ("model", k.d.model.clone()),
        ("typ", k.kind()),
        (
            "system plików",
            if k.d.cluster > 0 { format!("{}, klaster {} KB", k.d.fs, k.d.cluster / 1024) } else { k.d.fs.clone() },
        ),
        ("pojemność", fmt_size(k.d.total)),
    ] {
        if !r.is_empty() {
            v.push((l.into(), r, TX))
        }
    }
    let width = v.iter().map(|(a, b, _)| w(a, 12.0) + w(b, 12.0) + 48.0).fold(290.0, f32::max);
    let b = a.s.bench.get(&k.d.root).and_then(|b| b.first()).map(|b| format!("test {}", when(b.when)));
    let h = 34.0 + v.len() as f32 * 18.0 + 14.0 + if b.is_some() { 22.0 } else { 0.0 };
    let r = Rect::from_min_size(place(p.ctx(), at, vec2(width, h)), vec2(width, h));
    boxed(p, r, CARD, EDGE2);
    ic(p, Ic::Drive, r.left() + 19.0, r.top() + 17.0, WH, 1.0);
    tb(p, r.left() + 34.0, r.top() + 17.0, &k.title(), WH, 12.0);
    line(p, r.left() + 1.0, r.top() + 32.0, width - 2.0);
    let mut y = r.top() + 46.0;
    for (i, (l, s, c)) in v.iter().enumerate() {
        if i == n {
            line(p, r.left() + 1.0, y - 7.0, width - 2.0);
            y += 6.0
        }
        t(p, r.left() + 12.0, y, l, DIM, 12.0);
        tr(p, r.right() - 12.0, y, s, *c, 12.0);
        y += 18.0;
    }
    if let Some(b) = b {
        t(p, r.left() + 12.0, y + 3.0, &b, DIM, 11.0);
    }
    let _ = Align2::LEFT_TOP;
}
