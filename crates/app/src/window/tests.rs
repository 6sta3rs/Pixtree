//! Całe klatki programu bez okna: klawisze trafiają tam, gdzie u użytkownika, a wynik widać w podpisach.
use super::*;
use crate::model::tests::{app, op};
use egui::{Event, Key as K, Modifiers};
use px_agent::ai;
use px_plan::{Kind, Plan, Report};

pub(super) const FILM: &str = "C:\\A\\proj\\film.mp4";

/// Dwa pokazane dyski z `two`, AI jest „zainstalowane”, a kursor stoi na pliku.
pub(super) fn screen() -> (std::sync::MutexGuard<'static, ()>, App) {
    let (g, mut a) = app();
    // prawdziwe dyski z App::new nie mogą trafić na listę
    (a.tx, a.rx) = std::sync::mpsc::channel();
    let trees = std::mem::take(&mut a.trees);
    for root in ["C:\\", "D:\\"] {
        a.push_disk(px_scan::Drive { root: root.into(), total: 1 << 40, free: 1 << 30, ..Default::default() });
    }
    (a.trees, a.boot, a.page) = (trees, None, Page::Tree);
    a.show(1);
    a.show(0);
    a.ai = Some(ai::Status { claude: Some("claude.exe".into()), ..Default::default() });
    let film = (0, RKey::Real(a.trees[0].as_ref().unwrap().find(FILM).unwrap()));
    a.open_to(0, film);
    a.select(0, film);
    frame(&mut a, vec![]);
    (g, a)
}
/// Jedna klatka okna 1000x640; zwraca podpisy tego, co na niej jest.
pub(super) fn frame(a: &mut App, events: Vec<Event>) -> Vec<String> {
    let ctx = a.ctx.clone();
    ctx.enable_accesskit();
    let screen_rect = Some(r4(0.0, 0.0, 1000.0, 640.0));
    let out = ctx.run_ui(egui::RawInput { events, screen_rect, ..Default::default() }, |ui| a.frame(ui));
    let up = out.platform_output.accesskit_update.clone().unwrap();
    out.drop_without_applying_deltas();
    up.nodes.iter().filter_map(|n| n.1.label().or(n.1.value()).map(String::from)).collect()
}
pub(super) fn key(key: K, modifiers: Modifiers, pressed: bool) -> Event {
    Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
}
/// Wciśnięcie i puszczenie klawisza w jednej klatce.
pub(super) fn press(a: &mut App, k: K, m: Modifiers) -> Vec<String> {
    frame(a, vec![key(k, m, true), key(k, m, false)])
}
fn ctrl_z(a: &mut App) {
    press(a, K::Z, Modifiers::CTRL | Modifiers::COMMAND);
}
/// Wpisuje `q` w pole szukania i czeka na wynik.
fn search(a: &mut App, q: &str) {
    a.qfocus = true;
    frame(a, vec![]);
    frame(a, vec![Event::Text(q.into())]);
    for _ in 0..200 {
        frame(a, vec![]);
        if a.hits.is_some() && a.qdone == a.qseq && a.qwhen.is_none() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10))
    }
    panic!("szukanie się nie skończyło")
}
fn answer(a: &mut App, id: &str, r: Result<String, String>) {
    a.chat_busy = Some(id.into());
    a.got_chat(id.into(), "Model".into(), r)
}
/// Plan wykonany przed chwilą, z wpisem 7 w Historii.
pub(super) fn ran(a: &mut App) {
    a.got_exec(Plan::default(), Report { done: 1, id: Some(7), ..Default::default() }, vec![])
}

#[test]
fn extra_ctrl_z_asks_before_it_moves_files_back() {
    let (_g, mut a) = screen();
    let ask = |a: &App| Some(a.toast.as_ref()?.btn.clone()?.1);
    ran(&mut a);
    a.run(Cmd::Page(Page::Tree));
    a.edit_plan(|p| p.add(op(Kind::Delete, FILM, "")));
    // przytrzymane Ctrl+Z cofa jedną zmianę planu
    let m = Modifiers::CTRL | Modifiers::COMMAND;
    for _ in 0..5 {
        frame(&mut a, vec![key(K::Z, m, true)]);
    }
    assert!(a.plan.ops.is_empty(), "zmiana planu cofnięta");
    // cofanie plików zostawiłoby dymek, nawet gdyby już się skończyło
    assert!(a.toast.is_none(), "przytrzymanie: {}", a.toast.unwrap().title);
    frame(&mut a, vec![key(K::Z, m, false)]);
    for _ in 0..3 {
        ctrl_z(&mut a);
        assert_eq!(ask(&a), Some(Cmd::HistUndo(7)), "pliki nie ruszają bez pytania");
    }
    a.run(Cmd::HistUndo(7));
    assert!(a.deleting, "klik to wyraźna zgoda");
    a.deleting = false;

    // na stronie wyniku Ctrl+Z zaraz po wykonaniu cofa od razu, ale nie po cofnięciu zmiany planu
    ran(&mut a);
    a.edit_plan(|p| p.add(op(Kind::Delete, FILM, "")));
    ctrl_z(&mut a);
    ctrl_z(&mut a);
    assert_eq!((a.plan.ops.len(), ask(&a)), (0, Some(Cmd::HistUndo(7))));
    ran(&mut a);
    ctrl_z(&mut a);
    assert!(a.deleting);
}
#[test]
fn failed_undo_of_a_run_can_be_tried_again() {
    let (_g, mut a) = screen();
    for c in [Cmd::Undo, Cmd::HistUndo(7)] {
        ran(&mut a);
        a.run(c);
        assert!(a.deleting);
        let e = a.epoch;
        a.got_undone(e, 7, vec![], Err("plik zajęty".into()));
        assert!(matches!(&a.undo[..], [Und::History(7, _)]), "wpis zostaje do ponowienia");
        a.got_undone(e, 7, vec![], Ok(String::new()));
        assert!(a.undo.is_empty(), "cofnięte raz, nie wraca");
        // nieudane cofnięcie starego wpisu z Historii nie trafia pod Ctrl+Z
        a.got_undone(e, 3, vec![], Err("plik zajęty".into()));
        assert!(a.undo.is_empty());
    }
}
#[test]
fn answer_for_a_hidden_chat_gives_a_notice() {
    let (_g, mut a) = screen();
    a.run(Cmd::Ai(AiCmd::Chat(None)));
    let (id, ..) = a.chat_question("Co usunąć?").unwrap();
    answer(&mut a, &id, Ok("Nic.".into()));
    assert!(a.toast.is_none(), "odpowiedź widać w czacie");
    let back = Cmd::Ai(AiCmd::Chat(Some("C:\\A\\proj".into())));
    // zamknięty czat, inna rozmowa, inny ekran
    for hide in [Cmd::Ai(AiCmd::Chat(None)), Cmd::Ai(AiCmd::Pick("C:\\A".into())), Cmd::Page(Page::History)] {
        a.toast = None;
        a.run(hide);
        answer(&mut a, &id, Ok("Nic.".into()));
        let t = a.toast.as_ref().expect("dymek");
        assert_eq!((t.title.as_str(), &t.btn.as_ref().unwrap().1), ("AI odpowiedziało: proj", &back));
        a.run(back.clone());
        assert!(a.chat_shown() && a.chat_note().is_some_and(|n| n.id == id), "przycisk otwiera tę rozmowę");
    }
}
#[test]
fn failed_question_can_be_sent_again() {
    let (_g, mut a) = screen();
    a.run(Cmd::Ai(AiCmd::Chat(None)));
    let (id, ..) = a.chat_question("Co usunąć?").unwrap();
    a.chat_question("A stare logi?").unwrap();
    let again = |a: &mut App| frame(a, vec![]).iter().any(|l| l == "Ponów ↵");
    answer(&mut a, &id, Err("brak sieci".into()));
    assert!(again(&mut a), "przycisk ponawia bez pisania");
    let turns = |a: &App| a.chat_note().unwrap().chat.len();
    let n = turns(&a);
    let (_, _, p) = a.chat_question("").unwrap();
    assert!(p.contains("A stare logi?") && !p.contains("brak sieci"), "{p}");
    assert_eq!(turns(&a), n, "pytanie nie jest zapisane drugi raz");
    answer(&mut a, &id, Ok("Usuń.".into()));
    assert!(!again(&mut a));
}
#[test]
fn chat_about_a_folder_that_left_the_scan_says_why_it_cannot_ask() {
    let (_g, mut a) = screen();
    a.run(Cmd::Ai(AiCmd::Chat(Some("C:\\A\\dawny".into()))));
    assert!(a.chat_question("Co usunąć?").is_none() && px_agent::notes().is_empty());
    assert!(a.chat_gone());
    // skasowany folder zostaje w drzewie jako znikły
    a.run(Cmd::Ai(AiCmd::Pick("C:\\A\\proj".into())));
    assert!(!a.chat_gone());
    let t = std::sync::Arc::make_mut(a.trees[0].as_mut().unwrap());
    t.remove(t.find("C:\\A\\proj").unwrap());
    assert!(a.chat_question("Co usunąć?").is_none() && px_agent::notes().is_empty());
}
#[test]
fn enter_goes_to_a_hit_on_the_drive_hidden_by_the_chat() {
    let (_g, mut a) = screen();
    a.run(Cmd::Ai(AiCmd::Chat(None)));
    frame(&mut a, vec![]); // kursor najpierw trafia do pola czatu
    search(&mut a, "stare");
    assert_eq!(a.cur(), 0);
    press(&mut a, K::Enter, Modifiers::NONE);
    let at = a.views[&a.focus].active.unwrap();
    assert_eq!((a.cur(), a.cx().path(at).as_str()), (1, "D:\\Dane\\stare"));
}
#[test]
fn enter_from_the_search_never_reaches_the_tree() {
    let (_g, mut a) = screen();
    // funkcja, po której dalej widać drzewo: następny Enter zostaje w polu
    search(&mut a, "panel planu");
    press(&mut a, K::Enter, Modifiers::NONE);
    assert!(!a.s.plan_open && a.query.is_empty(), "funkcja się wykonała");
    assert!(a.ctx.text_edit_focused(), "po funkcji");
    // Enter po Enterze już w następnej klatce
    search(&mut a, "film");
    for _ in 0..3 {
        press(&mut a, K::Enter, Modifiers::NONE);
        assert!(a.ctx.text_edit_focused(), "po trafieniu");
    }
    // funkcja na innym ekranie oddaje klawiaturę
    a.end_search();
    search(&mut a, "duplikaty");
    press(&mut a, K::Enter, Modifiers::NONE);
    assert!(a.page == Page::Dups && !a.ctx.text_edit_focused());
}
/// Enter wciśnięty przed końcem szukania nie przeżywa Esc.
#[test]
fn esc_forgets_the_waiting_enter() {
    let (_g, mut a) = screen();
    (a.query, a.qenter) = ("film".into(), true);
    a.end_search();
    assert!(!a.qenter);
}
/// Prawdziwy plik w %TEMP%: karta pokazuje postęp, wynik i daje się zamknąć, a okno nie zamyka się w połowie pracy.
#[test]
fn archive_card_shows_the_work_and_the_result() {
    let (_g, mut a) = screen();
    let has = |v: &[String], s: &str| v.iter().any(|l| l.contains(s));
    let film = a.views[&0].active.unwrap();
    let rows = |a: &App, k: Key| -> Vec<Cmd> {
        let it = crate::menu::row_menu(a, k, egui::pos2(0.0, 0.0), false).items.into_iter();
        it.filter_map(|i| if let crate::menu::Item::Act(x) = i { Some(x.cmd) } else { None }).collect()
    };
    let has_only = |v: Vec<Cmd>, x: bool| v.contains(&Cmd::Archive(x)) && !v.contains(&Cmd::Archive(!x));
    assert!(has_only(rows(&a, film), false));
    let mut b = px_core::Builder::new(2);
    b.push(px_core::ROOT, "syslog.PXT", 5, 5, 0, 0);
    a.trees[1] = Some(std::sync::Arc::new(b.finish("D:\\")));
    let arc = a.trees[1].as_ref().unwrap().find("D:\\syslog.PXT").unwrap();
    assert!(has_only(rows(&a, (1, RKey::Real(arc))), true));

    let d = std::env::temp_dir().join(format!("pixtree-card-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let f = std::fs::canonicalize(&d).unwrap().join("telemetry.log").to_string_lossy()[4..].to_string();
    std::fs::write(&f, vec![b'x'; 64 << 20]).unwrap();
    a.arc = crate::archive::Archive::new([(f.clone(), false)].into());
    a.arc.as_ref().unwrap().p.pause.store(true, Relaxed);
    frame(&mut a, vec![]); // w pierwszej klatce egui tylko mierzy nową nakładkę
    let v = frame(&mut a, vec![]);
    assert!(has(&v, "Wstrzymane: telemetry.log") && has(&v, "Wznów") && has(&v, "Zatrzymaj"), "{v:?}");
    assert!(a.archiving() && a.held_up().is_some_and(|h| h.contains("archiwum")), "plan czeka");
    a.arc.as_ref().unwrap().p.pause.store(false, Relaxed);
    while a.archiving() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        frame(&mut a, vec![]);
    }
    let v = frame(&mut a, vec![]);
    assert!(has(&v, "Skompresowane: telemetry.log.pxt") && has(&v, "% mniej") && has(&v, "Zamknij"), "{v:?}");
    // następny krok: oryginał do planu, nigdy od razu
    let offer = "Usuń oryginał w planie";
    assert!(has(&v, offer), "{v:?}");
    a.plan_originals(vec![f.clone()]);
    assert_eq!(a.plan.ops, [op(Kind::Delete, &f, "")]);
    assert!(!a.deleting && !has(&frame(&mut a, vec![]), offer));
    assert!(std::path::Path::new(&f).exists(), "oryginał zostaje");
    std::fs::remove_dir_all(&d).unwrap();
}
