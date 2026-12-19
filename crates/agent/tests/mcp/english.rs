//! Strona angielska w osobnym procesie: `lang` w okno.json, bez zmiany języka w procesie testów.
use crate::support::{Mcp, Tmp};
use serde_json::json;

#[test]
fn english() {
    let d = Tmp::new("en");
    std::fs::write(d.home().join("okno.json"), r#"{"lang":2}"#).unwrap();
    let text = |a: &[&str]| {
        let o = d.cli(a);
        String::from_utf8(o.stdout).unwrap() + &String::from_utf8(o.stderr).unwrap()
    };
    assert!(text(&["--help"]).contains("Usage: pixtree-cli <command>"));
    assert!(text(&["scan"]).contains("Command scan: not enough arguments"));
    let root = d.data("");
    let t = text(&["find", "*.mp4", "--in", &root]);
    assert!(t.contains("1 match, total 48.8 KB"), "{t}");
    let plan = d.0.join("plan.txt");
    std::fs::write(&plan, "delete \"C:\\Windows\"\n").unwrap();
    let t = text(&["plan", plan.to_str().unwrap()]);
    assert!(t.contains("1 operation\n") && t.contains("ERROR: ") && t.contains("Windows system folder"), "{t}");
    // serwer MCP też bierze język z okno.json: widać to w dzienniku dla okna
    let mut m = Mcp::new(&d.home(), "");
    assert!(m.bad("delete", json!({})).starts_with("Refused"));
    m.end();
    let log = std::fs::read_to_string(d.home().join("dziennik.jsonl")).unwrap();
    assert!(log.contains("\"unknown agent\"") && log.contains("connected") && log.contains("refused"), "{log}");
}
