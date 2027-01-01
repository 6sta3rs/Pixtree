//! Wynik usuwania: drzewo, plan, duplikaty i Cofnij nadążają za dyskiem.
use crate::{planning::gone_text, state::*, work::*};
use px_core::{fmt_size, inside, Id};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

impl App {
    pub(crate) fn got_deleted(
        &mut self,
        epoch: u64,
        mut ids: Vec<(u8, Id)>,
        paths: Vec<String>,
        forever: bool,
        rm: px_plan::Removed,
    ) {
        self.deleting = false;
        let ties = self.del_now.take().map(|n| n.ties).unwrap_or_default();
        let r = match rm.err {
            Some(e) => Err(e),
            None => Ok(()),
        };
        // drzewo podmienione w trakcie: szukamy po ścieżkach
        let found: Vec<bool> = if epoch == self.epoch {
            vec![true; ids.len()]
        } else {
            ids.iter_mut()
                .zip(&paths)
                .map(|(x, p)| match self.trees[x.0 as usize].as_ref().and_then(|t| t.find(p)) {
                    Some(i) => {
                        x.1 = i;
                        true
                    }
                    None => false,
                })
                .collect()
        };
        let one = paths.first().map(|p| p.rsplit('\\').next().unwrap_or(p).to_string()).unwrap_or_default();
        let size: u64 =
            ids.iter().zip(&found).filter(|x| *x.1).map(|x| x.0).map(|&(d, i)| self.cx().tree(d).get(i).size).sum();
        let mut gone: Vec<_> =
            ids.iter().zip(&found).zip(&rm.gone).filter(|((_, f), g)| **f && **g).map(|((i, _), _)| *i).collect();
        let roots = self.roots();
        for p in paths.iter().zip(&rm.gone).filter(|x| *x.1).map(|x| x.0) {
            // ten sam plik widać też w drugim drzewie, gdy wczytany jest dysk i dodany folder na nim
            for d in crate::model::seen_in(&roots, &self.trees, p) {
                if !gone.iter().any(|g| g.0 as usize == d && self.trees[d].as_ref().is_some_and(|t| t.path(g.1) == *p))
                {
                    gone.extend(self.trees[d].as_ref().and_then(|t| t.find(p)).map(|i| (d as u8, i)))
                }
            }
            // trwający skan mógł przeczytać ten folder przed usunięciem
            for j in self.disks.iter_mut().filter(|x| inside(p, &x.d.root)).filter_map(|x| x.job.as_mut()) {
                j.gone.push(p.clone())
            }
        }
        for &(d, _) in &gone {
            self.disks[d as usize].map.hold = true
        }
        for &(d, i) in &gone {
            if let Some(t) = &mut self.trees[d as usize] {
                Arc::make_mut(t).remove(i)
            }
        }
        let what = if paths.len() == 1 {
            one
        } else {
            format!("{} {}", paths.len(), trn!(paths.len() as u64, "element", "elementy", "elementów"; "item", "items"))
        };
        if let Some(id) = rm.id {
            self.undo.push(Und::History(id, gone.clone()));
            self.undid = false
        }
        match r {
            Ok(()) => {
                let n = if forever {
                    tr!("usunięte na stałe", "permanently deleted")
                } else {
                    tr!("w Koszu", "in Recycle Bin")
                };
                let text = if forever {
                    trf!("zwolnione {}", "{} freed", fmt_size(size))
                } else {
                    trf!(
                        "{} zwolni się po opróżnieniu Kosza",
                        "{} will be freed when Recycle Bin is emptied",
                        fmt_size(size)
                    )
                };
                let btn = rm.id.map(|id| (tr!("Cofnij", "Undo").to_string(), Cmd::HistUndo(id)));
                self.toast = Some(Toast {
                    title: format!("{what}: {n}"),
                    text,
                    btn,
                    until: Instant::now() + std::time::Duration::from_secs(12),
                    err: false,
                });
            }
            Err(e) => self.note(&trf!("Nie wszystko usunięte: {what}", "Not everything was deleted: {what}"), &e, true),
        }
        let del: Vec<&String> = paths.iter().zip(&rm.gone).filter(|x| *x.1).map(|x| x.0).collect();
        if self.plan.ops.iter().any(|o| del.iter().any(|p| inside(&o.src, p))) {
            let old = self.plan.clone();
            self.plan.ops.retain(|o| !del.iter().any(|p| inside(&o.src, p)));
            let mut gone = self.plan.settle_by(&ties);
            if !ties.of(&old.ops) {
                gone.extend(self.plan.settle(&old)) // plan zmienił się w trakcie usuwania
            }
            for u in &mut self.undo {
                if let Und::Plan(p) = u {
                    p.ops.retain(|o| !gone.contains(o))
                }
            }
            // dymek z „Cofnij” zostaje, więc tylko dopisujemy
            if let (Some(t), false) = (&mut self.toast, gone.is_empty()) {
                t.text = format!("{} {}", gone_text(&gone), t.text)
            }
            self.save_plan()
        }
        self.dupsel.clear();
        if let Some((d, g)) = &mut self.dups {
            if let Some(t) = &self.trees[*d as usize] {
                for x in g.iter_mut() {
                    x.retain(|&i| t.alive(i))
                }
                g.retain(|x| x.len() > 1)
            }
        }
        // dysk bez dziennika zmian: zapisany skan trzeba poprawić samemu
        for d in gone.iter().map(|x| x.0).collect::<HashSet<_>>() {
            if let Some(t) = self.trees[d as usize].clone().filter(|t| t.journal.0 == 0) {
                self.save_scan(t)
            }
        }
        (self.types, self.dirty) = (None, true);
        if !self.query.is_empty() {
            self.qwhen = Some(Instant::now())
        }
        self.refresh_drives();
        self.next_delete()
    }
}
