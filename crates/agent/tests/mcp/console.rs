use crate::support::Tmp;
use serde_json::{json, Value};
use std::path::Path;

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
    // „help” i „pomoc” to pomoc tylko jako polecenie, a dalej zwykłe słowo do szukania
    assert_eq!(js(&["find", "help", "--w", &root, "--json"])["matches"], 0);
    assert!(run(&["pomoc"]).1.contains("Użycie:") && run(&["find", "x", "--help"]).1.contains("Użycie:"));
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
