//! Wyniki: lista dysków, skan, zgoda administratora.
use crate::{model::*, state::*};
use px_core::{Tree, ROOT};
use px_scan::Drive;
use std::sync::{atomic::Ordering::Relaxed, Arc};

impl App {
    pub(crate) fn got_drives(&mut self, v: Vec<Drive>) {
        self.drives_busy = false;
        let b = self.boot.take();
        self.set_drives(v, b.is_some());
        if let Some(x) = b {
            self.restore(x)
        }
    }
    pub(crate) fn got_need_full(&mut self, root: String, auto: bool) {
        let Some(d) = self.disk(&root) else { return };
        self.disks[d as usize].job = None;
        if auto {
            self.disks[d as usize].stale = true
        } else {
            self.scan_cmd(vec![d], None)
        }
    }
    pub(crate) fn got_scan(&mut self, root: String, new: bool, r: Result<Arc<Tree>, String>) {
        let Some(d) = self.disk(&root) else { return };
        let Some(j) = self.disks[d as usize].job.take() else { return }; // w trakcie skanu podłączono inny dysk
        let cancel = j.p.cancel.load(Relaxed);
        if r.is_ok() {
            self.swapped(d)
        }
        let x = &mut self.disks[d as usize];
        match r {
            Ok(mut t) => {
                let gone: Vec<_> = j.gone.iter().filter(|p| !px_plan::exists(p)).filter_map(|p| t.find(p)).collect();
                for &i in gone.iter().filter(|i| **i != ROOT) {
                    Arc::make_mut(&mut t).remove(i)
                }
                let fix = !gone.is_empty() && t.journal.0 == 0;
                (x.stale, x.snap) = (false, true);
                // rozwinięte foldery wracają po ścieżkach, bo numery węzłów są nowe
                let old = self.trees[d as usize].take();
                for v in self.views.values_mut() {
                    if v.sel.len() > 1000 {
                        v.sel.clear()
                    }
                    let mv = |k: Key| -> Option<Key> {
                        match (k, &old) {
                            ((dd, RKey::Real(i)), Some(o)) if dd == d => Some((d, RKey::Real(t.find(&o.path(i))?))),
                            ((_, RKey::Ghost(g, _)), _) if g == d => None,
                            _ => Some(k),
                        }
                    };
                    v.open = v.open.drain().filter_map(mv).collect();
                    v.full = v.full.drain().filter_map(mv).collect();
                    v.sel = v.sel.drain().filter_map(mv).collect();
                    (v.active, v.anchor, v.saved) = (v.active.and_then(mv), None, None);
                }
                let first = old.is_none();
                self.trees[d as usize] = Some(t.clone());
                drop(old);
                let v = self.view(d);
                v.open.insert((d, RKey::Real(ROOT)));
                if first {
                    v.active = Some((d, RKey::Real(ROOT)))
                }
                if fix {
                    self.save_scan(t)
                }
                // zapisany skan od razu dostaje zmiany z dziennika
                if !new {
                    self.refresh(d, true)
                }
            }
            Err(e) => {
                if !cancel {
                    x.err = Some(e.clone());
                    if !new {
                        x.snap = false
                    }
                    if self.trees[d as usize].is_some() {
                        self.note(tr!("Skan się nie udał", "The scan failed"), &e, true)
                    }
                }
            }
        }
        self.dirty = true;
    }
}
