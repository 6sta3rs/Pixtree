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
        tr!("Sprawdzaj przy starcie", "Check at startup"),
        tr!("Tylko sprawdza. Instalacja zawsze po Twoim kliknięciu", "Only checks. Installing always needs your click"),
        &[tr!("tak", "yes"), tr!("nie", "no")],
        !a.s.update_check as usize,
    ) {
        a.s.update_check = i == 0
    }
    y += 16.0;
    let (text, color, next) = match &a.upd {
        Idle => (
            tr!("Nowe wersje przychodzą z GitHuba.", "New versions come from GitHub.").to_string(),
            DIM,
            Some((tr!("Sprawdź teraz", "Check now"), Cmd::CheckUpdate)),
        ),
        Checking => (tr!("Sprawdzam…", "Checking…").into(), DIM, None),
        Latest => (
            tr!("Masz najnowszą wersję.", "You have the latest version.").into(),
            TX,
            Some((tr!("Sprawdź ponownie", "Check again"), Cmd::CheckUpdate)),
        ),
        Found(n) => (
            trf!("Jest nowa wersja {}.", "Version {} is available.", update::version(n.build)),
            WH,
            Some((tr!("Pobierz i zainstaluj", "Download and install"), Cmd::InstallUpdate)),
        ),
        Installing(n, _) => (trf!("Pobieram {}…", "Downloading {}…", update::version(*n)), WH, None),
        Ready(n) => (
            trf!(
                "Wersja {} jest zainstalowana. Zadziała po ponownym uruchomieniu.",
                "Version {} is installed. It takes effect after a restart.",
                update::version(*n)
            ),
            WH,
            Some((tr!("Uruchom ponownie", "Restart"), Cmd::Restart)),
        ),
        Failed(e) => (e.clone(), HIT, Some((tr!("Sprawdź ponownie", "Check again"), Cmd::CheckUpdate))),
    };
    tm(p, x, y, &text, color, 12.0, e - x);
    if let Installing(_, total) = a.upd {
        let got = update::downloaded().min(total);
        let f = got as f32 / total.max(1) as f32;
        bar(p, x, y + 24.0, f, WH, 60, 10.0);
        t(
            &p,
            x,
            y + 44.0,
            &trf!("{:.0}%  ·  {} z {}", "{:.0}%  ·  {} of {}", f * 100.0, fmt_size(got), fmt_size(total)),
            DIM,
            11.0,
        );
    }
    if let Some((l, c)) = next {
        if button(ui, r4(x, y + 18.0, 180.0, 28.0), l, None, St::Primary) {
            a.cmds.push(c)
        }
    }
}
