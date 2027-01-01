use super::*;

/// Awaria: osobny proces kończy się nagle w losowym miejscu planu, potem historia i cofnięcie.
#[test]
fn killed_run_loses_nothing() {
    let me = std::env::var("PIXTREE_FUZZ_CHILD").ok();
    if let Some(v) = me {
        let w: Vec<&str> = v.split('|').collect();
        std::env::set_var("PIXTREE_HOME", w[1]);
        let (p, at) = (Plan::load(Path::new(w[0])).unwrap(), w[2].parse::<usize>().unwrap());
        let mut n = 0;
        on_hook(move |_| {
            n += 1;
            if n == at {
                std::process::abort()
            }
        });
        execute(&p, H, &Exec::default());
        std::process::exit(0)
    }
    let (n, seed) = (var("PIXTREE_FUZZ_KILL", 10), var("PIXTREE_FUZZ_SEED", 1));
    let (mut bad, mut died, mut ran) = (0, 0, 0);
    for k in 0..n {
        let id = 1_000_000 + seed + k;
        let mut r = Rng((id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let t = tmp();
        let mut c = case(&mut r, &t);
        c.ops.retain(|o| {
            clean(&o.src).is_ok_and(|x| x == o.src) && (o.dst.is_empty() || clean(&o.dst).is_ok_and(|x| x == o.dst))
        });
        let keys = keys(&c.ops);
        if c.ops.is_empty() || swaps(&c.ops, &keys) {
            continue;
        }
        ran += 1;
        let home = std::env::var("PIXTREE_HOME").unwrap();
        let file = format!("{home}\\kill.filemap");
        fs::create_dir_all(&home).unwrap();
        plan(c.ops.clone()).save(Path::new(&file)).unwrap();
        let old: BTreeSet<u64> = history().iter().map(|e| e.id).collect();
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["killed_run_loses_nothing", "--nocapture", "--test-threads=1"])
            .env("PIXTREE_FUZZ_CHILD", format!("{file}|{home}|{}", 1 + r.n(14)))
            .output()
            .unwrap();
        died += !out.status.success() as usize;
        let mut why = lost(&c, &keys, &[], &walk(&[&t.0, &t.1]));
        for e in history().into_iter().filter(|e| !old.contains(&e.id) && matches!(e.undo, Undo::Steps(_))) {
            let res = undo(e.id);
            why.extend(
                lost(&c, &keys, &[], &walk(&[&t.0, &t.1])).into_iter().map(|x| format!("po cofnięciu {res:?}: {x}")),
            )
        }
        if !why.is_empty() {
            bad += 1;
            eprintln!("AWARIA, ziarno {id}\n{}  => {}\n", tell(&t, &c, &[]), why.join("\n     "))
        }
    }
    eprintln!("awarie: planów {ran}, przerwanych {died}, złych {bad}");
    assert_eq!(bad, 0)
}
