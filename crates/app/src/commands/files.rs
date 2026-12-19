//! Polecenia na plikach, które niczego nie zmieniają na dysku, i lista chronionych.
use crate::commands::*;
use std::time::Instant;

impl App {
    pub(crate) fn open_targets(&mut self) {
        for &k in self.targets().iter().take(10) {
            if let Some((d, i)) = self.cx().real(k) {
                let p = self.cx().tree(d).path(i);
                self.later(tr!("Nie otworzyłem", "Could not open"), move || px_plan::open(&p))
            }
        }
    }
    pub(crate) fn explorer(&mut self) {
        if let Some(p) = self.first_path() {
            self.run(Cmd::ExplorerPath(p))
        }
    }
    pub(crate) fn terminal(&mut self) {
        if let Some((d, i)) = self.targets().first().and_then(|&k| self.cx().real(k)) {
            let t = self.cx().tree(d);
            let i = if t.get(i).is_dir() { i } else { t.get(i).parent };
            let p = t.path(i);
            self.err("Terminal", px_plan::open_terminal(&p))
        }
    }
    pub(crate) fn copy_paths(&mut self) {
        let v: Vec<String> = {
            let cx = self.cx();
            self.targets().iter().map(|&k| cx.path(k)).collect()
        };
        let n = v.len() as u64;
        self.ctx.copy_text(v.join("\r\n"));
        self.note(
            &if n == 1 {
                tr!("Ścieżka skopiowana", "Path copied").to_string()
            } else {
                trf!("Skopiowane ścieżki: {n}", "Paths copied: {n}")
            },
            "",
            false,
        )
    }
    pub(crate) fn properties(&mut self) {
        if let Some(p) = self.first_path() {
            self.err(tr!("Właściwości", "Properties"), px_plan::properties(&p))
        }
    }
    pub(crate) fn toggle_protect(&mut self) {
        for (d, i) in self.reals() {
            let p = self.cx().tree(d).path(i);
            if let Some(x) = self.s.protect.iter().position(|q| px_core::norm(q) == px_core::norm(&p)) {
                self.s.protect.remove(x);
            } else {
                self.s.protect.push(p)
            }
        }
        px_plan::set_protected(self.s.protect.clone());
        self.cache.borrow_mut().prot.clear();
        if !self.query.is_empty() {
            self.qwhen = Some(Instant::now())
        }
        self.note(
            tr!("Lista chronionych zmieniona", "Protected list changed"),
            tr!("Zobaczysz ją w ustawieniach, w części Usuwanie.", "See it in Settings, Deleting."),
            false,
        );
    }
}
