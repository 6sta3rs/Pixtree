//! Zakładka Aktualizacje.
use super::*;
use eframe::egui::{Painter, Ui};
use px_core::fmt_size;

pub(super) fn tab(a: &mut App, ui: &Ui, p: &Painter, x: f32, e: f32, mut y: f32) {
    let opt = options(p, x, e);
    use crate::system::update::{self, State::*};
    tb(p, x, y, &format!("pixtree {}", update::version(update::current())), WH, 13.0);
    y += 26.0;
    if let Some(i) = opt(
        ui,
        &mut y,
        "Sprawdzaj przy starcie",
        "Tylko sprawdza. Instalacja zawsze po Twoim kliknięciu",
        &["tak", "nie"],
        !a.s.update_check as usize,
    ) {
        a.s.update_check = i == 0
    }
    y += 16.0;
    let (text, color, next) = match &a.upd {
        Idle => ("Nowe wersje przychodzą z GitHuba.".to_string(), DIM, Some(("Sprawdź teraz", Cmd::CheckUpdate))),
        Checking => ("Sprawdzam…".into(), DIM, None),
        Latest => ("Masz najnowszą wersję.".into(), TX, Some(("Sprawdź ponownie", Cmd::CheckUpdate))),
        Found(n) => (
            format!("Jest nowa wersja {}.", update::version(n.build)),
            WH,
            Some(("Pobierz i zainstaluj", Cmd::InstallUpdate)),
        ),
        Installing(n, _) => (format!("Pobieram {}…", update::version(*n)), WH, None),
        Ready(n) => (
            format!("Wersja {} jest zainstalowana. Zadziała po ponownym uruchomieniu.", update::version(*n)),
            WH,
            Some(("Uruchom ponownie", Cmd::Restart)),
        ),
        Failed(e) => (e.clone(), HIT, Some(("Sprawdź ponownie", Cmd::CheckUpdate))),
    };
    tm(p, x, y, &text, color, 12.0, e - x);
    if let Installing(_, total) = a.upd {
        let got = update::downloaded().min(total);
        let f = got as f32 / total.max(1) as f32;
        bar(p, x, y + 24.0, f, WH, 60, 10.0);
        t(&p, x, y + 44.0, &format!("{:.0}%  ·  {} z {}", f * 100.0, fmt_size(got), fmt_size(total)), DIM, 11.0);
    }
    if let Some((l, c)) = next {
        if button(ui, r4(x, y + 18.0, 180.0, 28.0), l, None, St::Primary) {
            a.cmds.push(c)
        }
    }
}
