use super::*;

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
