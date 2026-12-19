//! Testy działają tylko w świeżych folderach `pixtree-test-*` w %TEMP% i (jeśli jest) na D:.
use crate::{
    hist::in_bin,
    path::*,
    run::{self, HOOK},
    *,
};
use px_core::{Builder, DIR};
use std::fs;
use std::os::windows::{
    fs::{MetadataExt, OpenOptionsExt},
    process::CommandExt,
};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    Arc, Mutex, MutexGuard, OnceLock,
};
use Kind::*;

static N: AtomicU32 = AtomicU32::new(0);
struct T(String, String, #[allow(dead_code)] MutexGuard<'static, ()>);
/// (folder na C:, folder na D:); testy na plikach idą po kolei, bo cofanie odmawia w trakcie cudzego planu
fn tmp() -> T {
    static ONE: Mutex<()> = Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    static HOME: OnceLock<()> = OnceLock::new();
    let base = real(&std::env::temp_dir().to_string_lossy());
    let id = format!("pixtree-test-{}-{}", std::process::id(), N.fetch_add(1, Relaxed));
    HOME.get_or_init(|| {
        let h = format!("{base}\\pixtree-test-home");
        let _ = fs::remove_dir_all(&h);
        std::env::set_var("PIXTREE_HOME", h)
    });
    let c = format!("{base}\\{id}");
    let d = if sys::drive_exists('D') { format!("D:\\{id}") } else { format!("{base}\\{id}-d") };
    for x in [&c, &d] {
        fs::create_dir(x).unwrap()
    }
    T(c, d, one)
}
impl Drop for T {
    fn drop(&mut self) {
        for x in [&self.0, &self.1] {
            assert!(x.contains("pixtree-test-"));
            let _ = fs::remove_dir_all(vp(x));
        }
    }
}
impl Removed {
    fn ok(self) -> Option<u64> {
        assert!(self.err.is_none() && self.gone.iter().all(|g| *g), "{self:?}");
        self.id
    }
    fn bad(self) -> String {
        assert!(self.id.is_none() && !self.gone.contains(&true), "{self:?}");
        self.err.unwrap()
    }
}
impl T {
    fn c(&self, p: &str) -> String {
        format!("{}\\{p}", self.0)
    }
    fn d(&self, p: &str) -> String {
        format!("{}\\{p}", self.1)
    }
}
fn put(p: &str, t: impl AsRef<[u8]>) {
    fs::create_dir_all(vp(parent(p).unwrap())).unwrap();
    fs::write(vp(p), t).unwrap()
}
fn get(p: &str) -> String {
    fs::read_to_string(vp(p)).unwrap_or_else(|e| panic!("{p}: {e}"))
}
fn there(p: &str) -> bool {
    fs::symlink_metadata(vp(p)).is_ok()
}
fn op(kind: Kind, src: &str, dst: &str) -> Op {
    Op { kind, src: src.into(), dst: dst.into(), task: String::new() }
}
fn plan(ops: Vec<Op>) -> Plan {
    Plan { ops, tasks: vec![] }
}
const H: Opts = Opts { hash: true, permanent: true };
fn go(ops: Vec<Op>) -> (Report, Exec) {
    let e = Exec::default();
    let r = execute(&plan(ops), H, &e);
    (r, e)
}
fn junction(link: &str, to: &str) {
    assert!(std::process::Command::new("cmd")
        .raw_arg(format!("/c mklink /J \"{link}\" \"{to}\" >nul"))
        .status()
        .unwrap()
        .success())
}
fn no_junk(d: &str) {
    for e in fs::read_dir(vp(d)).unwrap() {
        let n = e.unwrap().file_name().into_string().unwrap();
        assert!(!n.contains(".pixtree-"), "{n}")
    }
}
/// Wywołuje `f` raz, gdy wykonanie dojdzie do etapu `at`.
fn when(at: &'static str, f: impl FnOnce() + 'static) {
    let mut f = Some(f);
    HOOK.with(|h| {
        *h.borrow_mut() = Some(Box::new(move |s| {
            if s == at {
                if let Some(f) = f.take() {
                    f()
                }
            }
        }))
    })
}
fn fails(r: &Report) -> String {
    r.failed.iter().map(|f| f.1.clone()).collect::<Vec<_>>().join("\n")
}
fn errors(p: &Plan) -> Vec<String> {
    p.validate(&[]).into_iter().filter(|i| i.level == Level::Error).map(|i| i.title).collect()
}
fn entry(has: &str) -> Entry {
    history().into_iter().find(|e| e.text.contains(has)).unwrap_or_else(|| panic!("brak wpisu {has}"))
}

#[test]
fn text_round_trip() {
    let p = Plan {
        ops: vec![
            Op { task: "T-1".into(), ..op(Move, "C:\\Moje dane\\zażółć - x", "D:\\a\\@b # c") },
            op(Copy, "C:\\x", "D:\\x"),
            op(Rename, "c:\\a", "c:\\A"),
            op(Delete, "C:\\x'y%TEMP%\\z", ""),
            op(NewDir, "D:\\nowy folder.v1", ""),
            op(Move, "C:\\a b", "D:\\"),
        ],
        tasks: vec![
            ("T-1".into(), "open drzwi  podwójna spacja".into()),
            ("T-2".into(), String::new()),
            ("T-3".into(), "done".into()),
        ],
    };
    let t = p.to_text();
    assert_eq!(Plan::parse(&t, Path::new("C:\\inny")).unwrap(), p, "{t}");
    assert!(
        t.contains("move \"C:\\Moje dane\\zażółć - x\" -> \"D:\\a\\@b # c\" @T-1")
            && t.contains("add \"D:\\nowy folder.v1\\\"")
    );
    let d = tmp();
    let f = PathBuf::from(d.c("plan.txt"));
    p.save(&f).unwrap();
    assert_eq!(Plan::load(&f).unwrap(), p);
    fs::write(&f, [0xff, 0xfe].into_iter().chain(t.encode_utf16().flat_map(u16::to_le_bytes)).collect::<Vec<u8>>())
        .unwrap();
    assert_eq!(Plan::load(&f).unwrap(), p);
}
#[test]
fn text_old_format_and_errors() {
    let old = "\u{feff}# uwaga\r\ntask T-1 doing Shared place\r\ntask T-2 Bez stanu\n\nmove scripts/dev/b.mjs -> tools/dev/b.mjs @T-1\nmove ./s/ -> C/Projects/x @T-9\nadd tasks/BOARD.md @T-2\nadd tasks/specs/ @T-2\nrename a.md -> b.md\ndelete .tmp/old-copy/ @T-3\ncopy \"C:/a b/\" -> \"D:\\\\x\\\\y\"\n";
    let p = Plan::parse(old, Path::new("C:\\repo")).unwrap();
    assert_eq!(p.tasks, vec![("T-1".into(), "Shared place".into()), ("T-2".into(), "Bez stanu".into())]);
    let s: Vec<_> = p.ops.iter().map(|o| (o.kind, o.src.as_str(), o.dst.as_str(), o.task.as_str())).collect();
    assert_eq!(
        s,
        vec![
            (Move, "C:\\repo\\scripts\\dev\\b.mjs", "C:\\repo\\tools\\dev\\b.mjs", "T-1"),
            (Move, "C:\\repo\\s", "C:\\Projects\\x", "T-9"),
            (NewDir, "C:\\repo\\tasks\\specs", "", "T-2"),
            (Rename, "C:\\repo\\a.md", "C:\\repo\\b.md", ""),
            (Delete, "C:\\repo\\.tmp\\old-copy", "", "T-3"),
            (Copy, "C:\\a b", "D:\\x\\y", ""),
        ]
    );
    for bad in [
        "delete ..\\x",
        "delete \"C:\\a\\..\\b\"",
        "delete C:x",
        "delete \\x",
        "delete C:\\*.tmp",
        "delete C:\\a?",
        "delete C:\\NUL",
        "delete C:\\x\\com1.txt",
        "delete \"C:\\LPT¹\"",
        "delete C:\\a.",
        "delete \"C:\\a \"",
        "delete C:\\a:strumien",
        "delete \\\\serwer\\x",
        "delete \\\\?\\UNC\\s\\x",
        "delete",
        "delete C:\\My dir\\x",
        "delete \"C:\\a",
        "delet C:\\a",
        "move C:\\a",
        "move C:\\a -> ",
        "move C:\\a D:\\b",
        "delete \"\"",
        "task",
    ] {
        let e = Plan::parse(&format!("# x\n{bad}\n"), Path::new("C:\\repo")).expect_err(bad);
        assert!(e.starts_with("Linia 2: "), "{bad}: {e}");
    }
}
#[test]
fn add_remove_state() {
    let mut p = Plan::default();
    for o in [
        op(Move, "C:\\A", "D:\\B"),
        op(Move, "C:\\A\\1", "C:\\A\\2"),
        op(NewDir, "C:\\A\\n", ""),
        op(Rename, "C:\\a\\Ż", "D:\\B\\ź"),
        op(Delete, "C:\\A\\nm", ""),
        op(Copy, "C:\\Q", "D:\\Q"),
        op(Move, "C:\\x", "C:\\A\\wew"),
    ] {
        p.add(o).unwrap()
    }
    let ix = p.index();
    for (q, want) in [
        ("C:\\A\\plik", "D:\\B\\plik"),
        ("c:\\a", "D:\\B"),
        ("C:\\A\\ż\\1", "D:\\B\\ź\\1"),
        ("C:\\Q\\1", "D:\\Q\\1"),
        ("C:\\x\\1", "D:\\B\\wew\\1"),
    ] {
        let s = p.state(q);
        assert_eq!(s, ix.state(q));
        let (State::Move(t, _) | State::Rename(t, _) | State::Copy(t, _)) = s else { panic!("{q}: {s:?}") };
        assert_eq!(t, want);
    }
    assert!(matches!(p.state("C:\\A\\NM\\1"), State::Delete(_)));
    for q in ["C:\\Ab", "C:\\", "C:", "", "D:\\B"] {
        assert_eq!((p.state(q), ix.state(q)), (State::None, State::None))
    }
    p.add(op(Move, "C:\\a", "D:\\C")).unwrap();
    assert_eq!(p.ops.iter().filter(|o| o.src.eq_ignore_ascii_case("C:\\A")).count(), 1);
    p.add(op(Delete, "C:/A/", "")).unwrap();
    assert_eq!(p.ops.iter().map(|o| o.src.as_str()).collect::<Vec<_>>(), ["C:\\a\\Ż", "C:\\Q", "C:\\x", "C:\\A"]);
    p.add(op(Delete, "C:\\A\\b", "")).unwrap();
    assert_eq!(p.ops.len(), 4);
    assert!(
        p.add(op(Move, "C:\\k", "C:\\K\\w")).is_err()
            && p.add(op(Move, "C:\\k", "C:\\k")).is_err()
            && p.add(op(Move, "k", "C:\\k")).is_err()
            && p.add(op(NewDir, "C:\\A\\n", "")).is_err()
    );
    p.remove("c:\\a\\");
    assert_eq!(p.ops.len(), 3);
    // błąd w środku paczki niczego nie zmienia
    let old = p.clone();
    assert!(p.add_many(vec![op(Delete, "C:\\A", ""), op(NewDir, "C:\\A\\n", "")]).is_err() && p == old);
}
#[test]
fn add_many_is_fast() {
    let mut p = Plan::default();
    let t = std::time::Instant::now();
    p.add_many(
        (0..10_000).map(|i| op(Delete, &format!("C:\\Users\\ktos\\Projekty\\{}\\numer {i}", i % 100), "")).collect(),
    )
    .unwrap();
    assert_eq!(p.ops.len(), 10_000);
    p.add(op(Delete, "C:\\Users\\ktos\\Projekty", "")).unwrap();
    assert_eq!(p.ops.len(), 1);
    eprintln!("10 tys. usunięć: {:?}", t.elapsed());
    assert!(t.elapsed().as_secs_f32() < 1.0);
}
#[test]
fn state_is_fast() {
    let p = plan(
        (0..300).map(|i| op(Move, &format!("C:\\Users\\ktos\\Projekty\\numer {i}"), &format!("D:\\P\\{i}"))).collect(),
    );
    let q: Vec<String> =
        (0..30_000).map(|i| format!("C:\\Users\\ktos\\Projekty\\numer {}\\src\\plik{i}.rs", i % 900)).collect();
    let t = std::time::Instant::now();
    assert_eq!(q.iter().filter(|x| p.state(x) != State::None).count(), 10_200);
    let a = t.elapsed();
    let ix = p.index();
    let t = std::time::Instant::now();
    assert_eq!(q.iter().filter(|x| ix.state(x) != State::None).count(), 10_200);
    eprintln!("30 tys. ścieżek, 300 operacji: state {a:?}, index {:?}", t.elapsed());
}
#[test]
fn validate_finds_problems() {
    let t = tmp();
    for f in ["a\\1", "b\\1", "c\\1", "e\\1", "e\\y\\1", "plik"] {
        put(&t.c(f), "x")
    }
    let e = |ops: Vec<Op>| errors(&plan(ops)).join(",");
    assert_eq!(e(vec![op(Move, &t.c("brak"), &t.d("x"))]), "Nie ma źródła");
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c("b"))]), "Cel już istnieje");
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c("a\\w"))]), "Cel leży w przenoszonym folderze");
    assert_eq!(
        e(vec![op(Move, &t.c("a"), &t.c("n")), op(Copy, &t.c("b"), &t.c("N"))]),
        "Ten sam cel dwa razy,Ten sam cel dwa razy"
    );
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c("a"))]), "Cel taki sam jak źródło");
    assert_eq!(
        e(vec![op(Delete, &t.c("a"), ""), op(Move, &t.c("A"), &t.c("z"))]),
        "Dwie operacje na tym samym elemencie"
    );
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c("b\\a")), op(Delete, &t.c("b"), "")]), "Cel leży w usuwanym folderze");
    assert_eq!(
        e(vec![op(Move, &t.c("a"), &t.c("b")), op(Move, &t.c("b"), &t.c("a"))]),
        "Operacje zależą od siebie nawzajem,Operacje zależą od siebie nawzajem"
    );
    assert_eq!(e(vec![op(Move, &t.c("e"), &t.c("f")), op(Move, &t.c("a"), &t.c("f\\y"))]), "Cel już istnieje");
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c("x|y"))]), "Nieprawidłowa ścieżka");
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c(&"d".repeat(256)))]), "Nieprawidłowa ścieżka");
    assert_eq!(e(vec![op(Move, &t.c("a"), "Q:\\a")]), "Nie ma dysku docelowego");
    assert_eq!(
        e(vec![op(Delete, "C:\\Windows\\notepad.exe", ""), op(Move, &t.c("a"), "C:\\Program Files\\a")]),
        "Miejsce chronione,Miejsce chronione"
    );
    // poprawne: łańcuch, zamiana miejsc po kolei, zmiana wielkości liter
    assert_eq!(
        e(vec![
            op(Move, &t.c("a"), &t.c("b")),
            op(Move, &t.c("b"), &t.c("n")),
            op(Rename, &t.c("c"), &t.c("C")),
            op(Move, &t.c("e"), &t.c("f")),
            op(Move, &t.c("e\\y"), &t.c("f\\y2"))
        ]),
        ""
    );
    // cel w źródle przez dowiązanie
    junction(&t.c("skrót"), &t.c("a"));
    assert_eq!(e(vec![op(Move, &t.c("a"), &t.c("skrót\\w"))]), "Cel leży w przenoszonym folderze");
    assert_eq!(
        e(vec![op(Move, &t.c("b"), &t.c("skrót\\w")), op(Delete, &t.c("a"), "")]),
        "Cel leży w usuwanym folderze"
    );
}
#[test]
fn validate_space_git_and_slow_disk() {
    let t = tmp();
    put(&t.c("r\\.git\\config"), "[core]\n");
    put(&t.c("ok\\.git\\config"), "[remote \"origin\"]\n");
    put(&t.c("wt\\.git"), "gitdir: ../r/.git/worktrees/wt\n");
    put(&t.c("r\\.git\\worktrees\\wt\\commondir"), "../..\n");
    // drzewo udaje ogromny folder
    let mut b = Builder::new(4);
    let r = b.push(0, "r", 0, 0, 0, DIR);
    b.push(r, "dane", 1 << 50, 1 << 50, 0, 0);
    let g = b.push(r, ".git", 0, 0, 0, DIR);
    b.push(g, "config", 1, 1, 0, 0);
    let tree = b.finish(&t.0);
    let all = plan(vec![op(Move, &t.c("r"), &t.d("r")), op(Move, &t.c("ok"), &t.d("ok"))]).validate(&[&tree]);
    let has = |s: &str| all.iter().any(|i| i.title.contains(s));
    if t.1.starts_with("D:") {
        assert!(has("Za mało miejsca na D:") && has("dysku zewnętrznym") && has("wolniejszy dysk"), "{all:?}")
    }
    let v = plan(["r", "ok", "wt"].iter().map(|p| op(Delete, &t.c(p), "")).collect()).validate(&[]);
    assert_eq!(
        v.iter().filter(|i| i.title == "Repozytorium bez kopii w sieci").map(|i| i.op.unwrap()).collect::<Vec<_>>(),
        [0, 2],
        "{v:?}"
    );
}

#[test]
fn cross_move_keeps_everything() {
    let t = tmp();
    let (s, d) = (t.c("źródło 日本 🙂"), t.d("nowy\\cel 日本 🙂"));
    let deep = (0..12).fold(s.clone(), |a, i| format!("{a}\\bardzo długa nazwa folderu {i}"));
    put(&format!("{deep}\\głęboko.txt"), "głęboko");
    assert!(deep.len() > 260);
    put(&format!("{s}\\duży.bin"), (0..3_000_001u32).map(|i| (i * 7 >> 3) as u8).collect::<Vec<u8>>());
    put(&format!("{s}\\pusty"), "");
    put(&format!("{s}\\ro.txt"), "tylko odczyt");
    fs::write(format!("{s}\\ro.txt:Zone.Identifier"), "ads").unwrap();
    fs::create_dir(format!("{s}\\pusty folder")).unwrap();
    fs::create_dir(t.c("poza")).unwrap();
    put(&t.c("poza\\straznik"), "żyję");
    junction(&format!("{s}\\link"), &t.c("poza"));
    let sym = std::os::windows::fs::symlink_file("ro.txt", format!("{s}\\sym")).is_ok();
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    use std::os::windows::fs::FileTimesExt;
    fs::File::options()
        .write(true)
        .open(format!("{s}\\ro.txt"))
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(old).set_created(old))
        .unwrap();
    sys::open_raw(&vp(&format!("{s}\\pusty folder")), 0x100)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(old))
        .unwrap();
    sys::set_attrs(&vp(&format!("{s}\\ro.txt")), 1 | 2).unwrap();
    sys::set_attrs(&vp(&format!("{s}\\pusty folder")), 1).unwrap();

    let (r, e) = go(vec![op(Move, &s, &d)]);
    assert_eq!((r.done, r.failed.len()), (1, 0), "{:?}", r.failed);
    assert!(!there(&s) && there(&d));
    assert_eq!(get(&format!("{}\\głęboko.txt", deep.replace(&s, &d))), "głęboko");
    assert_eq!(get(&format!("{d}\\ro.txt:Zone.Identifier")), "ads");
    assert_eq!(get(&format!("{d}\\link\\straznik")), "żyję");
    let m = fs::symlink_metadata(vp(&format!("{d}\\ro.txt"))).unwrap();
    assert_eq!((m.modified().unwrap(), m.created().unwrap(), m.file_attributes() & 3), (old, old, 3));
    let m = fs::metadata(format!("{d}\\pusty folder")).unwrap();
    assert_eq!((m.modified().unwrap(), m.file_attributes() & 1), (old, 1));
    assert!(fs::symlink_metadata(format!("{d}\\link")).unwrap().is_symlink());
    if sym {
        assert_eq!(fs::read_link(format!("{d}\\sym")).unwrap(), Path::new("ro.txt"))
    }
    assert_eq!(e.done.load(Relaxed), e.total.load(Relaxed));
    assert_eq!(e.files.load(Relaxed), 4);
    if t.1.starts_with("D:") {
        assert_eq!(r.freed, e.total.load(Relaxed))
    }
    assert!(there(&t.c("poza\\straznik")));
    no_junk(&t.0);
    no_junk(&t.d("nowy"));

    // i z powrotem
    let h = entry("źródło 日本");
    assert!(matches!(h.undo, Undo::MoveBack(_)));
    undo(h.id).unwrap();
    assert!(there(&format!("{deep}\\głęboko.txt")) && !there(&d));
    assert_eq!(entry("źródło 日本").undo, Undo::Undone);
    assert!(undo(h.id).is_err());
    // tylko-do-odczytu nie przeszkadza w usuwaniu na stałe, dowiązanie nie prowadzi na zewnątrz
    delete_forever(&[s.clone()], "Ty").ok();
    assert!(!there(&s));
    assert_eq!(get(&t.c("poza\\straznik")), "żyję");
    no_junk(&t.0);
}
#[test]
fn single_file_link_and_copy_across_disks() {
    let t = tmp();
    put(&t.c("plik"), "p");
    put(&t.c("k\\1"), "k");
    put(&t.c("poza\\straznik"), "s");
    junction(&t.c("l"), &t.c("poza"));
    let r = execute(
        &plan(vec![
            op(Move, &t.c("plik"), &t.d("plik")),
            op(Move, &t.c("l"), &t.d("l")),
            op(Copy, &t.c("k"), &t.d("k")),
        ]),
        Opts { hash: false, permanent: false },
        &Exec::default(),
    );
    assert_eq!(r.done, 3, "{:?}", r.failed);
    assert!(!there(&t.c("plik")) && !there(&t.c("l")) && there(&t.c("k\\1")) && there(&t.c("poza\\straznik")));
    assert_eq!((get(&t.d("plik")), get(&t.d("k\\1")), get(&t.d("l\\straznik"))), ("p".into(), "k".into(), "s".into()));
}
#[test]
fn nested_ops() {
    for far in [false, true] {
        let t = tmp();
        let to = |p: &str| if far { t.d(p) } else { t.c(&format!("na\\{p}")) };
        for f in [
            "p\\src\\a",
            "p\\node_modules\\m",
            "p\\assets\\deep\\g",
            "p\\assets\\o",
            "p\\doc\\d",
            "b\\1",
            "bk\\x\\1",
            "n\\1",
        ] {
            put(&t.c(f), f)
        }
        let (r, e) = go(vec![
            op(Move, &t.c("p"), &to("p2")),
            op(Delete, &t.c("p\\node_modules"), ""),
            op(Move, &t.c("p\\assets"), &to("assets")),
            op(Move, &t.c("p\\assets\\deep"), &to("deep")),
            op(Rename, &t.c("p\\doc"), &to("p2\\docs")),
            op(Move, &t.c("n"), &t.c("p\\n")), // do środka tego, co się przenosi
            op(Delete, &t.c("bk\\x"), ""),
            op(Copy, &t.c("bk"), &to("bk")), // kopia przed usuwaniem wnętrza
            op(NewDir, &to("nowy\\pod"), ""),
            op(Move, &t.c("b"), &to("nowy\\b")),
        ]);
        assert_eq!((r.done, r.failed.len()), (10, 0), "{:?}", r.failed);
        for (f, c) in [
            ("p2\\src\\a", "p\\src\\a"),
            ("assets\\o", "p\\assets\\o"),
            ("deep\\g", "p\\assets\\deep\\g"),
            ("p2\\docs\\d", "p\\doc\\d"),
            ("p2\\n\\1", "n\\1"),
            ("bk\\x\\1", "bk\\x\\1"),
            ("nowy\\b\\1", "b\\1"),
        ] {
            assert_eq!(get(&to(f)), c)
        }
        for f in [t.c("p"), t.c("n"), t.c("b"), t.c("bk\\x"), to("p2\\node_modules"), to("p2\\assets"), to("p2\\doc")] {
            assert!(!there(&f), "{f}")
        }
        assert!(there(&to("nowy\\pod")) && there(&t.c("bk")));
        assert_eq!(e.done.load(Relaxed), e.total.load(Relaxed));
        // cofnięcie odtwarza układ sprzed przeniesień
        undo(
            history()
                .iter()
                .find(|h| matches!(&h.undo, Undo::MoveBack(v) if v.iter().any(|x| x.1 == t.c("p"))))
                .unwrap()
                .id,
        )
        .unwrap();
        for f in ["p\\src\\a", "p\\assets\\deep\\g", "p\\assets\\o", "p\\doc\\d", "b\\1", "n\\1"] {
            assert_eq!(get(&t.c(f)), f)
        }
    }
}
#[test]
fn failed_rescue_blocks_delete() {
    let t = tmp();
    for f in ["a\\keep\\1", "a\\2", "k\\1"] {
        put(&t.c(f), "x")
    }
    let lock = fs::OpenOptions::new().read(true).share_mode(1).open(t.c("a\\keep\\1")).unwrap();
    let (r, _) = go(vec![
        op(Delete, &t.c("a"), ""),
        op(Move, &t.c("a\\keep"), &t.d("keep")),
        op(Copy, &t.c("k"), &t.c("a")),
        op(Delete, &t.c("k"), ""),
    ]);
    drop(lock);
    assert_eq!((r.done, r.failed.len()), (0, 4), "{:?}", r.failed);
    assert!(there(&t.c("a\\keep\\1")) && there(&t.c("a\\2")) && there(&t.c("k\\1")));
}
#[test]
fn rescue_before_delete_in_any_order() {
    for late in [false, true] {
        for locked in [false, true] {
            let t = tmp();
            for f in ["a\\keep\\1", "a\\2"] {
                put(&t.c(f), "x")
            }
            let mut v = vec![op(Move, &t.c("a\\keep"), &t.d("keep")), op(Delete, &t.c("a"), "")];
            if late {
                v.reverse()
            }
            let mut p = Plan::default();
            for o in v {
                p.add(o).unwrap()
            }
            assert_eq!(errors(&p), Vec::<String>::new());
            let lock = locked.then(|| fs::OpenOptions::new().read(true).share_mode(1).open(t.c("a\\keep\\1")).unwrap());
            let r = execute(&p, H, &Exec::default());
            drop(lock);
            assert_eq!(
                (r.done, there(&t.c("a\\2")), there(&t.c("a\\keep\\1")), there(&t.d("keep\\1"))),
                if locked { (0, true, true, false) } else { (2, false, false, true) },
                "{:?}",
                r.failed
            );
        }
    }
    // operacja ratunkowa z niepoprawnym celem też wstrzymuje usunięcie
    let t = tmp();
    put(&t.c("a\\keep"), "x");
    assert_eq!(go(vec![op(Delete, &t.c("a"), ""), op(Move, &t.c("a\\keep"), &t.c("x|y"))]).0.failed.len(), 2);
    assert!(there(&t.c("a\\keep")));
}
/// Strumienie folderu jadą z nim; gdy dysk docelowy ich nie zna, oryginał zostaje.
#[test]
fn alternate_streams() {
    let t = tmp();
    put(&t.c("f\\1"), "x");
    put(&t.c("p"), "x");
    fs::write(t.c("f:dane"), "folder").unwrap();
    fs::write(t.c("p:dane"), "plik").unwrap();
    assert_eq!(sys::streams(&vp(&t.c("f"))).unwrap(), [(":dane:$DATA".into(), 6)]);
    if !t.1.starts_with("D:") {
        return;
    }
    run::FAT.set(true);
    for p in ["f", "p"] {
        let (r, _) = go(vec![op(Move, &t.c(p), &t.d(p))]);
        assert!(
            fails(&r).contains("nie zachowa dodatkowych danych (dane)") && there(&t.c(p)) && !there(&t.d(p)),
            "{r:?}"
        );
    }
    run::FAT.set(false);
    let (r, _) = go(vec![op(Move, &t.c("f"), &t.d("f")), op(Move, &t.c("p"), &t.d("p"))]);
    assert_eq!(
        (r.done, get(&t.d("f:dane")), get(&t.d("p:dane"))),
        (2, "folder".into(), "plik".into()),
        "{:?}",
        r.failed
    );
}
#[test]
fn flush_keeps_attributes() {
    let t = tmp();
    put(&t.c("ro"), "x");
    let p = vp(&t.c("ro"));
    sys::set_attrs(&p, 1 | 2).unwrap();
    sys::flush(&p).unwrap();
    assert_eq!(fs::metadata(&p).unwrap().file_attributes() & 3, 3);
}
#[test]
fn history_saved_before_copy() {
    let t = tmp();
    for f in ["a", "b", "k"] {
        put(&t.c(f), "x")
    }
    let (seen, b) = (Arc::new(Mutex::new(false)), t.c("b"));
    let s = seen.clone();
    when("plik", move || {
        *s.lock().unwrap() =
            history().iter().any(|h| matches!(&h.undo, Undo::MoveBack(v) if v.iter().any(|x| x.1 == b)))
    });
    let (r, _) =
        go(vec![op(Move, &t.c("a"), &t.c("a2")), op(Move, &t.c("b"), &t.c("b2")), op(Copy, &t.c("k"), &t.c("k2"))]);
    HOOK.with(|h| *h.borrow_mut() = None);
    assert!(r.done == 3 && *seen.lock().unwrap());
}
#[test]
fn undo_waits_its_turn() {
    let t = tmp();
    for f in ["a", "b"] {
        put(&t.c(f), "x")
    }
    go(vec![op(Move, &t.c("a"), &t.c("a2"))]);
    let id = entry(&t.c("a")).id;
    let got = Arc::new(Mutex::new(vec![]));
    let g = got.clone();
    when("operacja", move || g.lock().unwrap().push(undo(id).unwrap_err()));
    go(vec![op(Move, &t.c("b"), &t.c("b2"))]);
    let g = got.clone();
    when("cofanie", move || g.lock().unwrap().push(undo(id).unwrap_err()));
    undo(id).unwrap();
    HOOK.with(|h| *h.borrow_mut() = None);
    assert_eq!(*got.lock().unwrap(), ["Najpierw poczekaj na koniec planu", "Ten wpis jest już cofany"]);
    assert!(there(&t.c("a")) && there(&t.c("b2")));
}
#[test]
fn failed_inner_delete_does_not_break_move() {
    let t = tmp();
    for f in ["p\\a", "p\\nm\\1"] {
        put(&t.c(f), "x")
    }
    let h = Arc::new(std::sync::Mutex::new(Some(
        fs::OpenOptions::new().read(true).share_mode(1).open(t.c("p\\nm\\1")).unwrap(),
    )));
    let (h2, mut n) = (h.clone(), 0);
    HOOK.with(|k| {
        *k.borrow_mut() = Some(Box::new(move |s| {
            if s == "operacja" {
                n += 1;
                if n == 2 {
                    h2.lock().unwrap().take();
                }
            }
        }))
    });
    let (r, e) = go(vec![op(Move, &t.c("p"), &t.d("p")), op(Delete, &t.c("p\\nm"), "")]);
    assert_eq!((r.done, r.failed.len()), (1, 1), "{:?}", r.failed);
    assert!(there(&t.d("p\\nm\\1")) && there(&t.d("p\\a")) && !there(&t.c("p")));
    let s = e.status.lock().unwrap();
    assert!(
        s[0] == Status::Done
            && matches!(&s[1], Status::Failed(m) if m.contains("jest używany przez") && m.contains("p\\nm\\1")),
        "{s:?}"
    );
}
#[test]
fn injected_failures_leave_original() {
    let t = tmp();
    let mk = || {
        let _ = fs::remove_dir_all(t.c("s"));
        put(&t.c("s\\a"), "aaaa");
        put(&t.c("s\\p\\b"), vec![7u8; 3 << 20]);
        put(&t.c("s\\z"), "z")
    };
    let check = |r: &Report, msg: &str| {
        HOOK.with(|h| *h.borrow_mut() = None);
        assert!(r.done == 0 && fails(r).contains(msg), "{msg}: {:?}", r.failed);
        assert_eq!((get(&t.c("s\\a")).len(), fs::metadata(t.c("s\\p\\b")).unwrap().len()), (4, 3 << 20));
        no_junk(&t.0);
        no_junk(&t.1);
    };
    let one = || go(vec![op(Move, &t.c("s"), &t.d("nad\\s"))]).0;
    // cel pojawia się w trakcie
    for at in ["plik", "przed zmianą nazwy"] {
        mk();
        let d = t.d("nad\\s");
        when(at, move || put(&format!("{d}\\obce"), "obce"));
        check(&one(), "już istnieje");
        assert_eq!(get(&t.d("nad\\s\\obce")), "obce");
        fs::remove_dir_all(t.d("nad")).unwrap();
    }
    // oryginał zmienia się w trakcie: ten sam rozmiar, nowy plik, usunięty plik, także już po podmianie
    for at in ["skopiowane", "kopia na miejscu"] {
        mk();
        let f = t.c("s\\a");
        when(at, move || {
            std::thread::sleep(std::time::Duration::from_millis(30));
            fs::write(f, "bbbb").unwrap()
        });
        check(&one(), "zmienił się");
        assert_eq!(get(&t.c("s\\a")), "bbbb");
        mk();
        let f = t.c("s\\nowy");
        when(at, move || put(&f, "n"));
        check(&one(), "zmienił się");
        assert!(there(&t.c("s\\nowy")) && !there(&t.d("nad")));
    }
    // uszkodzona kopia o tym samym rozmiarze i dacie
    mk();
    let f = t.d("nad\\s.pixtree-part\\p\\b");
    when("skopiowane", move || {
        use std::io::{Seek, SeekFrom, Write};
        let mut h = fs::File::options().write(true).open(f).unwrap();
        h.seek(SeekFrom::Start(2 << 20)).unwrap();
        h.write_all(b"!").unwrap()
    });
    check(&one(), "zawartość kopii różni się");
    // brakujący plik w kopii
    mk();
    let f = t.d("nad\\s.pixtree-part\\z");
    when("skopiowane", move || fs::remove_file(f).unwrap());
    check(&one(), "kopia różni się");
    // plik zablokowany przed startem i tuż przed usunięciem oryginału
    mk();
    let l = fs::OpenOptions::new().read(true).share_mode(1).open(t.c("s\\p\\b")).unwrap();
    check(&one(), "jest używany przez");
    drop(l);
    let held = Arc::new(std::sync::Mutex::new(None));
    let (h, f) = (held.clone(), t.c("s\\p\\b"));
    when("kopia na miejscu", move || *h.lock().unwrap() = Some(fs::File::open(f).unwrap()));
    check(&one(), "jest używany przez");
    held.lock().unwrap().take();
    assert!(!there(&t.d("nad")));
    // stary śmieć po awarii nie jest ruszany ani nie przeszkadza
    put(&t.d("nad\\s.pixtree-part\\stare"), "stare");
    assert_eq!(one().done, 1);
    assert_eq!(get(&t.d("nad\\s.pixtree-part\\stare")), "stare");
}
#[test]
fn stop_and_pause() {
    let t = tmp();
    put(&t.c("s\\duży"), vec![1u8; 40 << 20]);
    put(&t.c("x"), "x");
    let e = Arc::new(Exec::default());
    let e2 = e.clone();
    when("bajty", move || e2.stop.store(true, Relaxed));
    let r = execute(&plan(vec![op(Move, &t.c("s"), &t.d("nad\\s")), op(Delete, &t.c("x"), "")]), H, &e);
    HOOK.with(|h| *h.borrow_mut() = None);
    assert_eq!((r.done, r.failed.len()), (0, 0));
    assert_eq!(*e.status.lock().unwrap(), [Status::Skipped, Status::Skipped]);
    assert!(there(&t.c("s\\duży")) && there(&t.c("x")) && !there(&t.d("nad")));
    let e = Exec::default();
    e.pause.store(true, Relaxed);
    std::thread::scope(|s| {
        let h = s.spawn(|| execute(&plan(vec![op(Move, &t.c("x"), &t.c("y"))]), H, &e));
        std::thread::sleep(std::time::Duration::from_millis(400));
        assert!(there(&t.c("x")) && *e.status.lock().unwrap() == [Status::Waiting]);
        e.pause.store(false, Relaxed);
        assert_eq!(h.join().unwrap().done, 1);
    });
    // pauza w trakcie kopiowania i w trakcie porównywania; z pauzy można też zatrzymać
    for (at, stop) in [("bajty", false), ("skopiowane", false), ("bajty", true)] {
        let e = Arc::new(Exec::default());
        let (e2, e3, src, dst) = (e.clone(), e.clone(), t.c("s"), t.c("kopia"));
        let h = std::thread::spawn(move || {
            when(at, move || e2.pause.store(true, Relaxed));
            execute(&plan(vec![op(Copy, &src, &dst)]), H, &e3)
        });
        while !e.pause.load(Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(5))
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        let n = e.done.load(Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(300));
        assert!(!h.is_finished() && e.done.load(Relaxed) == n && !there(&t.c("kopia")));
        if stop {
            e.stop.store(true, Relaxed)
        } else {
            e.pause.store(false, Relaxed)
        }
        assert_eq!(h.join().unwrap().done, !stop as usize);
        assert_eq!(there(&t.c("kopia")), !stop);
        if !stop {
            fs::remove_dir_all(t.c("kopia")).unwrap()
        }
    }
}
#[test]
fn recycle_and_undo() {
    let t = tmp();
    put(&t.c("poza\\straznik"), "żyję");
    for (i, f) in [t.c("kosz ż"), t.d("kosz ż")].iter().enumerate() {
        put(&format!("{f}\\a\\b.txt"), "treść");
        sys::set_attrs(&vp(&format!("{f}\\a\\b.txt")), 1).unwrap();
        junction(&format!("{f}\\link"), &t.c("poza"));
        if i == 0 {
            let id = recycle(&[f.clone(), format!("{f}\\a")], "Agent: test").ok();
            assert_eq!(id, Some(entry(f).id))
        } else {
            let r = execute(&plan(vec![op(Delete, f, "")]), Opts { hash: false, permanent: false }, &Exec::default());
            assert_eq!((r.done, r.freed), (1, 0), "{:?}", r.failed);
        }
        assert!(!there(f));
        let h = entry(f);
        assert_eq!((h.freed, &h.undo, h.text.contains('(')), (0, &Undo::Restore(vec![f.clone()]), true));
        // zajęte miejsce: nic nie nadpisujemy, wpis zostaje do ponowienia
        put(f, "obce");
        assert!(undo(h.id).unwrap_err().contains("coś już jest"));
        assert_eq!(get(f), "obce");
        fs::remove_file(f).unwrap();
        undo(h.id).unwrap();
        assert_eq!(
            (get(&format!("{f}\\a\\b.txt")), get(&format!("{f}\\link\\straznik"))),
            ("treść".into(), "żyję".into())
        );
        assert!(in_bin(f, 0).is_none());
    }
    // samo dowiązanie: znika link, nie cel
    junction(&t.c("l"), &t.c("poza"));
    recycle(&[t.c("l")], "Ty").ok();
    assert!(!there(&t.c("l")) && there(&t.c("poza\\straznik")));
    undo(entry(&t.c("l")).id).unwrap();
    assert_eq!(delete_forever(&[t.c("l")], "Ty").ok(), None);
    assert!(!there(&t.c("l")) && there(&t.c("poza\\straznik")));
    // plik w użyciu: zostaje w całości
    put(&t.c("uzywany\\1"), "1");
    put(&t.c("uzywany\\2"), "2");
    let l = fs::OpenOptions::new().read(true).share_mode(1).open(t.c("uzywany\\2")).unwrap();
    for e in [recycle(&[t.c("uzywany")], "Ty"), delete_forever(&[t.c("uzywany")], "Ty")] {
        assert!(e.bad().contains("jest używany przez"))
    }
    // częściowe niepowodzenie: wiadomo, co zniknęło, i da się to cofnąć
    put(&t.c("wolny"), "w");
    let r = recycle(&[t.c("uzywany"), t.c("wolny")], "Ty");
    assert!(r.gone == [false, true] && r.err.is_some(), "{r:?}");
    undo(r.id.unwrap()).unwrap();
    assert_eq!(get(&t.c("wolny")), "w");
    drop(l);
    assert!(there(&t.c("uzywany\\1")) && there(&t.c("uzywany\\2")));
    // chronione odrzuca całą prośbę
    assert!(recycle(&[t.c("uzywany"), "C:\\Windows\\System32".into()], "Ty").bad().contains("systemu"));
    assert!(there(&t.c("uzywany")));
}
/// Plik większy niż Kosz (rzadki, więc nie zajmuje miejsca). Sama powłoka usunęłaby go na zawsze, więc nie wolno jej o to prosić.
#[test]
fn too_big_for_bin() {
    let t = tmp();
    let f = t.c("ogromny");
    fs::write(&f, "x").unwrap();
    assert!(std::process::Command::new("fsutil").args(["sparse", "setflag", &f]).output().unwrap().status.success());
    fs::File::options().write(true).open(&f).unwrap().set_len(2 << 40).unwrap();
    let e = recycle(&[f.clone()], "Ty").bad();
    assert!(e.contains("nie zmieści się w Koszu"), "{e}");
    assert!(there(&f));
}
/// Liczy się wolne miejsce w Koszu, nie cała pojemność.
#[test]
fn bin_room_counts_used() {
    let has = |r: Option<String>, s: &str| assert!(r.as_ref().is_some_and(|r| r.contains(s)), "{r:?}");
    assert_eq!(run::refuse(40, 100, Some(50)), None);
    has(run::refuse(60, 100, Some(50)), "Opróżnij Kosz");
    has(run::refuse(1, 100, None), "nie mogę sprawdzić");
    has(run::refuse(100, 100, Some(0)), "Usuń na stałe");
    let t = tmp();
    put(&t.c("x"), vec![1u8; 5 << 20]);
    let v = sys::volume(&vp(&t.0)).unwrap();
    let was = sys::bin_used(&v).unwrap();
    let id = recycle(&[t.c("x")], "Ty").ok().unwrap();
    let is = sys::bin_used(&v).unwrap();
    undo(id).unwrap();
    assert!(is >= was + (5 << 20), "{was} {is}");
}
/// Długie ścieżki w środku: w całości do Kosza i z powrotem, albo odmowa; nigdy na stałe.
#[test]
fn recycle_deep_folder() {
    let t = tmp();
    let s = t.c("gleboki");
    let deep = (0..20).fold(s.clone(), |a, i| format!("{a}\\bardzo długa nazwa folderu {i}"));
    put(&format!("{deep}\\x"), "x");
    recycle(&[s.clone()], "Ty").ok();
    assert!(!there(&s));
    undo(entry(&s).id).unwrap();
    assert_eq!(get(&format!("{deep}\\x")), "x");
    assert!(recycle(&[deep.clone()], "Ty").bad().contains("za długa dla Kosza") && there(&deep));
    delete_forever(&[deep.clone()], "Ty").ok();
    assert!(!there(&deep) && there(&s));
}
#[test]
fn protected_places() {
    let ok = |p: &str| assert_eq!(protected(p, &[]), None, "{p}");
    let no = |p: &str| assert!(protected(p, &[]).is_some(), "{p}");
    let home = std::env::var("USERPROFILE").unwrap();
    for p in [
        "C:\\",
        "c:",
        "D:\\",
        "C:/",
        "\\\\?\\C:\\",
        "",
        "x",
        "\\",
        "C:\\Windows",
        "c:/windows/",
        "C:\\WINDOWS.",
        "C:\\Windows ",
        "C:\\Windows. .\\System32",
        "\\\\?\\C:\\Windows\\System32\\x.dll",
        "\\\\.\\C:\\Windows",
        "C:\\Windows\\notepad.exe",
        "C:\\x\\..\\Windows",
        "C:\\.\\Windows",
        "C:\\\\Windows",
        "C:\\Windows::$INDEX_ALLOCATION",
        "C:\\Program Files",
        "C:\\Program Files\\App\\a.exe",
        "C:\\Program Files (x86)\\x",
        "C:\\PROGRA~1",
        "C:\\PROGRA~1\\Common Files",
        "C:\\ProgramData",
        "C:\\Users",
        "C:\\Users\\Public",
        "C:\\Users\\ktokolwiek",
        "C:\\$Recycle.Bin",
        "D:\\$RECYCLE.BIN\\S-1-5",
        "D:\\System Volume Information\\x",
        "C:\\pagefile.sys",
        "C:\\hiberfil.sys",
        "C:\\swapfile.sys",
        "\\\\localhost\\C$\\Windows",
        "\\\\127.0.0.1\\c$",
        "C:\\Documents and Settings",
        "\\\\?\\GLOBALROOT\\Device\\HarddiskVolume3\\Windows",
        "X:\\wsl\\ext4.vhdx",
    ] {
        no(p)
    }
    for p in [
        "",
        "\\",
        "\\AppData",
        "\\AppData\\Local",
        "\\appdata\\roaming\\",
        "\\AppData\\LocalLow",
        "\\AppData\\Local\\Docker\\wsl\\disk\\docker_data.vhdx",
    ] {
        no(&format!("{home}{p}"))
    }
    no(std::env::current_exe().unwrap().to_str().unwrap());
    no(std::env::current_exe().unwrap().parent().unwrap().to_str().unwrap());
    let vol = sys::volume(&vp("C:\\")).unwrap().id;
    no(&format!("{vol}Windows"));
    for p in [
        "C:\\Windows.old",
        "C:\\Programy",
        "C:\\Users\\x\\AppData\\Local\\App\\cache",
        "C:\\ProgramData\\App",
        "C:\\dane\\Windows",
        "D:\\Windowsik",
    ] {
        ok(p)
    }
    ok(&format!("{home}\\Documents\\x"));
    ok(&format!("{home}\\AppData\\Local\\SomeApp\\cache"));
    // dowiązania do miejsc chronionych
    let t = tmp();
    junction(&t.c("w"), "C:\\Windows");
    for p in ["w", "w\\System32", "W.\\notepad.exe"] {
        no(&t.c(p))
    }
    ok(&t.0); // sam folder z dowiązaniem wolno usunąć, bo nie wchodzimy do środka
              // lista użytkownika: miejsce, wnętrze i foldery nad nim, także przez dowiązanie
    fs::create_dir_all(t.c("a\\wazne\\x")).unwrap();
    junction(&t.c("j"), &t.c("a"));
    let ex = [t.c("A/wazne/")];
    for p in ["a", "a\\wazne", "a\\WAZNE\\x\\y", "j\\wazne", "j"] {
        assert!(protected(&t.c(p), &ex).is_some(), "{p}")
    }
    assert_eq!(protected(&t.c("a\\inne"), &ex), None);
    // wykonanie samo sprawdza ochronę, nawet przez dowiązanie
    put(&t.c("a\\wazne\\x\\1"), "1");
    set_protected(vec![t.c("a\\wazne")]);
    let (r, _) = go(vec![
        op(Delete, &t.c("a"), ""),
        op(Delete, &t.c("w\\notepad.exe"), ""),
        op(Move, &t.c("j\\wazne"), &t.d("w")),
    ]);
    let e = delete_forever(&[t.c("a")], "Ty");
    set_protected(vec![]);
    assert!(r.done == 0 && r.failed.len() == 3 && e.err.is_some(), "{r:?}");
    assert!(there(&t.c("a\\wazne\\x\\1")) && there("C:\\Windows\\notepad.exe"));
}
#[test]
fn history_survives_damage() {
    let t = tmp();
    put(&t.c("h1"), "1");
    assert_eq!(go(vec![op(Rename, &t.c("h1"), &t.c("H1"))]).0.done, 1);
    let a = entry(&t.c("h1"));
    use std::io::Write;
    fs::File::options()
        .append(true)
        .open(px_core::data_dir().join("history.jsonl"))
        .unwrap()
        .write_all(b"{\"id\":1,\"when\":\xff\xfe urwane")
        .unwrap();
    put(&t.c("h2"), "1");
    delete_forever(&[t.c("h2")], "Agent: X").ok();
    let b = entry(&t.c("h2"));
    assert!(
        entry(&t.c("h1")).id == a.id
            && b.id > a.id
            && b.who == "Agent: X"
            && b.freed == 1
            && b.undo == Undo::Impossible
    );
    assert!(undo(b.id).is_err() && undo(5).is_err());
    let h = history();
    assert!(h.windows(2).all(|w| w[0].id > w[1].id));
}
#[test]
fn verbs_reject_bad_paths() {
    for f in [open, show_in_explorer, open_terminal, properties] {
        assert!(f("C:\\nie ma takiego & calc").is_err() && f("calc").is_err())
    }
    assert_eq!(run::measure("C:\\nie ma takiego"), (0, 0));
}
