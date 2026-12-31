//! Polecenia na programie bez okna: czat, funkcje w szukaniu, cofanie po wykonaniu planu.
use super::*;
use crate::menu;
use crate::model::tests::{app, op};
use px_agent::ai;
use px_core::ROOT;
use px_plan::{Plan, Report};

const PROJ: &str = "C:\\A\\proj";

/// Czat o C:\A\proj; AI jest „zainstalowane”, ale te testy nigdy go nie uruchamiają.
fn chat(a: &mut App, ai: bool) {
    a.ai = Some(ai::Status { claude: ai.then(|| "claude.exe".into()), ..Default::default() });
    let film = a.trees[0].as_ref().unwrap().find(&format!("{PROJ}\\film.mp4")).unwrap();
    a.view(0).active = Some((0, RKey::Real(film)));
    a.chat_at = a.chat_here();
}
#[test]
fn first_question_makes_one_note_for_the_folder() {
    let (_g, mut a) = app();
    chat(&mut a, true);
    assert_eq!(a.chat_at.as_deref(), Some(PROJ), "dla pliku rozmowa jest o jego folderze");
    let (id, _, prompt) = a.chat_question("Co tu zajmuje miejsce?").unwrap();
    let n = px_agent::notes();
    assert_eq!((n.len(), n[0].id.as_str(), n[0].path.as_str()), (1, id.as_str(), PROJ));
    assert_eq!((n[0].text.as_str(), n[0].chat.len()), ("Co tu zajmuje miejsce?", 0));
    assert!(prompt.contains("Co tu zajmuje miejsce?") && prompt.contains("node_modules"), "{prompt}");
    // drugie pytanie idzie do tej samej rozmowy
    assert_eq!(a.chat_question("A co jest stare?").unwrap().0, id);
    let n = px_agent::notes();
    assert_eq!((n.len(), n[0].chat.len(), n[0].text.as_str()), (1, 1, "Co tu zajmuje miejsce?"));
}
#[test]
fn question_keeps_the_text_and_answer_of_an_old_note() {
    let (_g, mut a) = app();
    px_agent::set_note(PROJ, "zła nazwa").unwrap();
    px_agent::answer_note(&px_agent::notes()[0].id, "zaproponowałem zmianę").unwrap();
    chat(&mut a, true);
    a.chat_question("Co usunąć?").unwrap();
    let n = &px_agent::notes()[0];
    assert_eq!((n.text.as_str(), n.answer.as_str()), ("zła nazwa", "zaproponowałem zmianę"));
    assert_eq!(n.chat.iter().map(|t| (t.me, t.text.as_str())).collect::<Vec<_>>(), [(true, "Co usunąć?")]);
}
#[test]
fn no_ai_leaves_no_note() {
    let (_g, mut a) = app();
    chat(&mut a, false);
    assert!(a.chat_question("Co usunąć?").is_none() && px_agent::notes().is_empty());
    // nieudane wysłanie nie zabiera wpisanego tekstu
    a.chat_text = "Co usunąć?".into();
    a.run(Cmd::Ai(AiCmd::Send));
    assert_eq!((a.chat_text.as_str(), a.chat_busy.is_none()), ("Co usunąć?", true));
}
#[test]
fn ctrl_z_after_a_run_undoes_that_run() {
    let (_g, mut a) = app();
    a.undo.push(Und::Plan(Plan::default()));
    // nic nie zostało przeniesione: nie ma czego cofać
    a.got_exec(Plan::default(), Report { failed: vec![(PROJ.into(), "zajęty".into())], ..Default::default() }, vec![]);
    assert!(a.undo.is_empty());
    a.got_exec(Plan::default(), Report { done: 1, id: Some(7), ..Default::default() }, vec![]);
    assert!(matches!(&a.undo[..], [Und::History(7, v)] if v.is_empty()));
    a.undo_last();
    assert!(a.deleting, "cofanie wpisu 7 trwa");
}
#[test]
fn search_finds_functions() {
    let (_g, mut a) = app();
    let get = |a: &App, q: &str| -> Vec<Cmd> { menu::find(a, q).into_iter().map(|x| x.cmd).collect() };
    for q in ["duplikaty", "DUPLIKATY", "kopie", " dupl "] {
        assert_eq!(get(&a, q), [Cmd::Page(Page::Dups)], "{q}");
    }
    assert_eq!(get(&a, "usun"), [Cmd::Settings(4)]);
    assert_eq!(get(&a, "jezyk"), [Cmd::Settings(1)]);
    assert_eq!(get(&a, "historia zmian"), [Cmd::Page(Page::History)]);
    // angielskie nazwy w polskim programie
    for (q, c) in [("duplicates", Page::Dups), ("largest files", Page::Types), ("test drive speed", Page::Bench)] {
        assert_eq!(get(&a, q), [Cmd::Page(c)], "{q}");
    }
    assert_eq!(get(&a, "settings deleting"), [Cmd::Settings(4)]);
    for q in ["", "d", "*.mkv", "node_modules", "film"] {
        assert!(get(&a, q).is_empty(), "{q}");
    }
    // nowe funkcje pod słowami, których ktoś użyje
    a.view(0).sel.clear();
    let here = |q: &str, c: Cmd| assert!(get(&a, q).contains(&c), "{q}: {:?}", get(&a, q));
    for q in ["kompresuj", "spakuj", "zip", "archiwum", "wypakuj", "compress", "extract", "archive", "context menu"] {
        here(q, Cmd::Settings(7))
    }
    for q in ["sprawdź plan", "wykonaj", "run plan"] {
        here(q, Cmd::PlanCheck)
    }
    for q in ["zapytaj ai", "czat", "chat"] {
        here(q, Cmd::Ai(AiCmd::Chat(None)))
    }
    let film = (0, RKey::Real(a.trees[0].as_ref().unwrap().find("C:\\A\\proj\\film.mp4").unwrap()));
    a.select(0, film);
    assert!(get(&a, "kompresuj").contains(&Cmd::Archive(false)));
    // wyłączone w menu znaczy: nie ma go też tutaj
    assert!(get(&a, "wyczyść").is_empty());
    a.plan.ops = vec![op(Kind::Delete, PROJ, "")];
    assert_eq!(get(&a, "wyczyść"), [Cmd::PlanClear]);
}
/// Enter może tylko coś pokazać. Lista dozwolonych jest krótka, a tu widać, czego na niej nie ma.
#[test]
fn enter_never_changes_files_or_the_plan() {
    let v = vec![PROJ.to_string()];
    for c in [
        Cmd::Recycle,
        Cmd::Forever,
        Cmd::PlanDel,
        Cmd::PlanRemove,
        Cmd::PlanClear,
        Cmd::DropOps(v),
        Cmd::Fix(vec![]),
        Cmd::Junk,
        Cmd::Execute,
        Cmd::Archive(false),
        Cmd::Undo,
        Cmd::HistUndo(1),
        Cmd::StopScan(0),
        Cmd::Quit,
    ] {
        assert!(!menu::by_enter(&c), "{c:?}");
    }
}
#[test]
fn chat_subject_without_a_selection_is_the_drive() {
    let (_g, mut a) = app();
    a.view(0).active = None;
    assert_eq!(a.chat_here(), a.trees[0].as_ref().map(|t| t.path(ROOT)));
}
