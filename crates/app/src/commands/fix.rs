//! Naprawa planu jednym kliknięciem.
use super::*;
use crate::pages::on_disk;
use px_core::norm;
use px_plan::{exists, key, Op, Plan};
use std::collections::{HashMap, HashSet};

/// Operacje są podane w całości, bo ich numery zmieniają się po każdej edycji. Tej, której już nie ma, naprawa nie rusza.
#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    Drop(Vec<Op>),
    /// tylko te, a usunięcie, które na nie czekało, zostaje: świadoma decyzja po drugim kliknięciu
    Only(Vec<Op>),
    /// cel dostaje wolną nazwę: „nazwa (2)”
    Beside(Vec<Op>),
    /// to, co stoi w miejscu celu, idzie do Kosza
    Swap(Vec<Op>),
    Disk(Vec<Op>, String),
    /// wskazanie źródła albo folderu docelowego w oknie wyboru
    Source(Op),
    Target(Op),
    /// usunięcie od razu i na stałe
    Forever(Vec<Op>),
}
fn target(o: &Op) -> &str {
    if o.kind == Kind::NewDir {
        &o.src
    } else {
        &o.dst
    }
}
/// To, co ma już w planie własną zmianę. Zastąpienie by ją po cichu skasowało. Pyta dysk, więc raz na całą naprawę.
pub(crate) fn taken(ops: &[Op]) -> HashSet<String> {
    ops.iter().map(|o| key(&o.src)).collect()
}
/// Ile zmian trafia w które miejsce i foldery nad tymi miejscami.
fn aims(ops: &[Op]) -> (HashMap<String, usize>, HashSet<String>) {
    let (mut at, mut over) = (HashMap::new(), HashSet::new());
    for t in ops.iter().map(|o| norm(target(o))) {
        over.extend(std::path::Path::new(&t).ancestors().skip(1).map(|u| u.to_string_lossy().into_owned()));
        *at.entry(t).or_insert(0) += 1
    }
    (at, over)
}
/// Pierwsza wolna nazwa obok `path`: ani na dysku, ani w planie.
fn free_name(at: &HashMap<String, usize>, path: &str, file: bool) -> String {
    let (dir, name) = path.rsplit_once('\\').unwrap_or(("", path));
    let (stem, ext) = match name.rfind('.').filter(|&i| file && i > 0) {
        Some(i) => name.split_at(i),
        None => (name, ""),
    };
    let taken = |s: &str| at.contains_key(&norm(s)) || exists(s);
    (2..).map(|n| format!("{dir}\\{stem} ({n}){ext}")).find(|s| !taken(s)).unwrap_or_default()
}
/// Ruch w samym planie; plików nie dotyka.
pub(crate) fn apply(p: &mut Plan, f: &Fix) -> Result<(), String> {
    match f {
        Fix::Drop(v) | Fix::Only(v) => p.ops.retain(|o| !v.contains(o)),
        Fix::Beside(v) => {
            let (mut at, mut over) = aims(&p.ops);
            for o in v {
                let Some(i) = p.ops.iter().position(|x| x == o) else { continue };
                let old = target(o).to_string();
                let new = free_name(&at, &old, std::path::Path::new(&o.src).is_file());
                let n = at.entry(norm(&old)).or_default();
                if *n == 1 && over.contains(&norm(&old)) {
                    // to, co miało trafić do środka, idzie za nową nazwą
                    retarget(p, &old, &new);
                    (at, over) = aims(&p.ops);
                    continue;
                }
                *n = n.saturating_sub(1);
                *at.entry(norm(&new)).or_default() += 1;
                if o.kind == Kind::NewDir {
                    p.ops[i].src = new
                } else {
                    p.ops[i].dst = new
                }
            }
        }
        Fix::Swap(v) => {
            let (mut busy, mut old) = (taken(&p.ops), vec![]);
            for o in v.iter().filter(|o| p.ops.contains(o)) {
                if !busy.insert(key(&o.dst)) {
                    return Err(trf!(
                        "Plan zmienia już to, co tam stoi: {}",
                        "The plan already changes what is there: {}",
                        o.dst
                    ));
                }
                old.push(Op { kind: Kind::Delete, src: o.dst.clone(), dst: String::new(), task: o.task.clone() })
            }
            p.add_many(old)?
        }
        _ => {}
    }
    Ok(())
}
impl App {
    pub(crate) fn fix(&mut self, v: Vec<Fix>) {
        match &v[..] {
            [Fix::Source(o) | Fix::Target(o)] => {
                let to = matches!(v[0], Fix::Target(_));
                // plik czy folder: ze skanu, a gdy skan go nie zna, z rozszerzenia
                let at = self.cx().at(&o.src);
                let ext = std::path::Path::new(&o.src).extension().is_some();
                let file = !to && at.map_or(ext, |k| !self.cx().is_dir(k));
                self.fixing = Some(o.clone());
                self.pick(if to {
                    Pick::Target
                } else if file {
                    Pick::SourceFile
                } else {
                    Pick::Source
                })
            }
            [Fix::Forever(o)] => self.forever(o.clone()),
            [Fix::Disk(o, root)] => {
                let new: Vec<(Op, String)> = o.iter().map(|o| (o.clone(), on_disk(self, o, root))).collect();
                self.edit_plan(|p| {
                    for (o, dst) in new {
                        p.ops.iter_mut().filter(|x| **x == o).for_each(|x| x.dst = dst.clone())
                    }
                    Ok(())
                });
            }
            [Fix::Only(_)] => drop(self.edit(false, |p| apply(p, &v[0]))),
            _ => {
                self.edit_plan(|p| v.iter().try_for_each(|f| apply(p, f)));
            }
        }
    }
    /// Wybrane w oknie źródło (albo folder docelowy, gdy `to`) dla operacji, o którą pytała karta.
    pub(crate) fn fix_picked(&mut self, path: String, to: bool) {
        let Some(o) = self.fixing.take() else { return };
        let name = o.dst.rsplit('\\').next().unwrap_or("").to_string();
        // źródło znalazł użytkownik, więc usunięcie, które na nie czekało, może zostać; stare, którego miejsca już nic nie zajmie, nie
        let gone = self.edit(to, |p| {
            if let Some(x) = p.ops.iter_mut().find(|x| **x == o) {
                if to {
                    x.dst = format!("{}\\{name}", path.trim_end_matches('\\'))
                } else {
                    x.src = path
                }
            }
            Ok(())
        });
        self.tell_gone(&gone.unwrap_or_default())
    }
    /// Kosz tego nie przyjął, a użytkownik potwierdził usunięcie na stałe.
    fn forever(&mut self, v: Vec<Op>) {
        let v: Vec<Op> = v.into_iter().filter(|o| o.kind == Kind::Delete && self.plan.ops.contains(o)).collect();
        let paths: Vec<String> = v.iter().map(|o| o.src.clone()).collect();
        if paths.is_empty() || self.working() || self.warn_protected(&paths) || self.archive_needs(&paths) {
            return;
        }
        let ids: Vec<(u8, Id)> =
            paths.iter().filter_map(|p| self.cx().at(p)).filter_map(|k| self.cx().real(k)).collect();
        if ids.len() != paths.len() {
            return self.note(
                tr!("Najpierw odśwież skan", "Refresh the scan first"),
                tr!("Skan nie zna tego elementu (F5).", "The scan does not know this item (F5)."),
                true,
            );
        }
        let keep = self.s.guard.iter().filter(|g| paths.contains(&g.0 .0)).map(|g| (g.0 .0.clone(), g.1.clone()));
        let label = match &paths[..] {
            [p] => p.rsplit('\\').next().unwrap_or(p).to_string(),
            v => format!("{} {}", v.len(), trn!(v.len() as u64, "element", "elementy", "elementów"; "item", "items")),
        };
        let job = DelJob { ids, keep: keep.collect(), paths, forever: true, epoch: self.epoch, was: vec![], label };
        self.start_delete(job, true)
    }
    /// Wycofuje operacje na tych ścieżkach.
    pub(crate) fn drop_ops(&mut self, v: Vec<String>) {
        self.edit_plan(|q| {
            v.iter().for_each(|s| q.remove(s));
            Ok(())
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{app, op};
    use crate::planning::problems::{checked, stuck, Does};

    fn dir(name: &str) -> String {
        let d = std::env::temp_dir().join(format!("pixtree-fix-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for s in ["a", "b", "old", "decommissioned"] {
            std::fs::create_dir_all(d.join(s)).unwrap();
        }
        // ścieżka bez skróconych nazw 8.3, bo plan takich nie przyjmuje
        std::fs::canonicalize(&d).unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string()
    }
    /// Każdy błąd kończy się przyciskiem, a „Napraw wszystkie” zostawia plan, który może ruszyć, bez nowych usunięć.
    #[test]
    fn every_problem_has_a_way_out() {
        let (_g, mut a) = app();
        let d = dir("all");
        let at = |s: &str| format!("{d}\\{s}");
        std::fs::write(at("a\\x.bak"), "x").unwrap();
        std::fs::write(at("b\\x.bak"), "x").unwrap();
        a.plan.ops = vec![
            op(Kind::Move, &at("a\\x.bak"), &at("same.bak")),
            op(Kind::Copy, &at("b\\x.bak"), &at("same.bak")),
            op(Kind::Move, &at("b"), &at("old")),
            op(Kind::Move, &at("a"), &at("decommissioned\\a")),
            op(Kind::Move, &at("missing"), &at("m")),
            op(Kind::Delete, &at("decommissioned"), ""),
        ];
        a.issues = a.plan.validate(&[]);
        let c = checked(&a.plan.ops, &a.issues);
        let bad: Vec<_> = c.iter().filter(|c| c.bad).collect();
        assert!(bad.len() >= 4 && bad.iter().all(|c| !c.btn.is_empty()), "{bad:?}");
        assert!(bad.iter().all(
            |c| !matches!(&c.btn[0].does, Does::Run(Cmd::Fix(f)) if matches!(f[0], Fix::Swap(_) | Fix::Forever(_)))
        ));
        let before = a.plan.clone();
        let dels = |p: &Plan| p.ops.iter().filter(|o| o.kind == Kind::Delete).count();
        a.undo.clear();
        let all = bad.iter().filter(|c| c.auto).filter_map(|c| match &c.btn[0].does {
            Does::Run(Cmd::Fix(f)) => Some(f.clone()),
            _ => None,
        });
        let all: Vec<Fix> = all.flatten().collect();
        a.run(Cmd::Fix(all));
        assert!(dels(&a.plan) < dels(&before) && a.plan.ops.iter().any(|o| o.dst == at("same (2).bak")));
        assert!(a.plan.ops.iter().any(|o| o.dst == at("old (2)")), "{:?}", a.plan.ops);
        // zostaje tylko to, o czym musi zdecydować człowiek
        assert_eq!(stuck(&a.plan.validate(&[])).len(), 1);
        assert_eq!(a.undo.len(), 1);
        a.undo_last();
        assert_eq!(a.plan, before, "jedno Ctrl+Z cofa wszystko");
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn replacing_goes_through_the_bin_and_removing_a_rescue_removes_the_delete() {
        let (_g, mut a) = app();
        let d = dir("swap");
        let at = |s: &str| format!("{d}\\{s}");
        let o = op(Kind::Move, &at("a"), &at("old"));
        a.plan.ops = vec![o.clone()];
        a.run(Cmd::Fix(vec![Fix::Swap(vec![o.clone()])]));
        assert_eq!(a.plan.ops, [o, op(Kind::Delete, &at("old"), "")]);
        assert!(stuck(&a.plan.validate(&[])).is_empty());
        // element do uratowania ma już inną nazwę: samo usunięcie folderu skasowałoby go
        a.plan.ops = vec![op(Kind::Move, &at("b\\renamed"), &at("r")), op(Kind::Delete, &at("b"), "")];
        a.issues = a.plan.validate(&[]);
        let c = checked(&a.plan.ops, &a.issues);
        assert_eq!((c.len(), c[0].ops.len()), (1, 1));
        assert!(c[0].auto && c[0].btn.iter().filter(|b| b.ask).count() == 1);
        a.run(Cmd::DropOps(vec![at("b\\renamed")]));
        assert!(a.plan.ops.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
