//! Zmiany w planie: zapis, cofanie, nowe cele.
use super::library;
use crate::{model::*, state::*};
use px_core::{inside, ROOT};
use px_plan::{Kind, Op, Plan};

impl App {
    pub(crate) fn save_plan(&mut self) {
        self.dirty = true;
        // plan bez nazwy dostaje ją przy pierwszej zmianie, żeby był na liście planów
        if self.lib.current().is_none() && !self.plan.ops.is_empty() {
            self.lib.active = Some(self.lib.add(tr!("Mój plan", "My plan"), crate::widgets::now()))
        }
        let mut r = self.plan.save(&plan_file());
        if let Some(id) = self.lib.active.clone() {
            let _ = std::fs::create_dir_all(px_core::data_dir().join("plany"));
            r = r.and(self.plan.save(&library::file(&id)));
            if let Some(e) = self.lib.get_mut(&id) {
                e.when = crate::widgets::now();
                e.ops = self.plan.ops.len();
                e.route = library::route(&self.plan)
            }
            r = r.and(self.lib.save())
        }
        if let Err(e) = r {
            self.note(tr!("Nie zapisałem planu", "Could not save the plan"), &e, true)
        }
    }
    pub fn edit_plan(&mut self, f: impl FnOnce(&mut Plan) -> Result<(), String>) -> bool {
        if self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
            self.working();
            return false;
        }
        let old = self.plan.clone();
        if let Err(e) = f(&mut self.plan) {
            self.plan = old;
            self.note(tr!("Tego nie da się dodać do planu", "This cannot be added to the plan"), &e, true);
            return false;
        }
        if old != self.plan {
            self.undo.push(Und::Plan(old));
            self.save_plan();
        }
        true
    }
    pub(crate) fn plan_to(&mut self, kind: Kind, keys: &[Key], dir: &str) {
        // miejsce z planu zmienia cel operacji, prawdziwy plik dostaje nową
        let dir = dir.trim_end_matches('\\').to_string();
        let mut list = vec![];
        for &k in keys {
            let cx = self.cx();
            let name = cx.name(k);
            let to = format!("{dir}\\{name}");
            match k.1 {
                RKey::Virt(h) => {
                    let v = &self.ov.virt[&h];
                    list.push((v.path.clone(), to, true))
                }
                _ => {
                    let (d, i) = cx.real(k).unwrap();
                    if i != ROOT {
                        list.push((self.cx().tree(d).path(i), to, false))
                    }
                }
            }
        }
        let src: Vec<String> = list.iter().filter(|x| !x.2).map(|x| x.0.clone()).collect();
        if kind == Kind::Move && self.warn_protected(&src) {
            return;
        }
        let n = list.len() as u64;
        let ok = self.edit_plan(|p| {
            for (a, b, virt) in list {
                if inside(&dir, &a) {
                    return Err(
                        tr!("Folder nie może trafić do samego siebie.", "A folder cannot go into itself.").into()
                    );
                }
                if virt {
                    retarget(p, &a, &b)
                } else if px_core::norm(&a) == px_core::norm(&b) {
                    p.remove(&a)
                } else {
                    p.add(Op { kind, src: a, dst: b, task: String::new() })?
                }
            }
            Ok(())
        });
        if ok && n > 0 {
            self.note(
                &trf!(
                    "W planie: {n} {} do {}",
                    "In plan: {n} {} to {}",
                    trn!(n, "element", "elementy", "elementów"; "item", "items"),
                    tail(&dir, 40)
                ),
                tr!(
                    "Pliki na dysku się nie ruszają, dopóki nie wykonasz planu.",
                    "Files on disk don't move until you run the plan."
                ),
                false,
            )
        }
        self.s.plan_open |= n > 0 && ok;
    }
}
/// Zmienia cel wszystkich operacji prowadzących do `old` (albo w głąb) na `new`.
pub fn retarget(p: &mut Plan, old: &str, new: &str) {
    for o in &mut p.ops {
        let f = if o.kind == Kind::NewDir { &mut o.src } else { &mut o.dst };
        if !f.is_empty() && inside(f, old) {
            *f = format!(
                "{}{}",
                new.trim_end_matches('\\'),
                &f.trim_end_matches('\\')[old.trim_end_matches('\\').len()..]
            )
        }
    }
    let gone: Vec<String> = p
        .ops
        .iter()
        .filter(|o| o.kind == Kind::Move && px_core::norm(&o.src) == px_core::norm(&o.dst))
        .map(|o| o.src.clone())
        .collect();
    for g in gone {
        p.remove(&g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::op;

    #[test]
    fn retarget_moves_whole_branch() {
        let mut p = Plan {
            ops: vec![
                op(Kind::Move, "C:\\a", "D:\\x\\a"),
                op(Kind::NewDir, "D:\\x\\n", ""),
                op(Kind::Move, "C:\\b", "D:\\xy"),
            ],
            tasks: vec![],
        };
        retarget(&mut p, "D:\\x", "E:\\");
        assert_eq!((p.ops[0].dst.as_str(), p.ops[1].src.as_str(), p.ops[2].dst.as_str()), ("E:\\a", "E:\\n", "D:\\xy"));
    }
}
