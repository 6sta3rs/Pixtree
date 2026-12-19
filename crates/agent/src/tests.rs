use super::*;
use crate::{
    files::dir,
    journal::{log_path, LOG_KEEP, LOG_MAX},
};
use px_plan::{Kind, Op};
/// Jeden test, bo PIXTREE_HOME jest wspólne dla całego procesu.
#[test]
fn round_trips() {
    let home = std::env::temp_dir().join(format!("px-agent-lib-{}", std::process::id()));
    std::env::set_var("PIXTREE_HOME", &home);

    assert_eq!(config(), Config::default());
    let c = Config { access: Access::SearchOnly, paused: true, blocked: vec!["Zły agent".into()] };
    set_config(&c).unwrap();
    assert_eq!(config(), c);
    std::fs::write(home.join("config.json"), "{zepsute").unwrap();
    assert_eq!(config().access, Access::Off, "uszkodzony plik nie może dać pełnego dostępu");

    assert!(proposals().is_empty());
    assert!(notes().is_empty());
    set_note("C:\\A\\b", "zła nazwa").unwrap();
    set_note("c:\\a\\B\\", "zmień na Projekty").unwrap(); // ta sama ścieżka: zmienia, nie dodaje
    let n = notes();
    assert_eq!((n.len(), n[0].text.as_str()), (1, "zmień na Projekty"));
    assert_eq!(answer_note(&n[0].id, "zaproponowałem").unwrap().answer, "zaproponowałem");
    assert!(answer_note("nie-ma", "x").is_err());
    set_note("C:\\A\\b", " ").unwrap();
    assert!(notes().is_empty(), "pusty tekst usuwa uwagę");
    let item = Item {
        op: Op { kind: Kind::Delete, src: "C:\\x\\ą".into(), dst: String::new(), task: String::new() },
        size: 5,
        why: "stare".into(),
    };
    let p = |id: &str, when| Proposal {
        id: id.into(),
        who: "Codex".into(),
        reason: "r".into(),
        when,
        items: vec![item.clone()],
    };
    let (a, b) = (p(&new_id(), 20), p(&new_id(), 10));
    submit(&a).unwrap();
    submit(&b).unwrap();
    assert_eq!(proposals(), [b.clone(), a.clone()]);
    std::fs::write(dir().join("zepsuty.json"), "{").unwrap();
    std::fs::write(dir().join("inna.json"), serde_json::to_vec(&a).unwrap()).unwrap();
    assert_eq!(proposals().len(), 2);
    assert!(submit(&p("..\\..\\x", 1)).is_err() && submit(&Proposal { items: vec![], ..a.clone() }).is_err());
    close("..\\config", "x");
    close(&a.id, "odrzucone");
    assert_eq!(proposals(), [b]);
    assert_eq!(closed(&a.id).unwrap().outcome, "odrzucone");
    assert_eq!((recent_closed("Codex", 9).len(), recent_closed("inny", 9).len()), (1, 0));
    assert!(closed("nie-ma").is_none());

    let last = log_tail(1).remove(0);
    assert!(last.who == "Codex" && last.text.contains("odrzucone") && !last.error);
    std::thread::scope(|s| {
        for i in 0..4 {
            s.spawn(move || {
                for j in 0..700 {
                    log("w\u{202e}ą\n", &format!("{i}/{j} {}", "x".repeat(300)), true)
                }
            });
        }
    });
    let v = log_tail(usize::MAX);
    assert!(v.len() >= LOG_KEEP && std::fs::metadata(log_path()).unwrap().len() <= LOG_MAX + 1000, "{}", v.len());
    assert!(v.iter().all(|l| l.who == "wą" || l.who == "Codex"));
    assert_eq!(clean("a\tb\r\nc", 9), "a b  c");
    assert_eq!(clean("abcdef", 4), "abc…");
    assert!(same_agent("unknown agent", "nieznany agent") && !same_agent("Codex", "codex"));
    crate::chat_tests::with_home();
    std::fs::remove_dir_all(home).unwrap();
}
