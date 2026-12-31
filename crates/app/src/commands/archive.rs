//! Kompresuj i Wypakuj tutaj: od razu, obok oryginału, który zostaje.
use crate::archive::{Archive, Task};
use crate::commands::*;
use px_core::inside;
use px_plan::Op;

impl App {
    pub(crate) fn archive(&mut self, extract: bool) {
        // plan i usuwanie trafiałyby na pliki otwarte do czytania
        if !self.chosen() || self.working() {
            return;
        }
        let v: Vec<Task> = self.reals().iter().map(|&(d, i)| (self.cx().tree(d).path(i), extract)).collect();
        match self.arc.as_mut().filter(|a| a.runs()) {
            Some(a) => {
                let new = v.into_iter().filter(|t| *t != a.now && !a.queue.contains(t)).collect::<Vec<_>>();
                a.queue.extend(new)
            }
            None => self.arc = Archive::new(v.into()),
        }
    }
    pub(crate) fn archiving(&self) -> bool {
        self.arc.as_ref().is_some_and(|a| a.runs())
    }
    /// Archiwum czyta coś z tych ścieżek albo ma to w kolejce: usuwanie i cofanie muszą poczekać.
    pub(crate) fn archive_needs(&mut self, paths: &[String]) -> bool {
        let Some(a) = self.arc.as_ref().filter(|a| a.runs()) else { return false };
        let hit = |t: &&Task| paths.iter().any(|p| inside(p, &t.0) || inside(&t.0, p));
        let Some((p, _)) = std::iter::once(&a.now).chain(&a.queue).find(hit) else { return false };
        let l = trf!(
            "Używa: {}. Poczekaj na koniec albo je zatrzymaj.",
            "It uses: {}. Wait for it to finish or stop it.",
            tail(p, 40)
        );
        self.note(tr!("Trwa archiwum", "The archive is running"), &l, true);
        true
    }
    /// Spakowane oryginały trafiają do planu, nigdy od razu do Kosza.
    pub(crate) fn plan_originals(&mut self, v: Vec<String>) {
        let del = |src| Op { kind: Kind::Delete, src, dst: String::new(), task: String::new() };
        if !self.warn_protected(&v) && self.edit_plan(|p| p.add_many(v.into_iter().map(del).collect())) {
            self.s.plan_open = true
        }
    }
    /// Co klatkę: odbiera wynik i dokłada go do drzew, gdy nikt inny ich teraz nie podmienia.
    pub(crate) fn archive_tick(&mut self) {
        let idle = !self.deleting && self.exec.as_ref().is_none_or(|e| e.report.is_some());
        let Some(a) = &mut self.arc else { return };
        a.poll();
        if !idle || a.fresh.is_empty() {
            return;
        }
        for p in std::mem::take(&mut a.fresh) {
            let v: Vec<usize> = seen_in(&self.roots(), &self.trees, &p).collect();
            for d in v {
                self.refresh(d as u8, true)
            }
        }
        self.refresh_drives()
    }
}
