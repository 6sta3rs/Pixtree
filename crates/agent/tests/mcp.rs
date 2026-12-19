//! Cały serwer przez potoki, na własnym folderze w %TEMP%. Niczego poza nim nie dotyka.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};

struct Tmp(PathBuf);
impl Tmp {
    fn new(n: &str) -> Tmp {
        let d = std::env::temp_dir().join(format!("px-agent-{n}-{}", std::process::id()));
        std::fs::create_dir_all(d.join("home")).unwrap();
        let f = |p: &str, len: usize| {
            let p = d.join("dane").join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, vec![b'x'; len]).unwrap()
        };
        f("projekt\\node_modules\\a.js", 3000);
        f("projekt\\kod.rs", 10);
        f("Zażółć gęślą\\film.mp4", 50_000);
        f("kopie\\1.bin", 2_000_000);
        f("kopie\\2.bin", 2_000_000);
        Tmp(d)
    }
    fn data(&self, p: &str) -> String {
        let d = self.0.join("dane");
        if p.is_empty() { d } else { d.join(p) }.to_string_lossy().into_owned()
    }
    fn home(&self) -> PathBuf {
        self.0.join("home")
    }
    fn cli(&self, a: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_pixtree-cli")).args(a).env("PIXTREE_HOME", self.home()).output().unwrap()
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Mcp {
    c: Child,
    i: Option<ChildStdin>,
    o: BufReader<ChildStdout>,
    id: u64,
}
impl Mcp {
    fn raw(home: &Path) -> Mcp {
        let mut c = Command::new(env!("CARGO_BIN_EXE_pixtree-cli"))
            .arg("mcp")
            .env("PIXTREE_HOME", home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Mcp { i: c.stdin.take(), o: BufReader::new(c.stdout.take().unwrap()), c, id: 0 }
    }
    fn new(home: &Path, name: &str) -> Mcp {
        let mut m = Mcp::raw(home);
        let r = m.ask("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": name, "version": "1" } }));
        assert_eq!(
            (&r["result"]["protocolVersion"], &r["result"]["serverInfo"]["name"]),
            (&json!("2025-06-18"), &json!("pixtree"))
        );
        m.put(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string());
        m
    }
    fn put(&mut self, s: &str) {
        let i = self.i.as_mut().unwrap();
        writeln!(i, "{s}").unwrap();
        i.flush().unwrap()
    }
    fn get(&mut self) -> Value {
        let mut s = String::new();
        self.o.read_line(&mut s).unwrap();
        serde_json::from_str(&s).unwrap_or_else(|e| panic!("{e}: {s}"))
    }
    fn ask(&mut self, m: &str, p: Value) -> Value {
        self.id += 1;
        self.put(&json!({ "jsonrpc": "2.0", "id": self.id, "method": m, "params": p }).to_string());
        let r = self.get();
        assert_eq!((&r["jsonrpc"], &r["id"]), (&json!("2.0"), &json!(self.id)), "{r}");
        r
    }
    /// (isError, pierwszy tekst, wszystkie teksty)
    fn call(&mut self, t: &str, a: Value) -> (bool, String, usize) {
        let r = self.ask("tools/call", json!({ "name": t, "arguments": a }));
        let c = r["result"]["content"].as_array().unwrap_or_else(|| panic!("{r}"));
        (r["result"]["isError"] == true, c[0]["text"].as_str().unwrap().into(), c.len())
    }
    fn ok(&mut self, t: &str, a: Value) -> Value {
        let (e, s, _) = self.call(t, a);
        assert!(!e, "{t}: {s}");
        serde_json::from_str(&s).unwrap()
    }
    fn bad(&mut self, t: &str, a: Value) -> String {
        let (e, s, _) = self.call(t, a);
        assert!(e, "{t}: {s}");
        s
    }
    /// Zamknięcie stdin kończy serwer.
    fn end(mut self) {
        self.i = None;
        assert!(self.c.wait().unwrap().success())
    }
}

#[test]
fn whole_session() {
    let d = Tmp::new("mcp");
    let mut m = Mcp::new(&d.home(), "Codex");
    let home = d.home();

    let r = m.ask("tools/list", json!({}));
    let names: Vec<&str> = r["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            assert_eq!(t["inputSchema"]["type"], "object");
            t["name"].as_str().unwrap()
        })
        .collect();
    assert_eq!(
        names,
        [
            "list_drives",
            "scan",
            "tree",
            "find",
            "file_types",
            "largest_files",
            "plan_show",
            "plan_check",
            "propose_changes",
            "proposal_status"
        ]
    );
    assert!(m.ok("list_drives", json!({}))["drives"].as_array().is_some_and(|v| !v.is_empty()));

    assert!(m.bad("find", json!({ "query": "x" })).contains("scan"));
    let root = d.data("");
    let mut r = m.ok("scan", json!({ "root": root, "wait_seconds": 0 }));
    if r["status"] == "running" {
        r = m.ok("scan", json!({ "root": root }))
    }
    assert_eq!((&r["status"], &r["files"]), (&json!("done"), &json!(5)));

    let t = m.ok("tree", json!({ "path": root, "depth": 2 }));
    assert_eq!(t["bytes"], 4_053_010);
    assert_eq!(
        (&t["children"][0]["name"], &t["children"][0]["children"].as_array().unwrap().len()),
        (&json!("kopie"), &2)
    );
    assert_eq!(m.ok("tree", json!({ "path": root, "limit": 1 }))["children"][1]["omitted"], 2);
    assert!(m.bad("tree", json!({ "path": d.data("nie ma") })).contains("not in the scan"));

    let f = m.ok("find", json!({ "query": "node_modules" }));
    assert_eq!(
        (&f["matches"], &f["results"][0]["path"], &f["results"][0]["bytes"]),
        (&json!(1), &json!(d.data("projekt\\node_modules")), &json!(3000))
    );
    assert_eq!(
        m.ok("find", json!({ "query": "*.mp4", "path": d.data("zażółć GĘŚLĄ") }))["results"][0]["path"],
        d.data("Zażółć gęślą\\film.mp4")
    );
    assert_eq!(m.ok("find", json!({ "query": "*.mp4", "path": d.data("kopie") }))["matches"], 0);
    assert_eq!(m.ok("file_types", json!({}))["results"][0]["ext"], "bin");
    assert_eq!(m.ok("largest_files", json!({ "limit": 3 }))["results"].as_array().unwrap().len(), 3);

    // plan jest czytany, a sprawdzenie niczego nie zapisuje
    assert_eq!(m.ok("plan_show", json!({}))["operations"], 0);
    std::fs::write(home.join("plan.filemap"), format!("delete \"{}\"\n", d.data("kopie"))).unwrap();
    let p = m.ok("plan_show", json!({}));
    assert_eq!(
        (&p["operations"], &p["items"][0]["action"], &p["summary"]["delete"]["bytes"]),
        (&json!(1), &json!("delete"), &json!(4_000_000)),
        "{p}"
    );
    let c = m.ok("plan_check", json!({ "operations": [{ "action": "delete", "path": "C:\\Windows" }] }));
    assert_eq!(c["ok"], false);

    // propozycja: wszystko albo nic, rozmiary ze skanu
    for (a, why) in [
        (json!({ "action": "delete", "path": "C:\\Windows\\System32" }), "protected"),
        (json!({ "action": "delete", "path": "C:\\" }), "protected"),
        (json!({ "action": "delete", "path": home }), "protected"),
        (json!({ "action": "delete", "path": d.data("nie ma") }), "no such file"),
        (json!({ "action": "delete", "path": "\\\\serwer\\udzial\\x" }), "drive letter"),
        (json!({ "action": "delete", "path": d.data("..\\home") }), "not a valid"),
        (json!({ "action": "move", "path": d.data("projekt") }), "destination is required"),
        (json!({ "action": "move", "path": d.data("projekt"), "destination": d.data("projekt\\x") }), "error"),
        (json!({ "action": "move", "path": d.data("projekt"), "destination": "C:\\Windows\\projekt" }), "protected"),
        (json!({ "action": "delete", "path": d.data("kopie\\1.bin") }), "item 0"),
        (json!({ "action": "wipe", "path": d.data("kopie") }), "not one of"),
    ] {
        let s = m.bad(
            "propose_changes",
            json!({ "reason": "test", "changes": [{ "action": "delete", "path": d.data("kopie") }, a] }),
        );
        assert!(s.contains(why), "{why}: {s}");
    }
    assert!(m
        .bad("propose_changes", json!({ "reason": " ", "changes": [{ "action": "delete", "path": d.data("kopie") }] }))
        .contains("reason"));
    assert!(!home.join("propozycje").exists(), "odrzucone propozycje nie zostawiają śladu");
    let r = m.ok("propose_changes", json!({ "reason": "Stare kopie", "changes": [
        { "action": "delete", "path": d.data("kopie"), "why": "da się odtworzyć" }, { "action": "rename", "path": d.data("projekt"), "destination": "projekt 2" }] }));
    assert_eq!((&r["status"], &r["bytes"]), (&json!("waiting_for_user"), &json!(4_003_010)));
    let id = r["id"].as_str().unwrap().to_string();
    assert!(
        Path::new(&d.data("kopie\\1.bin")).exists() && Path::new(&d.data("projekt")).exists(),
        "propozycja niczego nie zmienia"
    );
    assert_eq!(m.ok("proposal_status", json!({ "id": id }))["status"], "waiting_for_user");

    // strona okna: ta sama biblioteka, ten sam folder danych
    std::env::set_var("PIXTREE_HOME", &home);
    let v = px_agent::proposals();
    assert_eq!(
        (v.len(), v[0].who.as_str(), v[0].items[0].size, v[0].items[0].why.as_str()),
        (1, "Codex", 4_000_000, "da się odtworzyć")
    );
    assert_eq!(
        v[0].items[1].op,
        px_plan::Op {
            kind: px_plan::Kind::Rename,
            src: d.data("projekt"),
            dst: d.data("projekt 2"),
            task: String::new()
        }
    );
    px_agent::close(&id, "Odrzucone: to jeszcze potrzebne");
    assert_eq!(m.call("list_drives", json!({})).2, 2, "decyzja dochodzi przy następnym pytaniu");
    assert_eq!(m.call("list_drives", json!({})).2, 1);
    assert!(m.ok("proposal_status", json!({ "id": id }))["outcome"].as_str().unwrap().contains("potrzebne"));
    assert_eq!(m.ok("proposal_status", json!({}))["decided"][0]["id"], id);

    // brak narzędzi, które coś zmieniają
    for t in ["delete", "execute_plan", "move_file"] {
        assert!(m.bad(t, json!({ "path": d.data("kopie") })).contains("propose_changes"))
    }
    assert!(Path::new(&d.data("kopie\\1.bin")).exists());
    let l = px_agent::log_tail(100);
    assert!(l
        .iter()
        .any(|l| l.error && l.who == "Codex" && l.text == "delete: odmowa, agent nie może zmieniać plików"));
    assert!(l.iter().any(|l| !l.error && l.text.starts_with("find: node_modules")));

    // ustawienia obowiązują od razu, w trwającej sesji
    use px_agent::{set_config, Access, Config};
    set_config(&Config { access: Access::SearchOnly, ..Default::default() }).unwrap();
    m.ok("find", json!({ "query": "kod.rs" }));
    for t in ["plan_show", "plan_check", "propose_changes"] {
        assert!(m.bad(t, json!({})).contains("only search"))
    }
    for (c, s) in [
        (Config { access: Access::Off, ..Default::default() }, "turned off"),
        (Config { paused: true, ..Default::default() }, "paused"),
        (Config { blocked: vec!["codex".into()], ..Default::default() }, "blocked"),
    ] {
        set_config(&c).unwrap();
        for t in ["list_drives", "scan", "tree", "find", "proposal_status"] {
            assert!(m.bad(t, json!({})).contains(s))
        }
    }
    set_config(&Config::default()).unwrap();

    // zapisany skan zmieniony z zewnątrz jest wczytywany na nowo
    std::fs::write(d.data("nowy.dat"), "abc").unwrap();
    assert_eq!(m.ok("find", json!({ "query": "nowy.dat" }))["matches"], 0);
    assert!(d.cli(&["skan", &root, "--zapisz"]).status.success());
    assert_eq!(m.ok("find", json!({ "query": "nowy.dat" }))["matches"], 1);
    m.end();
}

#[test]
fn protocol_errors() {
    let d = Tmp::new("proto");
    let mut m = Mcp::raw(&d.home());
    let code = |v: &Value| v["error"]["code"].as_i64().unwrap_or(0);
    assert_eq!(code(&m.ask("tools/list", json!({}))), -32002);
    let r = m.ask("initialize", json!({ "protocolVersion": "1999-01-01", "clientInfo": { "name": "x" } }));
    assert_eq!(r["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(
        code(&m.ask("initialize", json!({ "protocolVersion": "2025-06-18", "clientInfo": { "name": "inny" } }))),
        -32600
    );
    m.put("{zepsute");
    let r = m.get();
    assert_eq!((code(&r), &r["id"]), (-32700, &Value::Null));
    for s in [
        "[]",
        "5",
        "{\"jsonrpc\":\"2.0\",\"id\":1}",
        "{\"id\":1,\"method\":\"ping\"}",
        "{\"jsonrpc\":\"2.0\",\"id\":null,\"method\":\"ping\"}",
    ] {
        m.put(s);
        assert_eq!(code(&m.get()), -32600, "{s}")
    }
    m.put(""); // pusty wiersz i nieznane powiadomienie: cisza
    m.put("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/cos\"}");
    assert_eq!(m.ask("ping", json!({}))["result"], json!({}));
    assert_eq!(code(&m.ask("resources/list", json!({}))), -32601);
    assert_eq!(code(&m.ask("tools/call", json!({}))), -32602);
    assert_eq!(code(&m.ask("tools/call", json!({ "name": "abrakadabra" }))), -32602);
    m.put("[{\"jsonrpc\":\"2.0\",\"id\":\"a\",\"method\":\"ping\"},{\"jsonrpc\":\"2.0\",\"method\":\"notifications/x\"},7]");
    let r = m.get();
    assert_eq!((r.as_array().unwrap().len(), &r[0]["id"], code(&r[1])), (2, &json!("a"), -32600));
    for (t, a) in [
        ("find", json!({})),
        ("find", json!({ "query": 5 })),
        ("tree", json!({ "limit": 0 })),
        ("tree", json!({ "limit": 1e9 })),
        ("tree", json!({ "sciezka": "C:\\" })),
        ("scan", json!({ "root": "\\\\x\\y" })),
        ("propose_changes", json!({ "reason": "a", "changes": [] })),
        ("propose_changes", json!({ "reason": "a", "changes": ["x"] })),
        ("find", json!([])),
    ] {
        m.bad(t, a);
    }
    m.put(
        &json!({ "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 777 } }).to_string(),
    );
    m.put("{\"jsonrpc\":\"2.0\",\"id\":777,\"method\":\"tools/call\",\"params\":{\"name\":\"list_drives\"}}");
    assert_eq!(m.ask("ping", json!({}))["result"], json!({}));
    m.end();
}

#[test]
fn console() {
    let d = Tmp::new("cli");
    let root = d.data("");
    let run = |a: &[&str]| {
        let o = d.cli(a);
        (o.status.code().unwrap(), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
    };
    let js = |a: &[&str]| -> Value {
        let (c, o, e) = run(a);
        assert_eq!(c, 0, "{a:?} {o} {e}");
        serde_json::from_str(&o).unwrap()
    };
    assert_eq!(run(&[]).0, 2);
    assert!(
        run(&["--help"]).1.contains("szukaj")
            && run(&["zle"]).0 == 2
            && run(&["drzewo"]).0 == 2
            && run(&["dyski", "--zapisz"]).0 == 2
    );
    assert_eq!(run(&["skan", &d.data("nie ma")]).0, 1);
    assert!(run(&["dyski"]).1.contains("C:\\"));
    // bez zapisu: skanuje na bieżąco
    assert_eq!(js(&["drzewo", &root, "--json"])["files"], 5);
    let (c, o, _) = run(&["skan", &root, "--zapisz"]);
    assert!(c == 0 && o.contains("Zapisano:") && o.contains("kopie\\"), "{o}");
    let (c, o, e) = run(&["tree", &root, "--depth", "2", "-n", "2"]);
    assert!(c == 0 && o.contains("1.bin") && o.contains("… i 1 więcej") && e.contains("Zapisany skan"), "{o}{e}");
    assert_eq!(js(&["szukaj", "ext:mp4", "--w", &root, "--json"])["matches"], 1);
    assert!(run(&["szukaj", "node_modules"]).1.contains("1 trafienie, razem"));
    assert_eq!(js(&["typy", &root, "--json"])["results"][0]["files"], 2);
    assert_eq!(js(&["largest", &root, "-n", "1", "--json"])["results"].as_array().unwrap().len(), 1);
    let v = js(&["duplikaty", &root, "--min", "1MB", "--json"]);
    assert_eq!((&v["groups"], &v["wasted_bytes"]), (&json!(1), &json!(2_000_000)));
    let csv = d.0.join("wynik.csv");
    assert!(js(&["csv", &root, csv.to_str().unwrap(), "--json"])["rows"].as_u64().unwrap() >= 5 && csv.exists());
    let plan = d.0.join("plan.txt");
    std::fs::write(&plan, format!("task a Sprzątanie\nmove \"{0}\\kopie\" -> \"{0}\\archiwum\" @a\n", root)).unwrap();
    let (c, o, e) = run(&["plan", plan.to_str().unwrap()]);
    assert!(c == 0 && o.contains("1 operacja") && o.contains("3,8 MB"), "{o}{e}");
    std::fs::write(&plan, "delete \"C:\\Windows\"\n").unwrap();
    assert!(run(&["plan", plan.to_str().unwrap()]).0 == 1);
    std::fs::write(&plan, "bzdura\n").unwrap();
    assert!(run(&["plan", plan.to_str().unwrap()]).0 == 1);
    assert!(Path::new(&d.data("kopie")).exists());
    assert_eq!(run(&["test", &root]).0, 2);
}
