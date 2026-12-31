//! Pytania przed usunięciem, praca obok archiwum i fokus po naprawie, całymi klatkami programu.
use super::tests::*;
use super::*;
use crate::model::tests::op;
use crate::planning::problems::checked;
use crate::work::size_line;
use egui::{Event, Key as K, Modifiers, Rect, Shape};
use px_plan::{Issue, Kind, Level, Why};
use std::time::{Duration, Instant};

/// Pusty folder w %TEMP% o pełnej ścieżce, bez skróconych nazw 8.3.
fn temp(name: &str) -> String {
    let d = std::env::temp_dir().join(format!("pixtree-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::canonicalize(&d).unwrap().to_string_lossy()[4..].to_string()
}
fn has(v: &[String], s: &str) -> bool {
    v.iter().any(|l| l.contains(s))
}
/// Odbiera wyniki z tła, aż `ok`.
fn until(a: &mut App, ok: impl Fn(&App) -> bool) {
    let t = Instant::now();
    while !ok(a) {
        assert!(t.elapsed().as_secs() < 10, "wynik nie przyszedł");
        a.tick();
        std::thread::sleep(Duration::from_millis(5))
    }
}
fn measured(a: &App) -> bool {
    !a.sizes.1.is_empty() && a.sizes.1.values().all(|s| s.is_some())
}
fn down(k: K) -> Vec<Event> {
    vec![key(k, Modifiers::NONE, true)]
}

#[test]
fn held_enter_never_confirms_and_the_card_shows_all_that_goes() {
    let (_g, mut a) = screen();
    let d = temp("ask");
    let f = format!("{d}\\{}.log", "telemetry-rack-07-".repeat(8));
    std::fs::write(&f, "12345").unwrap();
    let ops = vec![op(Kind::Delete, &f, "")];
    let text = format!("Windows nie może dać tego do Kosza, nic nie usunięto: {f}");
    let bin = Issue { level: Level::Error, why: Why::Bin, op: Some(0), title: "Kosz".into(), text };
    (a.cards, a.plan.ops, a.page) = (checked(&ops, &[bin]), ops, Page::Review);
    (a.dirty, a.checking) = (false, false);
    frame(&mut a, vec![]);
    until(&mut a, measured);
    let v = frame(&mut a, vec![]);
    assert!(has(&v, &format!("{f}, {}", size_line(Some((5, 1))))), "{v:?}");
    let n = crate::pages::whole(&f, 40).iter().map(|l| l.0.clone()).collect::<String>();
    assert!(!n.contains('…') && n.len() == f.len(), "{n}");

    // fokus na „Usuń na stałe”, trzecim przycisku karty
    a.refocus = true;
    frame(&mut a, vec![]);
    for _ in 0..2 {
        press(&mut a, K::Tab, Modifiers::NONE);
    }
    // plik urósł po skanie i po pierwszym liczeniu
    std::fs::write(&f, "1234567").unwrap();
    frame(&mut a, down(K::Enter));
    assert!(a.sure.is_some(), "pierwsze naciśnięcie pyta");
    frame(&mut a, vec![]);
    until(&mut a, measured);
    assert!(has(&frame(&mut a, vec![]), &size_line(Some((7, 1)))), "rozmiar bieżący, nie ze skanu");
    std::thread::sleep(Duration::from_millis(600));
    for k in [K::Enter, K::Enter, K::Enter] {
        frame(&mut a, down(k));
    }
    assert!(a.sure.is_some() && a.toast.is_none(), "przytrzymany Enter to nie druga zgoda");
    frame(&mut a, vec![key(K::Enter, Modifiers::NONE, false)]);
    press(&mut a, K::Enter, Modifiers::NONE);
    // ten skan nie zna pliku, więc zgoda kończy się komunikatem, a plik zostaje
    assert!(a.sure.is_none() && a.toast.as_ref().is_some_and(|t| t.title.contains("odśwież skan")));
    std::fs::remove_dir_all(&d).unwrap();
}
#[test]
fn menu_question_shows_the_whole_name_and_the_size_on_disk() {
    let (_g, mut a) = screen();
    press(&mut a, K::Delete, Modifiers::SHIFT);
    frame(&mut a, vec![]);
    let v = frame(&mut a, vec![]);
    assert!(has(&v, "film.mp4\nC:\\A\\proj\\\n"), "{v:?}");
    until(&mut a, measured);
    // skan pamięta 100 bajtów, a na dysku tego pliku nie ma
    let v = frame(&mut a, vec![]);
    assert!(has(&v, &size_line(Some((0, 0)))), "{v:?}");
    // pytanie w pełnym menu folderu mieści się w oknie 560 px razem z przyciskami
    let k = (0, RKey::Real(a.trees[0].as_ref().unwrap().find("C:\\A\\proj").unwrap()));
    a.select(0, k);
    let mut m = crate::menu::row_menu(&a, k, egui::pos2(100.0, 200.0), false);
    m.confirm = true;
    a.menu = Some(m);
    shapes(&mut a);
    let r = a.menu.as_ref().unwrap().rect;
    assert!(r.top() >= 0.0 && r.bottom() <= 560.0, "{r:?}");
}
#[test]
fn archive_blocks_only_what_it_reads() {
    let (_g, mut a) = screen();
    let d = temp("busy");
    let f = format!("{d}\\telemetry.log");
    std::fs::write(&f, vec![b'x'; 64 << 20]).unwrap();
    a.arc = crate::archive::Archive::new([(f, false), (FILM.into(), false)].into());
    a.arc.as_ref().unwrap().p.pause.store(true, Relaxed);
    let busy = |a: &mut App| a.toast.take().is_some_and(|t| t.title == "Trwa archiwum" && t.text.contains("film.mp4"));
    let at = |a: &App, p: &str| (0, RKey::Real(a.trees[0].as_ref().unwrap().find(p).unwrap()));
    // plik z kolejki i folder nad nim
    for p in [FILM, "C:\\A\\proj"] {
        let k = at(&a, p);
        a.select(0, k);
        a.run(Cmd::Recycle);
        assert!(!a.deleting && busy(&mut a), "{p}");
    }
    // cofnięcie, które ruszyłoby ten sam plik
    let step = serde_json::json!({ "Steps": [{ "Bin": [FILM, 1, 1] }] });
    let e = serde_json::json!({ "id": 7, "when": 1, "who": "Ty", "text": "", "freed": 0, "undo": step });
    let log = px_core::data_dir().join("history.jsonl");
    std::fs::write(&log, e.to_string()).unwrap();
    ran(&mut a);
    a.toast = None;
    a.run(Cmd::HistUndo(7));
    assert!(!a.deleting && busy(&mut a) && !a.undo.is_empty());
    std::fs::remove_file(&log).unwrap();
    // reszta działa, a kolejka archiwum rośnie
    assert!(!a.archive_needs(&["C:\\A\\inne".into(), "C:\\A\\proj\\film.mp4.pxt".into()]));
    let k = at(&a, "C:\\A\\inne");
    a.page = Page::Tree;
    a.select(0, k);
    a.run(Cmd::Archive(false));
    assert_eq!(a.arc.as_ref().unwrap().queue.len(), 2);
    a.arc.as_mut().unwrap().stop();
    until(&mut a, |a| !a.archiving());
    std::fs::remove_dir_all(&d).unwrap();
}
#[test]
fn focus_goes_to_the_next_problem_and_then_to_run() {
    let (_g, mut a) = screen();
    let d = temp("focus");
    for f in ["a", "b", "old-a", "old-b"] {
        std::fs::write(format!("{d}\\{f}"), "1").unwrap()
    }
    let mv = |n: &str| op(Kind::Move, &format!("{d}\\{n}"), &format!("{d}\\old-{n}"));
    (a.plan.ops, a.page, a.dirty) = (vec![mv("a"), mv("b")], Page::Review, true);
    let settle = |a: &mut App| {
        until(a, |a| !a.dirty && !a.checking);
        frame(a, vec![]);
        frame(a, vec![]);
    };
    settle(&mut a);
    a.refocus = true;
    settle(&mut a);
    for left in [2, 1] {
        assert_eq!(a.cards.len(), left);
        press(&mut a, K::Enter, Modifiers::NONE);
        settle(&mut a);
    }
    assert!(a.cards.is_empty() && a.exec.is_none(), "obie naprawy samym Enterem");
    // teraz fokus ma „Wykonaj plan”; zajęty program tylko zapamiętuje start
    a.deleting = true;
    press(&mut a, K::Enter, Modifiers::NONE);
    assert!(a.waiting.is_some());
    std::fs::remove_dir_all(&d).unwrap();
}
#[test]
fn plan_deletes_permanently_only_after_the_list_with_sizes() {
    let (_g, mut a) = screen();
    let d = temp("list");
    let f = format!("{d}\\{}.log", "telemetry-rack-07-".repeat(5));
    std::fs::write(&f, "12345").unwrap();
    (a.plan.ops, a.dirty, a.s.permanent) = (vec![op(Kind::Delete, &f, "")], false, true);
    a.deleting = true; // zajęty program tylko zapamiętuje start, więc nic nie ginie
    a.page = Page::Result;
    a.run(Cmd::Execute);
    assert!(a.waiting.is_none() && a.page == Page::Review, "najpierw lista");
    a.run(Cmd::Execute);
    assert!(a.waiting.is_none(), "rozmiar jeszcze nieznany");
    until(&mut a, measured);
    let v = frame(&mut a, vec![]);
    assert!(has(&v, &format!("{f}, {}", size_line(Some((5, 1))))) && has(&v, "Wykonaj plan"), "{v:?}");
    a.run(Cmd::Execute);
    assert!(a.waiting.is_some());
    // do Kosza rusza bez listy
    (a.waiting, a.s.permanent, a.page) = (None, false, Page::Result);
    a.run(Cmd::Execute);
    assert!(a.waiting.is_some() && std::path::Path::new(&f).exists());
    std::fs::remove_dir_all(&d).unwrap();
}
#[test]
fn waiting_start_is_seen_and_its_end_is_said() {
    let (_g, mut a) = screen();
    a.plan.ops = vec![op(Kind::Delete, FILM, "")];
    let wait = |a: &mut App| {
        (a.deleting, a.dirty, a.s.plan_open) = (true, false, false);
        a.execute();
        assert!(a.waiting.is_some());
        a.page = Page::Tree;
        a.toast = None
    };
    let cancel = "Nie czekaj, odwołaj start";
    wait(&mut a);
    frame(&mut a, vec![]);
    assert!(has(&frame(&mut a, vec![]), cancel));
    a.run(Cmd::NoWait);
    assert!(!has(&frame(&mut a, vec![]), cancel));
    wait(&mut a);
    a.edit_plan(|p| p.add(op(Kind::Delete, "C:\\A\\inne", "")));
    a.start_waiting();
    assert!(a.waiting.is_none() && a.toast.as_ref().is_some_and(|t| t.title.contains("nie ruszy")));
    // „Cofnij” po usuwaniu, na które czekał plan, zostaje
    wait(&mut a);
    a.plan.ops.pop();
    a.note("film.mp4: w Koszu", "", false);
    a.toast.as_mut().unwrap().btn = Some(("Cofnij".into(), Cmd::HistUndo(7)));
    a.start_waiting();
    let t = a.toast.as_ref().unwrap();
    assert!(t.btn.is_some() && t.title.starts_with("film.mp4") && t.text.contains("nie ruszy"));
}
/// Napisy i prostokąty jednej klatki 900x560.
fn shapes(a: &mut App) -> (Vec<(String, Rect)>, Vec<Rect>) {
    let ctx = a.ctx.clone();
    let screen_rect = Some(r4(0.0, 0.0, 900.0, 560.0));
    let mut out = ctx.run_ui(egui::RawInput { screen_rect, ..Default::default() }, |ui| a.frame(ui));
    let (mut texts, mut rects) = (vec![], vec![]);
    let mut todo: Vec<Shape> = std::mem::take(&mut out.shapes).into_iter().map(|s| s.shape).collect();
    out.drop_without_applying_deltas();
    while let Some(s) = todo.pop() {
        match s {
            Shape::Vec(v) => todo.extend(v),
            Shape::Text(t) => texts.push((t.galley.text().to_string(), t.visual_bounding_rect())),
            Shape::Rect(r) => rects.push(r.rect),
            _ => {}
        }
    }
    (texts, rects)
}
#[test]
fn small_window_covers_no_description_and_no_plan_button() {
    let (_g, mut a) = screen();
    a.page = Page::Settings;
    for en in [false, true] {
        for tab in 0..8 {
            a.settings_tab = tab;
            let mut draw = || if en { px_core::lang::in_english(|| shapes(&mut a)) } else { shapes(&mut a) };
            draw();
            let (texts, rects) = draw();
            for (s, t) in &texts {
                let over =
                    |r: &&Rect| r.left() > t.left() + 1.0 && r.left() < t.right() && r.y_range().contains(t.center().y);
                let r = rects.iter().find(over);
                assert!(r.is_none(), "zakładka {tab}: „{s}” {t:?} pod {r:?}");
            }
        }
    }
    a.page = Page::Table;
    let r = r4(0.0, 40.0, 900.0, 490.0);
    assert!(seat(&a, r, None, 480.0, 136.0).right() <= r.right() - 400.0f32.min(r.width() * 0.4));
}
