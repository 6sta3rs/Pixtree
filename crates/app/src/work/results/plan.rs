//! Wyniki: wykonany plan i cofnięcie zmiany.
use crate::{state::*, work::*};
use px_core::{Id, Tree, ROOT};
use px_plan::Plan;
use std::sync::Arc;
use std::time::Instant;

impl App {
    pub(crate) fn got_exec(&mut self, left: Plan, rep: px_plan::Report, trees: Vec<(u8, Arc<Tree>)>) {
        if let Some(e) = &mut self.exec {
            e.report = Some((rep.clone(), e.start.elapsed().as_secs_f32()))
        }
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
        self.save_plan();
        self.page = Page::Result;
        self.refresh_drives();
    }
    pub(crate) fn got_undone(&mut self, epoch: u64, id: u64, ids: Vec<(u8, Id)>, r: Result<(), String>) {
        if !self.query.is_empty() {
            self.qwhen = Some(Instant::now())
        }
        self.deleting = false;
        let ids = if epoch == self.epoch { ids } else { vec![] };
        match r {
            Ok(()) => {
                if ids.is_empty() {
                    for d in self.shown() {
                        if self.trees[d as usize].is_some() {
                            self.refresh(d, true)
                        }
                    }
                }
                for (d, i) in ids {
                    if let Some(t) = &mut self.trees[d as usize] {
                        Arc::make_mut(t).restore(i)
                    }
                }
                self.note(tr!("Cofnięte", "Undone"), "", false);
                self.refresh_drives()
            }
            Err(e) => {
                if !ids.is_empty() {
                    self.undo.push(Und::History(id, ids))
                }
                self.note(tr!("Nie udało się cofnąć", "Could not undo"), &e, true)
            }
        }
        self.hist = px_plan::history();
        (self.types, self.dirty) = (None, true);
        self.next_delete()
    }
}
