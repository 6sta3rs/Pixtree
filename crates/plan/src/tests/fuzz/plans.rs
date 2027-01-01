use super::{rest::run_rest, *};

/// Usterki w trakcie: blokady plików, błąd programu, stop, pauza.
fn trouble(r: &mut Rng, e: &Arc<Exec>, c: &Case) -> Vec<fs::File> {
    let mut held = vec![];
    if r.hit(25) {
        let k: Vec<&String> = c.before.keys().collect();
        if !k.is_empty() {
            held.extend(fs::OpenOptions::new().read(true).share_mode(1).open(vp(k[r.n(k.len())])))
        }
    }
    let (mut at, what, e, mut n) = (r.n(60), r.n(9), e.clone(), 0);
    // cel ratunku z usuwanego folderu, a gdy takiego nie ma, którykolwiek
    let (dels, moves): (Vec<&Op>, Vec<&Op>) = c.ops.iter().filter(|o| o.kind != NewDir).partition(|o| o.kind == Delete);
    let saves = moves.iter().filter(|o| dels.iter().any(|d| px_core::inside(&key(&o.src), &key(&d.src))));
    let to = saves.chain(&moves).next().map(|o| o.dst.clone());
    if what > 3 {
        at %= 4
    }
    let late = c.before.keys().nth(r.n(c.before.len().max(1))).cloned();
    on_hook(move |s| {
        // „bajty” woła Windows w trakcie kopiowania, a tam błąd programu zakończyłby proces
        n += (s != "bajty") as usize;
        if n != at + 1 || s == "bajty" {
            return;
        }
        match what {
            0 => e.stop.store(true, Relaxed),
            1 => panic!("celowy błąd w teście"),
            2 => {
                e.pause.store(true, Relaxed);
                let e = e.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(60));
                    e.pause.store(false, Relaxed)
                });
            }
            // ktoś trzyma plik przez chwilę
            3 => {
                if let Some(f) =
                    late.as_ref().and_then(|p| fs::OpenOptions::new().read(true).share_mode(1).open(vp(p)).ok())
                {
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(30));
                        drop(f)
                    });
                }
            }
            // ktoś zajął cel; taki plik, inaczej niż trzymany, da się potem usunąć, więc widać usunięcie mimo nieudanego ratunku
            4..=6 => {
                if let Some(p) = &to {
                    let _ = fs::OpenOptions::new().write(true).create_new(true).open(vp(p));
                }
            }
            _ => {}
        }
    });
    held
}
/// Leży w Koszu samo albo w którymś folderze nad sobą.
fn binned(p: &str, t: &T) -> bool {
    let over = ups(p).take_while(|u| u.len() > t.0.len().min(t.1.len()));
    std::iter::once(p).chain(over).any(|x| in_bin(x, 0, u64::MAX).is_some())
}
#[test]
fn random_plans_never_lose_a_file() {
    std::panic::set_hook(Box::new(|i| {
        if !i.to_string().contains("celowy") {
            eprintln!("{i}")
        }
    }));
    let (n, seed) = (var("PIXTREE_FUZZ", 150), var("PIXTREE_FUZZ_SEED", 1));
    let bin = if far().is_some() { 0 } else { var("PIXTREE_FUZZ_BIN", 10) };
    let (mut ran, mut bad, mut sum, mut undone, mut more) = (0, 0, [0usize; 4], 0, 0);
    let mut kinds = BTreeMap::<String, usize>::new();
    for k in 0..n {
        let id = seed + k;
        let mut r = Rng((id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let t = tmp();
        let c = case(&mut r, &t);
        let keys = keys(&c.ops);
        let to_bin = bin > 0 && k % bin == 0;
        // zamiany idą do Kosza zawsze, więc bez zgody na Kosz takiego planu nie próbujemy
        if !to_bin && swaps(&c.ops, &keys) {
            continue;
        }
        ran += 1;
        LANES.store(1 + r.n(4), Relaxed);
        let e = Arc::new(Exec::default());
        let held = trouble(&mut r, &e, &c);
        let (e2, p, o) = (e.clone(), plan(c.ops.clone()), Opts { hash: r.hit(50), permanent: !to_bin });
        let h = std::thread::spawn(move || execute(&p, o, &e2));
        let t0 = std::time::Instant::now();
        while !h.is_finished() {
            if t0.elapsed().as_secs() > 90 {
                eprintln!("ZAWIESZENIE, ziarno {id}\n{}{:?}", tell(&t, &c, &e.status.lock().unwrap()), e.now());
                std::process::exit(3)
            }
            std::thread::sleep(std::time::Duration::from_millis(1))
        }
        let rep = h.join().unwrap();
        unhook();
        drop(held);
        let st = e.status.lock().unwrap().clone();
        let after = walk(&[&t.0, &t.1]);
        let mut why = if to_bin { vec![] } else { lost(&c, &keys, &st, &after) };
        let left =
            |x: &BTreeMap<String, String>| x.keys().filter(|p| p.contains(".pixtree-")).cloned().collect::<Vec<_>>();
        // Po błędzie programu w trakcie usuwania zostają resztki, o których mówi dziennik. Niepełna kopia nie zostaje nigdy.
        let panic = e.log.lock().unwrap().iter().any(|l| l.1.contains("błąd programu"));
        let half =
            |o: &Op, s: &Status| o.kind == Delete && matches!(s, Status::Failed(_, m) if m.contains("błąd programu"));
        let half = c.ops.iter().zip(&st).any(|(o, s)| half(o, s));
        why.extend(
            left(&after).into_iter().filter(|p| !panic || p.contains(".pixtree-part")).map(|p| format!("resztka {p}")),
        );
        if e.done.load(Relaxed) > e.total.load(Relaxed) || !e.lanes.lock().unwrap().is_empty() {
            why.push(format!("liczniki {} z {}", e.done.load(Relaxed), e.total.load(Relaxed)))
        }
        // bez usuwania na stałe cofnięcie oddaje układ sprzed planu; kopie i nowe foldery zostają
        let forever = c
            .ops
            .iter()
            .zip(&st)
            .any(|(o, s)| o.kind == Delete && *s != Status::Skipped && !matches!(s, Status::Failed(..)));
        if let Some(u) = rep.id {
            let res = undo(u);
            let now = walk(&[&t.0, &t.1]);
            let mut rest = plan(c.ops.clone()).left(&st, &e.went.lock().unwrap());
            if to_bin || !forever {
                undone += 1;
                // udane cofnięcie oddaje wszystko na miejsce. Po błędzie (ktoś zajął miejsce) albo po błędzie programu
                // w połowie usuwania treść ma być gdziekolwiek, choćby dalej w Koszu
                let low: BTreeMap<String, &String> = now.iter().map(|(p, x)| (px_core::norm(p), x)).collect();
                for (p, x) in &c.before {
                    let ok = low.get(&px_core::norm(p)) == Some(&x)
                        || (res.is_err() || half) && (now.values().any(|y| y == x) || to_bin && binned(p, &t));
                    if !ok {
                        why.push(format!("po cofnięciu brak {p} ({res:?})"))
                    }
                }
            }
            more += !rest.ops.is_empty() as usize;
            why.extend(run_rest(&mut rest, u, now, &t, to_bin).1.into_iter().map(|x| format!("„Wykonaj resztę”: {x}")))
        }
        for s in &st {
            let x = match s {
                Status::Done => 0,
                Status::Failed(w, _) => {
                    *kinds.entry(format!("{w:?}")).or_default() += 1;
                    1
                }
                Status::Skipped => 2,
                _ => {
                    why.push("operacja bez wyniku".into());
                    3
                }
            };
            sum[x] += 1;
        }
        if !why.is_empty() {
            bad += 1;
            if bad <= 25 {
                eprintln!(
                    "ZIARNO {id} (tory {}, Kosz {to_bin})\n{}  => {}\n",
                    LANES.load(Relaxed),
                    tell(&t, &c, &st),
                    why.join("\n     ")
                )
            }
        }
        if to_bin {
            sweep(&t)
        }
        drop(t)
    }
    eprintln!("planów {ran} z {n}, złych {bad}, operacje [udane, nieudane, pominięte, bez wyniku] {sum:?}, cofnięte {undone}, z resztą {more}, powody {kinds:?}");
    assert_eq!(bad, 0)
}
