//! Wyniki: wykonany plan i cofnięcie zmiany.
use crate::{
    planning::{gone_text, library::file},
    state::*,
    work::*,
};
use px_core::{Id, Tree, ROOT};
use px_plan::{Kind, Plan, Status};
use std::time::{Duration, Instant};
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
    /// Bramka każdego cofnięcia: żadne usunięcie nie zabierze tego, co ono oddaje. Ani z otwartego planu, ani z tego,
    /// co przywróci Ctrl+Z, ani z planów na liście. Raz przed startem, bo po awarii zostałby sam plan, i raz po końcu.
    pub(crate) fn spare(&mut self, id: u64) {
        let back = px_plan::undo_brings(id);
        let other = self.lib.list.iter().filter(|e| self.lib.active.as_ref() != Some(&e.id)).map(|e| file(&e.id));
        let mut saved: Vec<_> = other.filter_map(|f| Some((Plan::load(&f).ok()?, f))).collect();
        let was: Vec<usize> = saved.iter().map(|x| x.0.ops.len()).collect();
        let mut all = vec![&mut self.plan];
        all.extend(saved.iter_mut().map(|x| &mut x.0));
        let mine = all.len();
        all.extend(self.undo.iter_mut().filter_map(|u| if let Und::Plan(p) = u { Some(p) } else { None }));
        // usunięcie znane już tylko z Ctrl+Z użytkownik sam wcześniej wycofał, więc o nim nie mówimy
        let gone: Vec<_> = px_plan::spare(&mut all, &back).into_iter().take(mine).flatten().collect();
        for ((p, f), n) in saved.iter().zip(was) {
            if p.ops.len() != n {
                self.err(tr!("Nie zapisałem planu", "Could not save the plan"), p.save(f))
            }
        }
        if !gone.is_empty() {
            self.save_plan()
        }
        for o in gone {
            if !self.spared.contains(&o) {
                self.spared.push(o)
            }
        }
        // karty wykonania opisują stan sprzed cofnięcia
        if let Some(e) = &mut self.exec {
            e.cards.clear()
        }
        self.sure = None
    }
    pub(crate) fn got_undone(&mut self, epoch: u64, id: u64, ids: Vec<(u8, Id)>, r: Result<String, String>) {
        if !self.query.is_empty() {
            self.qwhen = Some(Instant::now())
        }
        self.deleting = false;
        // otwarte pytanie o usunięcie mogło policzyć folder, zanim wszystko wróciło
        self.forget_sizes();
        self.hold = 0.0;
        self.spare(id);
        let spared = std::mem::take(&mut self.spared);
        // po nieudanym cofnięciu mogło nie wrócić nic, więc nie twierdzimy, że wróciło
        let why = match r {
            Ok(_) => tr!("Zabrałoby to, co wróciło.", "It would take what came back."),
            Err(_) => tr!("Mogłoby zabrać to, co ma wrócić.", "It could take what is to come back."),
        };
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
        if let (Some(t), false) = (&mut self.toast, spared.is_empty()) {
            t.text = format!("{}. {why} {}", gone_text(&spared), t.text).trim_end().into();
            t.until += Duration::from_secs(10)
        }
        self.hist = px_plan::history();
        (self.types, self.dirty) = (None, true);
        self.next_delete()
    }
}
