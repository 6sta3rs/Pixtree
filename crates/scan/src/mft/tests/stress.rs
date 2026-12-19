use super::volume::{image, run};
use super::*;

/// Sam koszt procesora przy 4 mln rekordów: cargo test --release -p px-scan -- --ignored --nocapture cpu
#[test]
#[ignore]
fn cpu() {
    const N: u64 = 4 << 20;
    let root = mref(5, 5);
    let tpl = |dir: bool, multi: bool| {
        let mut a = vec![std_info(0x20), fname(root, 2, "ABCDEF~1.TXT"), fname(root, 1, "nazwa-pliku-00000000.json")];
        if multi {
            a.push(res(0x20, "", &list_entry(0x30, 0, 1)))
        }
        if !dir {
            a.push(nonres(0x80, "", 0, 5000, 8192, None, &[0x11, 1, 1]))
        }
        rec(1, if dir { 3 } else { 1 }, 0, &a)
    };
    let t = [tpl(false, false), tpl(true, false), tpl(false, true)];
    let find =
        |r: &[u8], x: &[u8]| r.windows(x.len()).enumerate().filter(|w| w.1 == x).map(|w| w.0).collect::<Vec<_>>();
    let zeros: Vec<u8> = "00000000".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let at: Vec<_> = t.iter().map(|r| (find(r, &root.to_le_bytes()), find(r, &zeros)[0])).collect();
    let mut r0 = rec(
        1,
        1,
        0,
        &[fname(root, 3, "$MFT"), nonres(0x80, "", 0, N << 10, N << 10, None, &[0x33, 0, 0, 0x10, 0, 0, 0x10])],
    );
    r0[40] = 0;
    let g = Geometry { cluster: 4096, record: 1024, mft_lcn: 0x10_0000, mft_len: N << 10 };
    let p = Progress::default();
    let t0 = std::time::Instant::now();
    let x = build(
        "C:\\",
        &g,
        &|o, b| {
            let first = (o - (0x10_0000 << 12)) / 1024;
            for (i, r) in b.chunks_exact_mut(1024).enumerate() {
                let no = first + i as u64;
                if no == 0 {
                    r.copy_from_slice(&r0);
                    continue;
                }
                if no == 5 {
                    r.copy_from_slice(&rec(5, 3, 0, &[fname(root, 3, ".")]));
                    continue;
                }
                let k = if no % 8 == 0 {
                    1
                } else if no % 7 == 0 {
                    2
                } else {
                    0
                };
                r.copy_from_slice(&t[k]);
                let parent = if no < 4096 {
                    root
                } else {
                    mref((no.wrapping_mul(2_654_435_761) % no) / 8 * 8 | (no < 80) as u64 * 5, 1)
                };
                for &q in &at[k].0 {
                    r[q..q + 8].copy_from_slice(&parent.to_le_bytes())
                }
                for (j, c) in format!("{no:08}").bytes().enumerate() {
                    r[at[k].1 + j * 2] = c
                }
            }
            Ok(())
        },
        &p,
    )
    .unwrap();
    println!("{:.2?}: {} węzłów", t0.elapsed(), x.nodes.len());
}
#[test]
fn garbage_never_panics() {
    let mut x = 0x1234_5678_9ABC_DEFFu64;
    let mut rnd = move || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let good = image();
    for _ in 0..3000 {
        let mut v = good.clone();
        for _ in 0..1 + rnd() % 60 {
            // tylko obszar MFT: klastry 4-7, 12-13, 20-27
            let c = [4, 5, 6, 7, 12, 13, 20, 21, 22, 23, 24, 25, 26, 27][rnd() as usize % 14];
            let rec = c * 4096 + rnd() as usize % 4 * 1024;
            v[rec + (rnd() as usize % if rnd() % 2 == 0 { 120 } else { 1024 })] = match rnd() % 3 {
                0 => 0xFF,
                1 => 0,
                _ => rnd() as u8,
            };
        }
        if let Ok(t) = run(&v, &Progress::default()) {
            for i in 0..t.nodes.len() as Id {
                t.path(i);
            }
        }
    }
    for i in 0..200_000 {
        let mut r: Vec<u8> = (0..128).flat_map(|_| rnd().to_le_bytes()).collect();
        if i % 2 == 0 {
            r[..56].copy_from_slice(&good[4 * 4096..][..56]);
            let u = [r[48], r[49]];
            r[510..512].copy_from_slice(&u);
            r[1022..].copy_from_slice(&u)
        }
        let _ = parse(&mut r);
        let _ = runs(&r);
    }
}
