//! Cały serwer przez potoki, na własnym folderze w %TEMP%. Niczego poza nim nie dotyka.
mod console;
mod english;
mod protect;
mod protocol;
mod support;

use serde_json::json;
use std::path::Path;
use support::{Mcp, Tmp};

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
            "list_notes",
            "answer_note",
            "proposal_status"
        ]
    );
    let notes = m.ok("list_notes", json!({}));
    assert_eq!((&notes["waiting"], &notes["naming"]), (&json!(0), &json!("Keep the language of existing names.")));
    assert!(["Polish", "English"].contains(&notes["reply_language"].as_str().unwrap()));
    let e = m.bad("answer_note", json!({ "id": "nie-ma", "answer": "x" }));
    assert!(e.contains("note") || e.contains("uwag"), "{e}");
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
