//! Folder testowy i klient MCP przez potoki.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};

pub struct Tmp(pub PathBuf);
impl Tmp {
    pub fn new(n: &str) -> Tmp {
        let d = std::env::temp_dir().join(format!("px-agent-{n}-{}", std::process::id()));
        std::fs::create_dir_all(d.join("home")).unwrap();
        // testy sprawdzają polskie teksty, a domyślnie język bierze się z Windows
        std::fs::write(d.join("home\\okno.json"), r#"{"lang":1}"#).unwrap();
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
    pub fn data(&self, p: &str) -> String {
        let d = self.0.join("dane");
        if p.is_empty() { d } else { d.join(p) }.to_string_lossy().into_owned()
    }
    pub fn home(&self) -> PathBuf {
        self.0.join("home")
    }
    pub fn cli(&self, a: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_pixtree-cli")).args(a).env("PIXTREE_HOME", self.home()).output().unwrap()
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub struct Mcp {
    c: Child,
    i: Option<ChildStdin>,
    o: BufReader<ChildStdout>,
    id: u64,
}
impl Mcp {
    pub fn raw(home: &Path) -> Mcp {
        let mut c = Command::new(env!("CARGO_BIN_EXE_pixtree-cli"))
            .arg("mcp")
            .env("PIXTREE_HOME", home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Mcp { i: c.stdin.take(), o: BufReader::new(c.stdout.take().unwrap()), c, id: 0 }
    }
    pub fn new(home: &Path, name: &str) -> Mcp {
        let mut m = Mcp::raw(home);
        let r = m.ask("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": name, "version": "1" } }));
        assert_eq!(
            (&r["result"]["protocolVersion"], &r["result"]["serverInfo"]["name"]),
            (&json!("2025-06-18"), &json!("pixtree"))
        );
        m.put(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string());
        m
    }
    pub fn put(&mut self, s: &str) {
        let i = self.i.as_mut().unwrap();
        writeln!(i, "{s}").unwrap();
        i.flush().unwrap()
    }
    pub fn get(&mut self) -> Value {
        let mut s = String::new();
        self.o.read_line(&mut s).unwrap();
        serde_json::from_str(&s).unwrap_or_else(|e| panic!("{e}: {s}"))
    }
    pub fn ask(&mut self, m: &str, p: Value) -> Value {
        self.id += 1;
        self.put(&json!({ "jsonrpc": "2.0", "id": self.id, "method": m, "params": p }).to_string());
        let r = self.get();
        assert_eq!((&r["jsonrpc"], &r["id"]), (&json!("2.0"), &json!(self.id)), "{r}");
        r
    }
    /// (isError, pierwszy tekst, wszystkie teksty)
    pub fn call(&mut self, t: &str, a: Value) -> (bool, String, usize) {
        let r = self.ask("tools/call", json!({ "name": t, "arguments": a }));
        let c = r["result"]["content"].as_array().unwrap_or_else(|| panic!("{r}"));
        (r["result"]["isError"] == true, c[0]["text"].as_str().unwrap().into(), c.len())
    }
    pub fn ok(&mut self, t: &str, a: Value) -> Value {
        let (e, s, _) = self.call(t, a);
        assert!(!e, "{t}: {s}");
        serde_json::from_str(&s).unwrap()
    }
    pub fn bad(&mut self, t: &str, a: Value) -> String {
        let (e, s, _) = self.call(t, a);
        assert!(e, "{t}: {s}");
        s
    }
    /// Zamknięcie stdin kończy serwer.
    pub fn end(mut self) {
        self.i = None;
        assert!(self.c.wait().unwrap().success())
    }
}
