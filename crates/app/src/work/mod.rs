//! Praca w tle: uruchamianie, wyniki i to, co dzieje się w każdej klatce.
mod messages;
mod results;
mod scan;
mod search;
mod sizes;
mod tick;

pub use messages::Msg;
pub(crate) use sizes::size_line;

use crate::{commands::*, model::*, state::*};
use std::time::Instant;

pub(crate) fn crash() -> &'static str {
    tr!("Błąd programu. Odśwież skan (F5) i sprawdź Historię.", "Program error. Rescan (F5) and check History.")
}
/// Błąd w wątku nie może zablokować okna na zawsze.
pub(crate) fn safe<T>(f: impl FnOnce() -> T) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
}
/// Plik jest taki sam jak przy skanie.
pub(crate) fn same(p: &str, size: u64, mtime: u32) -> bool {
    std::fs::metadata(p).is_ok_and(|x| {
        x.len() == size
            && x.modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .is_none_or(|t| (t.as_secs() as i64 - mtime as i64).abs() <= 2)
    })
}
impl App {
    pub fn bg(&self, f: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
    }
    /// Rzecz, która może czekać na uśpiony dysk: w tle, z komunikatem tylko po błędzie.
    pub(crate) fn later(&self, t: &'static str, f: impl FnOnce() -> Result<(), String> + Send + 'static) {
        self.bg(move || Msg::Note(f().err().map_or(String::new(), |e| format!("{t}: {e}")), true))
    }
    pub(crate) fn err(&mut self, t: &str, r: Result<(), String>) {
        if let Err(e) = r {
            self.note(t, &e, true)
        }
    }
    pub fn note(&mut self, title: &str, text: &str, err: bool) {
        if title.is_empty() {
            return;
        }
        self.toast = Some(Toast {
            title: title.into(),
            text: text.into(),
            btn: None,
            until: Instant::now() + std::time::Duration::from_secs(if err { 10 } else { 5 }),
            err,
        })
    }
    /// Trwa plan albo usuwanie: wtedy nie wolno zmieniać planu, skanować ani usuwać.
    pub(crate) fn working(&mut self) -> bool {
        if self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
            self.note(
                tr!("Trwa wykonywanie planu", "The plan is running"),
                tr!("Poczekaj na koniec albo je zatrzymaj.", "Wait for it to finish or stop it."),
                true,
            );
            return true;
        }
        if self.deleting {
            self.note(
                tr!("Trwa usuwanie albo cofanie", "Deleting or undo in progress"),
                tr!("Spróbuj za chwilę.", "Try again in a moment."),
                true,
            );
            return true;
        }
        false
    }
}
