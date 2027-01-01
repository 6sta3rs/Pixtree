//! Archiwum `.pxt`: co się pakuje, wraca takie samo, a nic istniejącego nie jest nadpisywane.
use super::*;
use std::collections::BTreeMap;

pub(super) fn ok(r: Result<Packed, Option<String>>) -> Packed {
    r.unwrap_or_else(|e| panic!("{e:?}"))
}
/// Ścieżka względna i treść wszystkiego w folderze; foldery mają treść „/”.
fn tree(root: &str) -> BTreeMap<String, Vec<u8>> {
    let (mut out, mut st) = (BTreeMap::new(), vec![vp(root)]);
    while let Some(d) = st.pop() {
        for e in fs::read_dir(d).unwrap().flatten() {
            let (p, m) = (e.path(), fs::symlink_metadata(e.path()).unwrap());
            let rel = p.strip_prefix(vp(root)).unwrap().to_str().unwrap().to_string();
            if m.is_symlink() {
                out.insert(rel, format!("-> {}", fs::read_link(&p).unwrap().display()).into());
            } else if m.is_dir() {
                out.insert(rel, b"/".to_vec());
                st.push(p)
            } else {
                out.insert(rel, fs::read(&p).unwrap());
            }
        }
    }
    out
}
fn noise(n: usize) -> Vec<u8> {
    let mut x = 88172645463325252u64;
    let mut v = vec![];
    while v.len() < n {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.extend(x.to_le_bytes())
    }
    v
}
/// Pusty plik i folder, nazwy polskie i japońskie, ścieżka ponad 260 znaków, 20 MB, stara data, dowiązania.
pub(super) fn sample(t: &T) -> String {
    let s = t.c("backup-full-2026-11");
    put(&format!("{s}\\pusty"), "");
    fs::create_dir(format!("{s}\\pusty folder")).unwrap();
    put(&format!("{s}\\źródło 日本 🙂.txt"), "zażółć");
    let deep = (0..12).fold(s.clone(), |a, i| format!("{a}\\bardzo długa nazwa folderu {i}"));
    put(&format!("{deep}\\głęboko.txt"), "głęboko");
    assert!(deep.len() > 260);
    put(&format!("{s}\\vm.img"), noise(20 << 20));
    put(&format!("{s}\\logs-syslog.txt"), "DC-WAW-01 srv-db-017 disk latency above limit\n".repeat(60_000));
    for i in 0..150 {
        put(&format!("{s}\\RACK-{:03}\\telemetry-{i}", i / 40), noise(i * 37))
    }
    s
}
#[test]
fn archive_gives_everything_back() {
    let t = tmp();
    let s = sample(&t);
    let old = std::time::UNIX_EPOCH + std::time::Duration::new(1_000_000_000, 123_456_700);
    use std::os::windows::fs::FileTimesExt;
    let times = fs::FileTimes::new().set_modified(old).set_created(old);
    fs::File::options().write(true).open(format!("{s}\\pusty")).unwrap().set_times(times).unwrap();
    sys::open_raw(&vp(&format!("{s}\\pusty folder")), 0x100).unwrap().set_times(times).unwrap();
    let sym = std::os::windows::fs::symlink_file("pusty", format!("{s}\\do pliku")).is_ok();
    if sym {
        std::os::windows::fs::symlink_dir("..\\pusty folder", format!("{s}\\RACK-000\\do folderu")).unwrap()
    }
    let was = tree(&s);
    let p = Exec::default();
    let r = ok(pack(&s, &p));
    assert_eq!((r.path.as_str(), r.files, r.before), (&*format!("{s}.pxt"), 155, run::measure(&s).0));
    assert!(r.after < r.before && r.after == fs::metadata(&r.path).unwrap().len());
    assert_eq!((p.done.load(Relaxed), p.files.load(Relaxed)), (p.total.load(Relaxed), 155));
    assert_eq!(tree(&s), was, "oryginał jest nietknięty");
    // folder o tej nazwie stoi, więc rozpakowany dostaje numer
    let p = Exec::default();
    let u = unpack(&r.path, &p).unwrap();
    assert_eq!((u.path.as_str(), u.files, u.bytes, u.links.len()), (&*format!("{s} (2)"), 155, r.before, 0));
    assert_eq!(p.done.load(Relaxed), p.total.load(Relaxed));
    assert_eq!(tree(&u.path), was);
    if sym {
        assert_eq!(get(&format!("{}\\do pliku", u.path)), "");
        assert!(fs::metadata(format!("{}\\RACK-000\\do folderu", u.path)).unwrap().is_dir())
    }
    for f in ["pusty", "pusty folder"] {
        let m = fs::metadata(format!("{}\\{f}", u.path)).unwrap();
        assert_eq!((m.modified().unwrap(), m.created().unwrap()), (old, old), "{f}");
    }
    no_junk(&t.0)
}
/// Windowsowy `tar.exe` czyta nasze archiwum.
#[test]
fn windows_tar_opens_the_archive() {
    let t = tmp();
    let s = t.c("srv-db-017");
    put(&format!("{s}\\RACK-042\\zażółć.log"), "log");
    put(&format!("{s}\\vm.img"), noise(17 << 20));
    put(&format!("{s}\\{}\\x", "telemetry-".repeat(15)), "x");
    let a = ok(pack(&s, &Exec::default())).path;
    let out = t.d("tar");
    fs::create_dir(&out).unwrap();
    let r =
        std::process::Command::new("C:\\Windows\\System32\\tar.exe").args(["-xf", &a, "-C", &out]).output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    assert_eq!(tree(&out).into_iter().filter(|x| x.0 != "srv-db-017").collect::<Vec<_>>().len(), tree(&s).len());
    for (n, b) in tree(&s) {
        assert!(tree(&format!("{out}\\srv-db-017"))[&n] == b, "{n}")
    }
}
/// Pojedynczy plik wraca jako plik obok archiwum; każda zajęta nazwa dostaje numer.
#[test]
fn nothing_is_overwritten() {
    let t = tmp();
    let f = t.c("snapshots.tar.bin");
    put(&f, "dane");
    put(&t.c("snapshots.tar.bin.pxt"), "cudze");
    put(&t.c("snapshots.tar (2).bin"), "cudze");
    let r = ok(pack(&f, &Exec::default()));
    assert_eq!(r.path, t.c("snapshots.tar.bin (2).pxt"));
    // mały plik nie maleje i wynik ma to pokazać
    assert!(r.after > r.before);
    let u = unpack(&r.path, &Exec::default()).unwrap();
    assert_eq!((u.path.as_str(), get(&u.path)), (&*t.c("snapshots.tar (3).bin"), "dane".into()));
    assert_eq!((get(&f), get(&t.c("snapshots.tar.bin.pxt"))), ("dane".into(), "cudze".into()));
    assert_eq!(get(&t.c("snapshots.tar (2).bin")), "cudze");
    assert!(pack(&t.c("nie ma"), &Exec::default()).is_err() && pack("C:\\", &Exec::default()).is_err());
    no_junk(&t.0)
}
/// Stop i błąd na każdym etapie: niczego nie ma po archiwum ani po rozpakowanym folderze. Pauza niczego nie psuje.
#[test]
fn stop_and_errors_leave_nothing() {
    let t = tmp();
    let s = sample(&t);
    let a = ok(pack(&s, &Exec::default())).path;
    let names = || {
        let mut v: Vec<_> = fs::read_dir(&t.0).unwrap().map(|e| e.unwrap().file_name()).collect();
        v.sort();
        v
    };
    let was = names();
    for (at, un) in [("wpis", false), ("spakowane", false), ("wpis", true), ("rozpakowane", true)] {
        for what in ["stop", "błąd", "pauza"] {
            let p = Arc::new(Exec::default());
            let p2 = p.clone();
            when(at, move || match what {
                "stop" => p2.stop.store(true, Relaxed),
                "błąd" => panic!("celowy błąd w teście"),
                _ => {
                    p2.pause.store(true, Relaxed);
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(120));
                        p2.pause.store(false, Relaxed)
                    });
                }
            });
            let r = if un { unpack(&a, &p).map(|r| r.path) } else { pack(&s, &p).map(|r| r.path) };
            unhook();
            match (what, r) {
                // po ostatnim wpisie nie ma już czego przerywać
                ("stop", Err(None)) | ("pauza", Ok(_)) => {}
                ("stop", Ok(_)) if at == "rozpakowane" => {}
                ("błąd", Err(Some(m))) if m.contains("błąd programu") => {}
                (_, r) => panic!("{at} {what}: {r:?}"),
            }
            for x in names().into_iter().filter(|x| !was.contains(x)) {
                let x = t.c(x.to_str().unwrap());
                assert!(!x.contains(".pixtree-"), "{at} {what}: {x}");
                delete_forever(&[x], "Ty").ok();
            }
            assert_eq!(run::open_now(), 0)
        }
    }
}
/// Oryginał zmieniony w trakcie pakowania: jasny błąd, bez archiwum.
#[test]
fn change_during_packing_is_an_error() {
    let t = tmp();
    let s = sample(&t);
    let f = format!("{s}\\pusty");
    when("spakowane", move || put(&f, "już nie"));
    let e = pack(&s, &Exec::default()).unwrap_err().unwrap();
    unhook();
    assert!(e.contains("zmienił się") && e.contains("pusty") && !there(&format!("{s}.pxt")), "{e}");
    // archiwum zepsute na dysku nie dostaje swojej nazwy
    let f = format!("{s}.pxt.pixtree-part");
    when("spakowane", move || {
        use std::io::{Seek, Write};
        let mut h = fs::File::options().write(true).open(f).unwrap();
        h.seek(std::io::SeekFrom::Start(9 << 20)).unwrap();
        h.write_all(b"zepsute").unwrap()
    });
    let e = pack(&s, &Exec::default()).unwrap_err().unwrap();
    unhook();
    assert!(e.contains("uszkodzone") && !there(&format!("{s}.pxt")), "{e}");
    let l = fs::OpenOptions::new().read(true).share_mode(0).open(format!("{s}\\RACK-001\\telemetry-42")).unwrap();
    let e = pack(&s, &Exec::default()).unwrap_err().unwrap();
    drop(l);
    assert!(e.contains("telemetry-42") && e.contains("używany przez"), "{e}");
    no_junk(&t.0)
}
/// Pełna nazwa wraca, a skracana jest tylko wtedy, gdy nie mieści się z numerem.
#[test]
fn long_names_come_back_whole() {
    let long = |a: usize, b: usize| format!("{}.{}", "n".repeat(a), "e".repeat(b));
    for n in [long(244, 3), long(120, 131), "🙂".repeat(125), "d".repeat(255)] {
        let t = tmp();
        put(&t.c(&n), "dane");
        let a = ok(pack(&t.c(&n), &Exec::default())).path;
        let got = |a: &str| {
            let u = unpack(a, &Exec::default()).unwrap_or_else(|e| panic!("{n}: {e:?}")).path;
            assert_eq!(get(&u), "dane");
            name(&u).to_string()
        };
        let second = got(&a);
        assert!(second != n && second.contains(" (2)") && second.encode_utf16().count() <= 255, "{second}");
        fs::remove_file(vp(&t.c(&n))).unwrap();
        assert_eq!(got(&a), n);
        no_junk(&t.0)
    }
}
/// Czego Pixtree nie wypakuje, tego nie pakuje, i mówi, o który plik chodzi.
#[test]
fn names_that_cannot_come_back_are_refused() {
    let t = tmp();
    let refused = |src: &str, bad: &str, why: &str| {
        let e = pack(src, &Exec::default()).unwrap_err().unwrap();
        assert!(e.contains("nie da się zapisać") && e.contains(bad) && e.contains(why), "{bad}: {e}");
        assert!(!there(&format!("{src}.pxt")));
        no_junk(&t.0)
    };
    for (n, why) in [
        ("nul", "zarezerwowana"),
        ("aux.c", "zarezerwowana"),
        ("com1.log", "zarezerwowana"),
        ("raport.", "kropką"),
        ("spacja ", "spacją"),
    ] {
        let s = t.c(&format!("s-{}", n.len()));
        put(&format!("{s}\\dobry.txt"), "x");
        put(&format!("{s}\\RACK-042\\{n}"), "x");
        refused(&s, &format!("RACK-042\\{n}"), why);
        // także wtedy, gdy to on sam jest pakowany
        refused(&format!("{s}\\RACK-042\\{n}"), n, why);
        fs::remove_dir_all(vp(&s)).unwrap()
    }
    let deep = t.c("s") + &"\\a".repeat(1000);
    fs::create_dir_all(vp(&deep)).unwrap();
    refused(&t.c("s"), "\\a\\a", "za długa");
    // folder, w którym wielkość liter ma znaczenie, na przykład z WSL
    let s = t.c("wsl");
    fs::create_dir(&s).unwrap();
    let r = std::process::Command::new("fsutil").args(["file", "setCaseSensitiveInfo", &s, "enable"]).output();
    if r.is_ok_and(|r| r.status.success()) {
        put(&format!("{s}\\Syslog"), "1");
        put(&format!("{s}\\syslog"), "2");
        refused(&s, "syslog", "wielkością liter")
    }
}
/// Dowiązanie samo nie ma czego spakować, a w folderze jest policzone. Wypakowanie mówi, których nie oddało.
#[test]
fn links_are_counted_and_not_packed_alone() {
    let t = tmp();
    put(&t.c("s\\RACK-042\\a"), "a");
    fs::create_dir(t.c("cold-storage")).unwrap();
    junction(&t.c("s\\link"), &t.c("cold-storage"));
    let e = pack(&t.c("s\\link"), &Exec::default()).unwrap_err().unwrap();
    assert!(e.contains("to jest dowiązanie") && e.contains("cold-storage"), "{e}");
    let r = ok(pack(&t.c("s"), &Exec::default()));
    assert_eq!((r.files, r.links), (1, 1));
    assert_eq!(unpack(&r.path, &Exec::default()).unwrap().links, ["s\\link"]);
    no_junk(&t.0)
}
