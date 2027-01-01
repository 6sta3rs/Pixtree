//! Drzewa po wykonaniu planu.
use crate::model::*;
use px_core::{Id, Tree, ROOT};
use px_plan::{Kind, Op, Plan};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Plan bez wykonanych operacji i drzewa po zmianach.
pub(super) fn after_exec(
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
