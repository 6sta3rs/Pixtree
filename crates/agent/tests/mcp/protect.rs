//! Lista „Chroń przed usunięciem” z okna obowiązuje też w konsoli i w trwającej sesji MCP.
use crate::support::{Mcp, Tmp};
use serde_json::json;

#[test]
fn window_protection_applies_to_agents() {
    let d = Tmp::new("protect");
    let okno = d.home().join("okno.json");
    let set = |p: &[String]| std::fs::write(&okno, json!({ "lang": 1, "protect": p }).to_string()).unwrap();
    let plan = d.0.join("plan.txt");
    std::fs::write(&plan, format!("delete \"{}\"\n", d.data("kopie"))).unwrap();
    let cli = || {
        let o = d.cli(&["plan", plan.to_str().unwrap()]);
        (o.status.code().unwrap(), String::from_utf8(o.stdout).unwrap() + &String::from_utf8(o.stderr).unwrap())
    };
    let del = json!([{ "action": "delete", "path": d.data("kopie") }]);
    let mut m = Mcp::new(&d.home(), "Codex");
    let mut free = || m.ok("plan_check", json!({ "operations": del }))["ok"] == true;

    assert!(cli().0 == 0 && free());
    // zmiana w oknie działa od razu; folder nad chronionym też jest chroniony
    set(&[d.data("kopie\\1.bin")]);
    let (code, text) = cli();
    assert!(code == 1 && text.contains("chronione w ustawieniach"), "{text}");
    assert!(!free());
    // uszkodzony albo brakujący plik nie zdejmuje ochrony już wczytanej, a bez niej niczego nie przepuszcza
    std::fs::write(&okno, "{zepsute").unwrap();
    assert!(!free());
    let (code, text) = cli();
    assert!(code == 1 && text.contains("okno.json"), "{text}");
    std::fs::remove_file(&okno).unwrap();
    assert!(!free());
    // zdjęcie ochrony w oknie też działa od razu
    set(&[]);
    assert!(free() && cli().0 == 0);
    set(&[d.data("kopie")]);
    let e = m.bad("propose_changes", json!({ "reason": "test", "changes": del }));
    assert!(e.contains("protected"), "{e}");
    m.end();
}
