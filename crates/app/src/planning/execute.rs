//! Wykonanie planu i drzewa po nim.
use crate::{model::*, state::*, work::*};
use px_core::{Id, Tree, ROOT};
use px_plan::{Kind, Op, Plan};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

impl App {
    pub(crate) fn execute(&mut self) {
        if self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
            return;
        }
        if self.working() {
            return;
        }
        if self.disks.iter().any(|d| d.job.is_some()) {
            self.note(
                tr!("Trwa skan", "A scan is running"),
                tr!("Wykonaj plan, gdy się skończy.", "Run the plan when it finishes."),
                true,
            );
            return;
        }
        if self.checking || self.dirty {
            self.note(
                tr!("Jeszcze sprawdzam plan", "Still checking the plan"),
                tr!("Spróbuj za chwilę.", "Try again in a moment."),
                false,
            );
            return;
        }
        let (e, _) = self.count_issues();
        if e > 0 || self.plan.ops.is_empty() {
            self.page = Page::Review;
            self.note(
                tr!("Plan ma błędy", "The plan has errors"),
                tr!("Popraw je przed startem.", "Fix them before running."),
                true,
            );
            return;
        }
        // duplikat wolno usunąć tylko wtedy, gdy ani on, ani kopia się nie zmieniły i kopia sama nie znika
        // (lista jest wspólna dla wszystkich planów, tu liczą się tylko wpisy tego)
        let del: HashSet<&str> =
            self.plan.ops.iter().filter(|o| o.kind == Kind::Delete).map(|o| o.src.as_str()).collect();
        let ix = self.plan.index();
        let bad = self
            .s
            .guard
            .iter()
            .filter(|g| del.contains(g.0 .0.as_str()))
            .find(|(a, k)| {
                !same(&a.0, a.1, a.2)
                    || !k.iter().any(|k| same(&k.0, k.1, k.2) && !matches!(ix.state(&k.0), px_plan::State::Delete(_)))
            })
            .map(|x| x.0 .0.clone());
        if let Some(p) = bad {
            self.page = Page::Review;
            return self.note(
                tr!("Duplikat albo jego kopia się zmieniły", "A duplicate or its copy has changed"),
                &trf!(
                    "Wycofaj z planu i poszukaj jeszcze raz: {}",
                    "Remove it from the plan and search again: {}",
                    tail(&p, 44)
                ),
                true,
            );
        }
        let p = Arc::new(px_plan::Exec::default());
        let free = self.disks.iter().enumerate().map(|(i, d)| (d.d.free, self.ov.free_after(i, d.d.free).0)).collect();
        self.exec = Some(ExecJob {
            p: p.clone(),
            plan: self.plan.clone(),
            start: Instant::now(),
            report: None,
            free,
            speed: vec![],
            saved: 0,
        });
        self.page = Page::Exec;
        let (plan, o, trees, roots) = (
            self.plan.clone(),
            px_plan::Opts { hash: self.s.hash, permanent: self.s.permanent },
            self.trees.clone(),
            self.roots(),
        );
        self.bg(move || {
            let r = safe(|| px_plan::execute(&plan, o, &p)).unwrap_or_else(|| px_plan::Report {
                failed: vec![(String::new(), crash().into())],
                ..Default::default()
            });
            let st = p.status.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let went = p.went.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let (left, t) = after_exec(&plan, &st, &went, &trees, &roots);
            Msg::Exec(left, r, t)
        });
    }
    pub fn count_issues(&self) -> (u64, u64) {
        let e = self.issues.iter().filter(|i| i.level == px_plan::Level::Error).count() as u64;
        (e, self.issues.len() as u64 - e)
    }
}
/// Plan bez wykonanych operacji i drzewa po zmianach.
fn after_exec(
    plan: &Plan,
    st: &[px_plan::Status],
    went: &[(usize, String, String)],
    trees: &Trees,
    roots: &[String],
) -> (Plan, Vec<(u8, Arc<Tree>)>) {
    let done: Vec<&Op> = plan.ops.iter().zip(st).filter(|x| *x.1 == px_plan::Status::Done).map(|(o, _)| o).collect();
    let mut touched: HashSet<usize> = HashSet::new();
    let cut_out = |cut: &mut Trees, d: usize, id: Id| {
        if let (Some(t), true) = (&mut cut[d], id != ROOT) {
            Arc::make_mut(t).remove(id)
        }
    };
    // najpierw usunięcia, żeby nie jechały razem z folderem
    let mut cut: Trees = trees.clone();
    for o in done.iter().filter(|o| o.kind == Kind::Delete) {
        for d in seen_in(roots, trees, &o.src) {
            touched.insert(d);
            if let Some(id) = cut[d].as_ref().and_then(|t| t.find(&o.src)) {
                cut_out(&mut cut, d, id)
            }
        }
    }
    let src = cut.clone();
    let mut add: HashMap<usize, (Vec<String>, Vec<(String, usize, Id, bool)>)> = HashMap::new();
    // to, co wyszło z folderu osobno, nie może pojechać też razem z nim
    let mut inner: HashSet<(usize, Id)> = HashSet::new();
    for o in done.iter().filter(|o| o.kind != Kind::Delete) {
        // cel w folderze, który potem sam się przeniósł, pojechał razem z nim
        let to = px_plan::follow(if o.kind == Kind::NewDir { &o.src } else { &o.dst }, true, went.iter());
        let at: Vec<usize> = seen_in(roots, trees, &to).collect();
        touched.extend(&at);
        if o.kind == Kind::NewDir {
            for d in at {
                add.entry(d).or_default().0.push(to.clone())
            }
            continue;
        }
        let copy = o.kind == Kind::Copy;
        // kopia powstała przed innymi zmianami w swoim źródle, więc ma w sobie wszystko
        let from = if copy { trees } else { &src };
        let mut found = None;
        for s in seen_in(roots, trees, &o.src) {
            let Some(id) = from[s].as_ref().and_then(|t| t.find(&o.src)) else { continue };
            found = Some((s, id));
            if !copy {
                touched.insert(s);
                inner.insert((s, id));
            }
        }
        if let Some((s, id)) = found {
            for d in at {
                add.entry(d).or_default().1.push((to.clone(), s, id, copy))
            }
        }
    }
    for &(s, id) in &inner {
        cut_out(&mut cut, s, id)
    }
    let mut out = vec![];
    for d in touched {
        let Some(t) = &cut[d] else { continue };
        let (dirs, list) = add.remove(&d).unwrap_or_default();
        // źródła bierzemy z drzewa sprzed wycięcia, pomijając węzły z własną operacją
        let srcs: Vec<(String, Tree, Id)> = list
            .iter()
            .filter_map(|(p, s, id, copy)| {
                let t = if *copy { trees } else { &src }[*s].as_ref()?;
                let mut sub = part_of(t, *id, &|k| !copy && k != *id && inner.contains(&(*s, k)));
                sub.root = p.clone();
                Some((p.clone(), sub, if t.get(*id).is_dir() { ROOT } else { 1 }))
            })
            .collect();
        let refs: Vec<(String, &Tree, Id)> = srcs.iter().map(|(p, t, i)| (p.clone(), t, *i)).collect();
        let n = if dirs.is_empty() && refs.is_empty() { t.clone() } else { Arc::new(t.graft(&dirs, &refs)) };
        if let Err(e) = n.save(&px_core::store::snapshot_path(&roots[d])) {
            eprintln!("{e}")
        }
        out.push((d as u8, n));
    }
    (plan.left(st, went), out)
}
/// Samo poddrzewo jako osobne drzewo, bez węzłów wskazanych przez `skip`. Plik zostaje węzłem 1.
pub fn part_of(t: &Tree, id: Id, skip: &dyn Fn(Id) -> bool) -> Tree {
    let mut b = px_core::Builder::new(64);
    let n = t.get(id);
    if !n.is_dir() {
        b.push(ROOT, t.name(id), n.size, n.alloc, n.mtime, n.flags);
        return b.finish("X:\\");
    }
    let mut st = vec![(id, ROOT)];
    while let Some((o, p)) = st.pop() {
        for &k in t.kids(o) {
            let x = t.get(k);
            if x.is_gone() || skip(k) {
                continue;
            }
            let d = x.is_dir();
            let i = b.push(p, t.name(k), if d { 0 } else { x.size }, if d { 0 } else { x.alloc }, x.mtime, x.flags);
            if d {
                st.push((k, i))
            }
        }
    }
    b.finish("X:\\")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{op, two};

    #[test]
    fn trees_after_execution() {
        let (roots, trees) = two();
        std::env::set_var("PIXTREE_HOME", std::env::temp_dir().join("pixtree-test-app"));
        let plan = Plan {
            ops: vec![
                op(Kind::Move, "C:\\A\\proj", "D:\\Nowy\\proj"),
                op(Kind::Delete, "C:\\A\\proj\\node_modules", ""),
                op(Kind::Move, "C:\\A\\inne", "D:\\inne2"),
                op(Kind::Move, "C:\\A\\proj\\film.mp4", "C:\\film.mp4"),
            ],
            tasks: vec![],
        };
        use px_plan::Status::*;
        let went = |i: usize| (i, plan.ops[i].src.clone(), plan.ops[i].dst.clone());
        let (left, t) = after_exec(
            &plan,
            &[Done, Done, Failed(px_plan::Why::Other, "x".into()), Done],
            &[went(3), went(0)],
            &trees,
            &roots,
        );
        assert_eq!(left.ops.len(), 1);
        let c = &t.iter().find(|x| x.0 == 0).unwrap().1;
        let d = &t.iter().find(|x| x.0 == 1).unwrap().1;
        assert_eq!((c.get(ROOT).size, d.get(ROOT).size), (107, 10));
        assert!(c.find("C:\\film.mp4").is_some() && c.find("C:\\A\\inne").is_some() && c.find("C:\\A\\proj").is_none());
        assert!(d.find("D:\\Nowy\\proj").is_some() && d.find("D:\\Nowy\\proj\\film.mp4").is_none());
    }
    /// Nowa nazwa w przenoszonym folderze jedzie z nim, kopia ma wszystko, a dodany folder nadąża za dyskiem.
    #[test]
    fn trees_follow_moved_folder() {
        let (mut roots, mut trees) = two();
        std::env::set_var("PIXTREE_HOME", std::env::temp_dir().join("pixtree-test-app"));
        let c = trees[0].clone().unwrap();
        let mut sub = part_of(&c, c.find("C:\\A").unwrap(), &|_| false);
        sub.root = "C:\\A".into();
        roots.push("C:\\A".into());
        trees.push(Some(Arc::new(sub)));
        let plan = Plan {
            ops: vec![
                op(Kind::Rename, "C:\\A\\proj\\film.mp4", "C:\\A\\proj\\kino.mp4"),
                op(Kind::Move, "C:\\A\\proj", "D:\\proj"),
                op(Kind::Copy, "C:\\A\\proj", "D:\\kopia"),
                op(Kind::Delete, "C:\\A\\proj\\node_modules", ""),
            ],
            tasks: vec![],
        };
        let went = |i: usize| (i, plan.ops[i].src.clone(), plan.ops[i].dst.clone());
        let done = [const { px_plan::Status::Done }; 4];
        let (left, t) = after_exec(&plan, &done, &[went(0), went(1)], &trees, &roots);
        let at = |d: u8, p: &str| t.iter().find(|x| x.0 == d).unwrap().1.find(p).is_some();
        assert!(left.ops.is_empty() && at(1, "D:\\proj\\kino.mp4") && !at(1, "D:\\proj\\film.mp4"));
        assert!(at(1, "D:\\kopia\\film.mp4") && at(1, "D:\\kopia\\node_modules\\x.js"));
        assert!(!at(0, "C:\\A\\proj") && !at(2, "C:\\A\\proj") && at(2, "C:\\A\\inne"));
    }
}
