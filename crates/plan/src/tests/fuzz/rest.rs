use super::*;

/// Po cofnięciu użytkownik wykonuje resztę planu. Zwraca, ile usunięć odeszło, i to, co zginęło: oddane przez cofnięcie nie ginie nigdy,
/// a inne tylko przez udane usunięcie, jak w zwykłym planie.
pub(super) fn run_rest(
    rest: &mut Plan,
    id: u64,
    now: BTreeMap<String, String>,
    t: &T,
    to_bin: bool,
) -> (usize, Vec<String>) {
    let back: Vec<String> = undo_brings(id).iter().map(|p| key(p)).collect();
    let was = tell_ops(&rest.ops);
    let n = spare(&mut [&mut *rest], &undo_brings(id))[0].len();
    let (c, e) = (Case { ops: rest.ops.clone(), before: now, link: None }, Exec::default());
    let keys = keys(&c.ops);
    execute(rest, Opts { hash: false, permanent: !to_bin }, &e);
    let after = walk(&[&t.0, &t.1]);
    let have: BTreeSet<&String> = after.values().collect();
    let mut out = if to_bin { vec![] } else { lost(&c, &keys, &e.status.lock().unwrap(), &after) };
    let mine = |p: &str| back.iter().any(|b| px_core::inside(&key(p), b));
    let gone = c.before.iter().filter(|x| !have.contains(x.1) && mine(x.0));
    out.extend(gone.map(|x| format!("oddane i zabrane: {} przez {was}", x.0)));
    (n, out)
}
fn tell_ops(v: &[Op]) -> String {
    v.iter().map(|o| format!("{:?} {} -> {}; ", o.kind, o.src, o.dst)).collect()
}
/// Stop po losowej części planu, cofnięcie (czasem tylko części, czasem dwa razy) i „Wykonaj resztę”.
#[test]
fn undo_then_the_rest_loses_nothing() {
    let (n, seed) = (var("PIXTREE_FUZZ", 150), var("PIXTREE_FUZZ_SEED", 1));
    let (mut ran, mut bad, mut spared, mut part) = (0, 0, 0, 0);
    for k in 0..n {
        let id = 2_000_000 + seed + k;
        let mut r = Rng((id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let t = tmp();
        let mut c = case(&mut r, &t);
        // plik ratowany z folderu, który ma zniknąć: przypadek, w którym cofnięcie spotyka czekające usunięcie
        let deep: Vec<&String> = c.before.keys().filter(|p| parent(p).is_some_and(|q| q.len() > t.1.len())).collect();
        if r.hit(70) && !deep.is_empty() {
            let f = deep[r.n(deep.len())].clone();
            for o in [op(Delete, parent(&f).unwrap(), ""), op(Move, &f, &t.c(&format!("ratunek {k}")))] {
                c.ops.insert(r.n(c.ops.len() + 1), o)
            }
        }
        // zamiany idą do Kosza zawsze, a tu nic nie ma tam trafić
        if swaps(&c.ops, &keys(&c.ops)) {
            continue;
        }
        // usunięcia czekają na ratunek, więc po Stopie to one zwykle zostają
        let now: Vec<bool> = c.ops.iter().map(|o| r.hit(if o.kind == Delete { 15 } else { 85 })).collect();
        let first: Vec<Op> = c.ops.iter().zip(&now).filter(|x| *x.1).map(|x| x.0.clone()).collect();
        let e = Exec::default();
        let Some(u) = execute(&plan(first), Opts { hash: false, permanent: true }, &e).id else { continue };
        let mut done = e.status.lock().unwrap().clone().into_iter();
        let st: Vec<Status> = now.iter().map(|x| if *x { done.next().unwrap() } else { Status::Skipped }).collect();
        // ktoś zajął stare miejsce: wróci tylko część, a drugie cofnięcie odda resztę
        let way = undo_brings(u);
        let busy = (r.hit(25) && !way.is_empty()).then(|| way[r.n(way.len())].clone()).filter(|p| !there(p));
        busy.iter().for_each(|p| put(p, "obce"));
        let mut res = undo(u);
        if let Some(p) = busy.filter(|p| r.hit(50) && Path::new(p).is_file()) {
            fs::remove_file(vp(&p)).unwrap();
            res = undo(u)
        }
        (ran, part) = (ran + 1, part + res.is_err() as usize);
        let mut rest = plan(c.ops.clone()).left(&st, &e.went.lock().unwrap());
        let (gone, why) = run_rest(&mut rest, u, walk(&[&t.0, &t.1]), &t, false);
        spared += (gone > 0) as usize;
        if !why.is_empty() {
            bad += 1;
            eprintln!("RESZTA, ZIARNO {id} ({res:?})\n{}  => {}\n", tell(&t, &c, &st), why.join("\n     "))
        }
    }
    eprintln!("reszta planów: {ran}, z odebranym usunięciem {spared}, po częściowym cofnięciu {part}, złych {bad}");
    assert_eq!(bad, 0)
}
