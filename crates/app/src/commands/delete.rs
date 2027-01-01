//! Usuwanie od razu: do Kosza albo na stałe.
use crate::commands::*;
use px_core::inside;

impl App {
    pub(crate) fn delete_now(&mut self, forever: bool) {
        // w kolejce czeka się tylko na inne usuwanie: cofanie właśnie oddaje pliki, których pytanie jeszcze nie policzyło
        if !self.chosen() || self.targets().is_empty() || self.del_now.is_none() && self.working() {
            return;
        }
        // wiersz z planu nie jest plikiem: usunięcie go stąd znaczy wycofanie z planu, nigdy skasowanie oryginału
        let real = self.targets().iter().filter(|k| matches!(k.1, RKey::Real(_))).count();
        if real == 0 {
            return self.run(Cmd::PlanRemove);
        }
        if real < self.targets().len() {
            return self.note(
                tr!("Zaznaczone są też miejsca z planu", "The selection includes planned items"),
                tr!("Zaznacz same pliki, które są już na dysku.", "Select only files that are already on disk."),
                true,
            );
        }
        let keep = match self.keepers() {
            Ok(k) => k,
            Err(e) => {
                return self.note(
                    tr!("Zostałby plik bez żadnej kopii", "A file would be left without any copy"),
                    &e,
                    true,
                )
            }
        };
        let mut ids = self.reals();
        let mut paths: Vec<String> = ids.iter().map(|&(d, i)| self.cx().tree(d).path(i)).collect();
        if paths.is_empty() || self.warn_protected(&paths) || self.archive_needs(&paths) {
            return;
        }
        // to, co już się usuwa albo czeka w kolejce, nie trafia tam drugi raz
        let busy: Vec<String> = self
            .del_now
            .iter()
            .flat_map(|n| &n.paths)
            .chain(self.del_queue.iter().flat_map(|j| &j.paths))
            .cloned()
            .collect();
        let ok: Vec<bool> = paths.iter().map(|p| !busy.iter().any(|q| inside(p, q) || inside(q, p))).collect();
        let mut it = ok.iter();
        ids.retain(|_| *it.next().unwrap());
        let mut it = ok.iter();
        paths.retain(|_| *it.next().unwrap());
        if paths.is_empty() {
            return self.note(
                tr!("To już się usuwa", "This is already being deleted"),
                tr!("Jest w trwającym usuwaniu albo w kolejce.", "It is in the current deletion or in the queue."),
                false,
            );
        }
        let was: Vec<(u64, u32)> = if self.page == Page::Dups {
            ids.iter()
                .map(|&(d, i)| {
                    let n = self.cx().tree(d).get(i);
                    (n.size, n.mtime)
                })
                .collect()
        } else {
            vec![]
        };
        let label = match paths.len() {
            1 => paths[0].rsplit('\\').next().unwrap_or(&paths[0]).to_string(),
            n => format!("{n} {}", trn!(n as u64, "element", "elementy", "elementów"; "item", "items")),
        };
        let job = DelJob { ids, paths, forever, epoch: self.epoch, was, keep, label };
        if !self.deleting {
            return self.start_delete(job, true);
        }
        let l = job.label.clone();
        self.del_queue.push_back(job);
        self.note(
            &trf!("W kolejce: {l}", "Queued: {l}"),
            &trf!(
                "Ruszy, gdy skończy się bieżące usuwanie. Czeka: {}.",
                "Starts when the current deletion finishes. Waiting: {}.",
                self.del_queue.len()
            ),
            false,
        );
    }
    /// Następne usuwanie z kolejki, gdy nic innego nie pracuje na plikach.
    pub(crate) fn next_delete(&mut self) {
        if self.deleting || self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
            return;
        }
        if let Some(j) = self.del_queue.pop_front() {
            // bez dymka: ten z wynikiem poprzedniego usuwania ma przycisk Cofnij
            self.start_delete(j, false)
        }
    }
    pub(super) fn start_delete(&mut self, j: DelJob, tell: bool) {
        let DelJob { ids, paths, forever, epoch, was, keep, label } = j;
        if tell {
            self.note(
                if forever {
                    tr!("Usuwam na stałe…", "Deleting permanently…")
                } else {
                    tr!("Przenoszę do Kosza…", "Moving to Recycle Bin…")
                },
                "",
                false,
            );
        }
        self.deleting = true;
        // ze skasowanym dowiązaniem nie byłoby już widać, że plan przez nie coś ratował
        let ties = if self.ties.of(&self.plan.ops) { self.ties.clone() } else { px_plan::Ties::new(&self.plan.ops) };
        self.del_now = Some(DelNow { paths: paths.clone(), label, forever, at: std::time::Instant::now(), ties });
        self.bg(move || {
            // od szukania duplikatów pliki mogły się zmienić
            let bad = keep
                .iter()
                .find(|(_, g)| !g.iter().any(|(p, s, m)| same(p, *s, *m)))
                .map(|x| &x.0)
                .or_else(|| paths.iter().zip(&was).find(|(p, w)| !same(p, w.0, w.1)).map(|x| x.0));
            let no = |e: String| px_plan::Removed { gone: vec![false; paths.len()], id: None, err: Some(e) };
            let r = if let Some(p) = bad {
                no(trf!(
                    "Plik zmienił się albo zniknął: {p}. Poszukaj duplikatów jeszcze raz.",
                    "A file changed or disappeared: {p}. Search for duplicates again."
                ))
            } else {
                safe(|| {
                    if forever {
                        px_plan::delete_forever(&paths, tr!("Ty", "You"))
                    } else {
                        px_plan::recycle(&paths, tr!("Ty", "You"))
                    }
                })
                .unwrap_or_else(|| no(crash().into()))
            };
            Msg::Deleted(epoch, ids, paths, forever, r)
        });
    }
    /// Dla każdej grupy duplikatów, z której coś znika: kopie, które zostają (ścieżka, rozmiar, data).
    #[allow(clippy::type_complexity)]
    pub(crate) fn keepers(&self) -> Result<Vec<(String, Vec<(String, u64, u32)>)>, String> {
        let mut out = vec![];
        let (Page::Dups, Some((d, g))) = (self.page, &self.dups) else { return Ok(out) };
        let (t, ix) = (self.cx().tree(*d), self.plan.index());
        for v in g.iter().filter(|v| v.iter().any(|i| self.dupsel.contains(i))) {
            let k: Vec<_> = v
                .iter()
                .filter(|i| !self.dupsel.contains(i))
                .map(|&i| (t.path(i), t.get(i).size, t.get(i).mtime))
                .filter(|x| !matches!(ix.state(&x.0), px_plan::State::Delete(_)))
                .collect();
            if k.is_empty() {
                return Err(trf!(
                    "{}: pozostałe kopie są zaznaczone albo w planie do usunięcia.",
                    "{}: the other copies are selected or planned for deletion.",
                    t.name(v[0])
                ));
            }
            out.push((k[0].0.clone(), k));
        }
        Ok(out)
    }
}
