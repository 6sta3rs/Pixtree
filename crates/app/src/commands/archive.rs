//! Kompresuj i Wypakuj tutaj: od razu, obok oryginału, który zostaje.
use crate::archive::{Archive, Task};
use crate::commands::*;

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
