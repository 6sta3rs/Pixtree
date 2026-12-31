//! Polecenia dopisujące do planu i wycofujące z niego.
use crate::commands::*;
use px_core::inside;
use px_plan::{Kind, Op};
use std::collections::{HashMap, HashSet};

impl App {
    pub(crate) fn plan_targets(&mut self, k: Kind, dir: String) {
        let t = self.targets();
        self.plan_to(k, &t, &dir);
        self.hush()
    }
    /// Zmianę widać już w panelu planu albo w szkicu Struktury: dymek „W planie…” tylko by je zasłaniał.
    pub(crate) fn hush(&mut self) {
        let seen = self.page == Page::Tree && !self.map_full || self.page == Page::Struct;
        self.toast.take_if(|t| seen && !t.err);
    }
    pub(crate) fn drag_to(&mut self, keys: Vec<Key>, to: Key) {
        let cx = self.cx();
        let to = if cx.is_dir(to) { to } else { cx.parent(to).unwrap_or(to) };
        let dir = cx.path(to);
        self.plan_to(Kind::Move, &keys, &dir);
        self.hush();
        for v in [to.0, self.focus] {
            if let Some(w) = self.views.get_mut(&v) {
                w.open.insert(to);
            }
        }
    }
    pub(crate) fn set_disk(&mut self, i: usize, root: String) {
        let Some(op) = self.plan.ops.get(i).cloned() else { return };
        let dst = crate::pages::on_disk(self, &op, &root);
        self.edit_plan(|p| {
            p.ops[i].dst = dst;
            Ok(())
        });
    }
    pub(crate) fn plan_delete(&mut self) {
        if !self.chosen() {
            return;
        }
        if self.targets().iter().any(|k| !matches!(k.1, RKey::Real(_))) {
            return self.run(Cmd::PlanRemove);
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
        // pilnujemy, żeby w chwili wykonania planu kopia nadal istniała
        if let (false, Some((d, g))) = (keep.is_empty(), &self.dups) {
            let t = self.trees[*d as usize].as_ref().unwrap();
            let kept: HashMap<&str, &Vec<_>> = keep.iter().map(|k| (k.0.as_str(), &k.1)).collect();
            let mut new = vec![];
            for v in g.iter().filter(|v| v.iter().any(|i| self.dupsel.contains(i))) {
                let Some(k) = v.iter().filter(|i| !self.dupsel.contains(i)).find_map(|&i| kept.get(t.path(i).as_str()))
                else {
                    continue;
                };
                for &i in v.iter().filter(|i| self.dupsel.contains(i)) {
                    new.push(((t.path(i), t.get(i).size, t.get(i).mtime), (*k).clone()))
                }
            }
            let had: HashSet<&str> = new.iter().map(|x| x.0 .0.as_str()).collect();
            self.s.guard.retain(|x| !had.contains(x.0 .0.as_str()));
            self.s.guard.append(&mut new);
            self.s.save();
        }
        let v: Vec<String> = self.reals().iter().map(|&(d, i)| self.cx().tree(d).path(i)).collect();
        if v.is_empty() || self.warn_protected(&v) {
            return;
        }
        if self.page != Page::Dups {
            self.s.guard.retain(|g| !v.contains(&g.0 .0))
        } // świadome usunięcie z drzewa
        let del: HashSet<String> =
            self.plan.ops.iter().filter(|o| o.kind == Kind::Delete).map(|o| px_core::norm(&o.src)).collect();
        let all = v.iter().all(|p| del.contains(&px_core::norm(p)));
        self.edit_plan(|p| {
            if all {
                let v: HashSet<String> = v.iter().map(|x| px_core::norm(x)).collect();
                p.ops.retain(|o| !v.contains(&px_core::norm(&o.src)));
                Ok(())
            } else {
                p.add_many(
                    v.into_iter()
                        .map(|x| Op { kind: Kind::Delete, src: x, dst: String::new(), task: String::new() })
                        .collect(),
                )
            }
        });
        self.s.plan_open = true;
    }
    pub(crate) fn plan_drop(&mut self, p: String) {
        self.edit_plan(|q| {
            q.remove(&p);
            Ok(())
        });
    }
    pub(crate) fn plan_remove(&mut self) {
        let cx = self.cx();
        let mut v: Vec<String> = vec![];
        for &k in self.targets().iter() {
            match k.1 {
                RKey::Virt(h) => {
                    let p = self.ov.virt[&h].path.clone();
                    v.extend(
                        self.plan
                            .ops
                            .iter()
                            .filter(|o| {
                                inside(if o.kind == Kind::NewDir { &o.src } else { &o.dst }, &p) && !o.dst.is_empty()
                                    || o.kind == Kind::NewDir && inside(&o.src, &p)
                            })
                            .map(|o| o.src.clone()),
                    )
                }
                _ => {
                    if let Some((d, i)) = cx.real(k) {
                        let t = cx.tree(d);
                        if let Some((o, _)) = self.ov.op_of(t, d, i) {
                            v.push(self.plan.ops[o].src.clone())
                        } else {
                            let p = t.path(i);
                            v.extend(self.plan.ops.iter().filter(|o| inside(&o.src, &p)).map(|o| o.src.clone()))
                        }
                    }
                }
            }
        }
        self.edit_plan(|p| {
            for x in v {
                p.remove(&x)
            }
            Ok(())
        });
    }
    pub(crate) fn plan_clear(&mut self) {
        self.edit_plan(|p| {
            p.ops.clear();
            Ok(())
        });
        self.note(tr!("Plan wyczyszczony", "Plan cleared"), tr!("Ctrl+Z przywraca.", "Ctrl+Z restores it."), false)
    }
    pub(crate) fn plan_check(&mut self) {
        self.dirty = true;
        self.run(Cmd::Page(Page::Review))
    }
    pub(crate) fn skip_failed(&mut self) {
        if let Some(r) = self.exec.as_ref().and_then(|e| e.report.as_ref()) {
            let f: Vec<String> = r.0.failed.iter().map(|x| x.0.clone()).collect();
            self.edit_plan(|p| {
                for x in f {
                    p.remove(&x)
                }
                Ok(())
            });
        }
        if let Some(e) = &mut self.exec {
            if let Some(r) = &mut e.report {
                r.0.failed.clear()
            }
        }
    }
}
