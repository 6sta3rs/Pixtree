//! Usuwanie od razu: do Kosza albo na stałe.
use crate::commands::*;

impl App {
    pub(crate) fn delete_now(&mut self, forever: bool) {
        if !self.chosen() || self.targets().is_empty() || self.working() {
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
        let ids = self.reals();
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
        let paths: Vec<String> = ids.iter().map(|&(d, i)| self.cx().tree(d).path(i)).collect();
        if paths.is_empty() || self.warn_protected(&paths) {
            return;
        }
        self.note(
            if forever {
                tr!("Usuwam na stałe…", "Deleting permanently…")
            } else {
                tr!("Przenoszę do Kosza…", "Moving to Recycle Bin…")
            },
            "",
            false,
        );
        self.deleting = true;
        let epoch = self.epoch;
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
