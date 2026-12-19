//! Równoległe chodzenie po drzewie.
use px_core::{Id, Node, Tree, LINK};
use rayon::prelude::*;
use std::cmp::Reverse;

/// Wynik gotowy do sortowania: od największego, potem wg numeru
pub(super) type V = Vec<(Reverse<u64>, Id)>;
/// Równoległy `Tree::walk`: duże foldery po kolei, małe poddrzewa na wątkach. Nie wchodzi w dowiązania. Kolejność dowolna.
pub(super) fn par_walk<A: Default + Send>(
    t: &Tree,
    from: Id,
    visit: impl Fn(&mut A, Id, &Node) -> bool + Sync,
) -> Vec<A> {
    let cut = (t.get(from).files / 1024).max(256);
    let (mut a, mut st, mut small) = (A::default(), vec![from], vec![]);
    while let Some(i) = st.pop() {
        let n = t.get(i);
        if n.files < cut {
            small.push(i);
            continue;
        }
        if !n.is_gone() && visit(&mut a, i, n) && n.flags & LINK == 0 {
            st.extend(t.kids(i))
        }
    }
    // paczki o podobnej liczbie plików, inaczej jeden wątek kończy długo po reszcie
    let (mut sum, part) = (0, t.get(from).files as u64 / 256 + 1);
    let packs: Vec<&[Id]> = small
        .chunk_by(|&i, _| {
            sum += t.get(i).files as u64 + 1;
            let go = sum < part;
            if !go {
                sum = 0
            }
            go
        })
        .collect();
    let mut v: Vec<A> = packs
        .into_par_iter()
        .with_max_len(1)
        .map(|c| {
            let mut a = A::default();
            for &i in c {
                t.walk(i, &mut |i, n| visit(&mut a, i, n) && n.flags & LINK == 0)
            }
            a
        })
        .collect();
    v.push(a);
    v
}
