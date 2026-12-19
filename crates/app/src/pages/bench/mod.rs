//! Test wydajności dysków: nazwy testów, kolory i raport.
mod overview;
mod run;

pub(super) use overview::bench;

use crate::menu;
use crate::{state::*, widgets::*};
use eframe::egui::Color32;
use px_tools::TESTS;

pub(crate) const TNAME: [(&str, &str); 6] = [
    ("Odczyt ciągły", "duże pliki, wideo"),
    ("Zapis ciągły", "kopiowanie dużych plików"),
    ("Odczyt losowy 1 MB", "średnie pliki"),
    ("Odczyt losowy 64 KB", "programy, projekty"),
    ("Odczyt losowy 4 KB", "mnóstwo drobnych plików"),
    ("Zapis losowy 4 KB", "node_modules, kompilacja"),
];
pub(crate) fn rw(i: usize) -> Color32 {
    if matches!(TESTS[i], px_tools::Test::SeqWrite | px_tools::Test::RandWrite4K) {
        WR
    } else {
        RD
    }
}
pub fn bench_report(a: &App) -> String {
    let mut s = String::from("pixtree, wydajność dysków (MB = 1 000 000 bajtów)\r\n");
    for d in &a.disks {
        for b in a.s.bench.get(&d.d.root).into_iter().flatten() {
            s += &format!("\r\n{} {}\r\ntest {} {}\r\n", d.title(), d.d.model, date(b.when), when(b.when));
            for (i, (n, _)) in TNAME.iter().enumerate() {
                s += &format!("  {n:<22}{}\r\n", menu::mbs(b.mbs[i]))
            }
            if let Some(m) = b.access_ms {
                s += &format!("  {:<22}{m:.2} ms\r\n", "Czas dostępu 64 KB")
            }
        }
    }
    s
}
