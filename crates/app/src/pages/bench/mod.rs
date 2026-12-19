//! Test wydajności dysków: nazwy testów, kolory i raport.
mod overview;
mod run;

pub(super) use overview::bench;

use crate::menu;
use crate::{state::*, widgets::*};
use eframe::egui::Color32;
use px_tools::TESTS;

/// (nazwa testu, do czego się liczy)
pub(crate) fn tname() -> [(&'static str, &'static str); 6] {
    [
        (tr!("Odczyt ciągły", "Sequential read"), tr!("duże pliki, wideo", "large files, video")),
        (tr!("Zapis ciągły", "Sequential write"), tr!("kopiowanie dużych plików", "copying large files")),
        (tr!("Odczyt losowy 1 MB", "Random read 1 MB"), tr!("średnie pliki", "medium files")),
        (tr!("Odczyt losowy 64 KB", "Random read 64 KB"), tr!("programy, projekty", "apps, projects")),
        (tr!("Odczyt losowy 4 KB", "Random read 4 KB"), tr!("mnóstwo drobnych plików", "lots of small files")),
        (tr!("Zapis losowy 4 KB", "Random write 4 KB"), tr!("node_modules, kompilacja", "node_modules, builds")),
    ]
}
pub(crate) fn rw(i: usize) -> Color32 {
    if matches!(TESTS[i], px_tools::Test::SeqWrite | px_tools::Test::RandWrite4K) {
        WR
    } else {
        RD
    }
}
pub fn bench_report(a: &App) -> String {
    let mut s = String::from(tr!(
        "pixtree, wydajność dysków (MB = 1 000 000 bajtów)\r\n",
        "pixtree, drive speed (MB = 1,000,000 bytes)\r\n"
    ));
    for d in &a.disks {
        for b in a.s.bench.get(&d.d.root).into_iter().flatten() {
            s += &format!("\r\n{} {}\r\ntest {} {}\r\n", d.title(), d.d.model, date(b.when), when(b.when));
            for (i, (n, _)) in tname().iter().enumerate() {
                s += &format!("  {n:<22}{}\r\n", menu::mbs(b.mbs[i]))
            }
            if let Some(m) = b.access_ms {
                s += &format!("  {:<22}{m:.2} ms\r\n", tr!("Czas dostępu 64 KB", "64 KB access time"))
            }
        }
    }
    s
}
