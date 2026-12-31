//! Czat o uwadze: pytanie do modelu i odpowiedź zamieniana w propozycję. Modelu nikt tu nie woła.
use crate::{chat_langs, chat_prompt, chat_reply, notes, proposals, say, set_note, Note, Turn};
use px_plan::Kind;

fn turn(me: bool, text: &str) -> Turn {
    Turn { me, text: text.into(), model: String::new(), proposal: String::new() }
}
fn note(path: &str, chat: Vec<Turn>) -> Note {
    Note { id: "n1".into(), path: path.into(), text: "posprzątaj tu".into(), when: 1, answer: String::new(), chat }
}

#[test]
fn language_choices() {
    const PL: &str = "Name new folders in Polish.";
    const EN: &str = "Name new folders in English.";
    const KEEP: &str = "Keep the language of existing names.";
    // (ai_lang, ai_names, program po angielsku) -> (odpowiedź po angielsku, nazwy)
    assert_eq!(chat_langs(0, 3, false), (false, KEEP));
    assert_eq!(chat_langs(0, 0, true), (true, EN));
    assert_eq!(chat_langs(1, 2, true), (false, EN));
    assert_eq!(chat_langs(2, 1, false), (true, PL));
    // „jak program” przy nazwach to język programu, a nie język odpowiedzi AI
    assert_eq!(chat_langs(2, 0, false), (true, PL));
    assert_eq!(chat_langs(1, 0, true), (false, EN));
    // nieznana wartość z pliku ustawień: odpowiedź jak program, nazwy bez zmian
    assert_eq!(chat_langs(9, 9, true), (true, KEEP));
}
#[test]
fn prompt_has_what_the_model_needs() {
    let list: Vec<(String, String)> = (0..100).map(|i| (format!("C:\\A\\plik{i}"), format!("{i} MB"))).collect();
    let mut chat: Vec<Turn> = (0..20).map(|i| turn(i % 2 == 0, &format!("wiadomość{i}"))).collect();
    chat.push(turn(false, "ostatnia"));
    let n = note("C:\\A", chat);
    let drives = [("C:\\".into(), "12 GB".into()), ("E:\\".into(), "800 GB".into())];
    let p = chat_prompt(
        &n,
        &list,
        &drives,
        &["move \"c:\\a\\x\" -> \"d:\\x\"".into()],
        false,
        "Name new folders in Polish.",
    );
    assert!(p.contains("Folder: C:\\A\n") && p.contains("User's note: posprzątaj tu\n"));
    assert!(p.contains("C:\\A\\plik0  0 MB\n") && p.contains("C:\\A\\plik79 ") && !p.contains("plik80"), "80 pozycji");
    assert!(p.contains("a target may be on any of them:\nC:\\  12 GB\nE:\\  800 GB\n"));
    assert!(p.contains("Already in the user's plan") && p.contains("move \"c:\\a\\x\" -> \"d:\\x\"\n"));
    assert!(p.contains("in Polish.") && p.contains("Name new folders in Polish.") && p.contains("```pixtree\n"));
    // tylko koniec długiej rozmowy, z podpisami kto mówił
    assert!(p.contains("You: ostatnia\n") && p.contains("User: wiadomość10\n") && !p.contains("wiadomość8\n"), "{p}");

    let p = chat_prompt(&note("D:\\B", vec![]), &[], &[], &[], true, "Keep the language of existing names.");
    assert!(
        p.contains("in English.")
            && !p.contains("Already in")
            && !p.contains("Drives")
            && !p.contains("Conversation so far")
    );
}

/// Wołane z testu `round_trips`, bo PIXTREE_HOME jest wspólne dla całego procesu.
pub(crate) fn with_home() {
    // folder z plikami poza folderem danych pixtree, który sam jest chroniony
    let d = std::env::temp_dir().join(format!("px-agent-chat-{}", std::process::id()));
    std::fs::create_dir_all(d.join("Stare")).unwrap();
    std::fs::write(d.join("a.txt"), "x").unwrap();
    let root = d.to_string_lossy().to_string();
    let n = note(&root, vec![]);
    let size = |p: &str| if p.ends_with("a.txt") { 7 } else { 0 };
    let before = proposals().len();

    // sam tekst, pusty blok i blok innego rodzaju: nie ma propozycji
    assert_eq!(chat_reply(&n, "M", "  Nic nie trzeba.\n", size), ("Nic nie trzeba.".into(), Ok(None)));
    assert_eq!(chat_reply(&n, "M", "Ok\n```pixtree\n\n```", size), ("Ok".into(), Ok(None)));
    assert_eq!(chat_reply(&n, "M", "```\ndelete \"C:\\x\"\n```", size).1, Ok(None));

    // dobry blok: propozycja z pełnymi ścieżkami, rozmiarem ze skanu i uwagą jako powodem; tekst po bloku odpada
    let reply = format!(
        "Proponuję:\n```pixtree\nrename \"{root}\\Stare\" -> \"{root}\\Archiwum\"\ndelete a.txt\nmove \"{root}\\a.txt\" -> \"{root}\\Stare\\a.txt\"\n```\nKoniec."
    );
    let (text, r) = chat_reply(&n, "Claude\u{202e} Sonnet", &reply, size);
    let id = r.unwrap().unwrap();
    assert_eq!(text, "Proponuję:");
    let p = proposals().into_iter().find(|p| p.id == id).unwrap();
    assert_eq!((p.who.as_str(), p.reason.as_str()), ("pixtree-chat (Claude Sonnet)", "posprzątaj tu"));
    let k: Vec<_> = p.items.iter().map(|i| (i.op.kind, i.size)).collect();
    assert_eq!(k, [(Kind::Rename, 0), (Kind::Delete, 7), (Kind::Move, 7)]);
    assert_eq!(p.items[1].op.src, format!("{root}\\a.txt"), "ścieżka względna liczy się od folderu uwagi");
    assert!(p.items[0].op.dst.ends_with("\\Archiwum"));

    // każda z tych odpowiedzi jest odrzucona w całości i nie zostawia propozycji
    let user = std::env::var("USERPROFILE").unwrap();
    for (block, why) in [
        (format!("delete \"{root}\\a.txt\"\ndelete \"C:\\Windows\\notepad.exe\""), "poza folderem uwagi"),
        (format!("delete \"{root}\\..\\x\""), "przejście w górę"),
        (format!("delete \"{root}\\nie-ma.txt\""), "nie ma na dysku"),
        (format!("move \"{root}\\a.txt\" -> \"C:\\Windows\\System32\\a.txt\""), "cel chroniony"),
        (format!("move \"{root}\\a.txt\" -> \"\\\\serwer\\udzial\\a.txt\""), "adres sieciowy"),
        (format!("rename \"{root}\\a.txt\" -> \"D:\\b.txt\""), "zmiana nazwy poza folder"),
        (format!("delete \"{root}\\a.txt\" -> \"x\""), "zła składnia"),
        (format!("zniszcz \"{root}\\a.txt\""), "nieznana operacja"),
        (format!("delete \"{root}\\a.txt"), "brak cudzysłowu"),
        ("# tylko komentarz".to_string(), "pusta propozycja"),
    ] {
        let (text, r) = chat_reply(&n, "M", &format!("Tekst\n```pixtree\n{block}\n```"), size);
        assert!(r.is_err() && text == "Tekst", "{why}: {r:?}");
    }
    // uwaga na całym folderze użytkownika: sama ścieżka mieści się w uwadze, ale jest chroniona
    let (_, r) = chat_reply(&note(&user, vec![]), "M", &format!("```pixtree\ndelete \"{user}\\AppData\"\n```"), size);
    assert!(r.is_err(), "{r:?}");
    assert_eq!(proposals().len(), before + 1);
    crate::close(&id, "odrzucone");

    // rozmowa zapisuje się przy uwadze; jej zmiana tekstu nie gubi rozmowy
    set_note(&root, "posprzątaj tu").unwrap();
    let nid = notes()[0].id.clone();
    say(&nid, turn(true, "pierwsza\nlinia")).unwrap();
    say(&nid, Turn { me: false, text: "y".repeat(5000), model: "M".into(), proposal: id.clone() }).unwrap();
    assert!(say("nie-ma", turn(true, "x")).is_err());
    set_note(&root, "nowy tekst").unwrap();
    let c = &notes()[0].chat;
    assert_eq!((c.len(), c[0].me, c[0].text.as_str()), (2, true, "pierwsza linia"));
    assert_eq!((c[1].text.chars().count(), c[1].model.as_str(), &c[1].proposal), (4000, "M", &id));
    set_note(&root, "").unwrap();
    std::fs::remove_dir_all(d).unwrap();
}
