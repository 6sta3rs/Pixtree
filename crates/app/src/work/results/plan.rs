//! Wyniki: wykonany plan i cofnięcie zmiany.
use crate::{state::*, work::*};
use px_core::{Id, Tree, ROOT};
use px_plan::{Kind, Plan, Status};
use std::time::Instant;
use std::{collections::HashSet, sync::Arc};

impl App {
    pub(crate) fn got_exec(&mut self, left: Plan, rep: px_plan::Report, trees: Vec<(u8, Arc<Tree>)>) {
        if let Some(e) = &mut self.exec {
            e.report = Some((rep.clone(), e.start.elapsed().as_secs_f32()));
            let st = e.p.status.lock().unwrap_or_else(|e| e.into_inner());
            let gone: HashSet<&str> = e
                .plan
                .ops
                .iter()
                .zip(st.iter())
                .filter(|(o, s)| o.kind == Kind::Delete && **s == Status::Done)
                .map(|(o, _)| o.src.as_str())
                .collect();
            self.s.guard.retain(|g| !gone.contains(g.0 .0.as_str()))
        }
        self.learn();
        for (d, t) in trees {
            self.swapped(d);
            self.trees[d as usize] = Some(t);
            for v in self.views.values_mut() {
                v.open.retain(|k| k.0 != d || matches!(k.1, RKey::Real(ROOT)));
                v.full.retain(|k| k.0 != d);
                v.sel.clear();
                v.active = None;
            }
            self.view(d).active = Some((d, RKey::Real(ROOT)));
        }
        self.toast = None;
        self.plan = left;
        self.undo.clear();
        self.undid = false;
        // Ctrl+Z zaraz po wykonaniu cofa to, co da się cofnąć
        self.undo.extend(rep.id.map(|id| Und::History(id, vec![])));
        self.save_plan();
        self.page = Page::Result;
        self.refresh_drives();
    }
    /// Wszystkie wczytane drzewa, także dysków, których teraz nie widać.
    fn refresh_loaded(&mut self) {
        for d in 0..self.disks.len() {
            if self.trees[d].is_some() {
                self.refresh(d as u8, true)
            }
        }
    }
    pub(crate) fn got_undone(&mut self, epoch: u64, id: u64, ids: Vec<(u8, Id)>, r: Result<String, String>) {
        if !self.query.is_empty() {
            self.qwhen = Some(Instant::now())
        }
        self.deleting = false;
        let ids = if epoch == self.epoch { ids } else { vec![] };
        match r {
            Ok(note) => {
                self.undo.retain(|u| !matches!(u, Und::History(i, _) if *i == id));
                if let Some(e) = &mut self.exec {
                    e.undone |= e.report.as_ref().is_some_and(|r| r.0.id == Some(id))
                }
                if ids.is_empty() {
                    self.refresh_loaded()
                }
                for (d, i) in ids {
                    if let Some(t) = &mut self.trees[d as usize] {
                        Arc::make_mut(t).restore(i)
                    }
                }
                self.note(tr!("Cofnięte", "Undone"), &note, false);
                self.refresh_drives()
            }
            Err(e) => {
                // część mogła już wrócić
                self.refresh_loaded();
                self.note(tr!("Nie udało się cofnąć", "Could not undo"), &e, true)
            }
        }
        self.hist = px_plan::history();
        (self.types, self.dirty) = (None, true);
        self.next_delete()
    }
}
