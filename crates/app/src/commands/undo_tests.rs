//! Po cofnięciu żadne usunięcie nie czeka na to, co właśnie wróciło; ratunek i usunięcie rozpoznajemy po prawdziwej ścieżce.
use super::drop_tests::{check, dir, junction, put};
use super::*;
use crate::model::tests::{app, op};
use crate::planning::{library, problems::after_run, problems::Does};
use px_plan::{execute, Exec, Op, Opts, Plan, Status};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

fn dels(p: &Plan) -> usize {
    p.ops.iter().filter(|o| o.kind == Kind::Delete).count()
}
fn title(a: &App) -> String {
    a.toast.as_ref().map(|t| format!("{} | {}", t.title, t.text)).unwrap_or_default()
}
/// Czeka na wynik cofania albo usuwania w tle.
fn wait(a: &mut App) {
    let t = Instant::now();
    while a.deleting {
        assert!(t.elapsed().as_secs() < 30);
        std::thread::sleep(std::time::Duration::from_millis(5));
        a.tick()
    }
}
/// Naprawdę wykonuje pierwsze `n` operacji planu; reszta zostaje jak po Stopie. Zwraca numer wpisu w Historii.
fn run(a: &mut App, n: usize) -> Option<u64> {
    let (plan, p) = (a.plan.clone(), Arc::new(Exec::default()));
    let o = Opts { hash: true, permanent: true };
    let rep = execute(&Plan { ops: plan.ops[..n].to_vec(), tasks: vec![] }, o, &p);
    let st = {
        let mut s = p.status.lock().unwrap();
        s.resize(plan.ops.len(), Status::Skipped);
        s.clone()
    };
    let left = plan.left(&st, &p.went.lock().unwrap());
    a.exec = Some(crate::state::ExecJob {
        p,
        start: Instant::now(),
        report: None,
        free: vec![],
        o,
        eta: Default::default(),
        before: crate::planning::eta::Before::Unknown,
        sizes: vec![0; plan.ops.len()],
        cards: after_run(&left.ops, &st),
        plan,
        undone: false,
        saved: 0,
    });
    let id = rep.id;
    a.got_exec(left, rep, vec![]);
    id
}
/// Każda droga cofania po Stopie i po błędzie usunięcia, potem „Wykonaj resztę”: pliki stoją.
#[test]
fn undo_takes_out_every_delete_of_what_came_back() {
    use std::os::windows::fs::OpenOptionsExt;
    let (_g, mut a) = app();
    for (how, fail) in [("ctrl+z", false), ("ctrl+z", true), ("historia", false), ("historia", true), ("część", false)]
    {
        let d = dir("undo");
        let at = |s: &str| format!("{d}\\{s}");
        ["F\\a", "F\\b", "F\\c"].iter().for_each(|f| put(&at(f)));
        junction(&at("J"), &at("F"));
        a.lib = Default::default();
        a.plan.ops = vec![
            op(Kind::Move, &at("F\\a"), &at("x\\a")),
            op(Kind::Move, &at("J\\c"), &at("x\\c")),
            op(Kind::Delete, &at("F"), ""),
        ];
        // drugi plan na liście też chce usunąć ten folder
        a.save_plan();
        let other = a.lib.add("inny", 1);
        a.plan.save(&library::file(&other)).unwrap();
        let held = fail.then(|| std::fs::OpenOptions::new().read(true).share_mode(1).open(at("F\\b")).unwrap());
        let id = run(&mut a, if fail { 3 } else { 2 }).unwrap();
        drop(held);
        assert_eq!((a.plan.ops.len(), Path::new(&at("F\\a")).exists()), (1, false), "{how} {fail}");
        if how == "część" {
            put(&at("F\\a")) // ktoś zajął stare miejsce, więc wróci tylko „c”
        }
        a.run(if how == "ctrl+z" { Cmd::Undo } else { Cmd::HistUndo(id) });
        // awaria w tej chwili: na dysku nie ma już planu, który zabrałby to, co wraca
        assert!(a.deleting && dels(&Plan::load(&library::file(&other)).unwrap()) == 0);
        assert_eq!(dels(&Plan::load(&plan_file()).unwrap()), 0, "{how} {fail}");
        wait(&mut a);
        assert!(title(&a).contains("Wycofane też usunięcie: F"), "{}", title(&a));
        assert!(a.exec.as_ref().unwrap().cards.is_empty(), "stare karty mają żywe przyciski");
        assert_eq!(dels(&a.plan), 0);
        let n = a.plan.ops.len();
        run(&mut a, n);
        assert!(["F\\a", "F\\b", "F\\c"].iter().all(|f| Path::new(&at(f)).exists()), "{how} {fail}");
        std::fs::remove_dir(at("J")).unwrap();
        std::fs::remove_dir_all(&d).unwrap()
    }
}
/// Usunięcie zlecone w trakcie cofania zabrałoby też to, co dopiero wraca: nie czeka w kolejce, a pytanie liczy od nowa.
#[test]
fn no_delete_waits_for_an_undo() {
    let (_g, mut a) = app();
    let film = (0, RKey::Real(a.trees[0].as_ref().unwrap().find("C:\\A\\proj\\film.mp4").unwrap()));
    let d = dir("queue");
    let at = |s: &str| format!("{d}\\{s}");
    put(&at("F\\a"));
    a.plan.ops = vec![op(Kind::Move, &at("F\\a"), &at("x\\a"))];
    let id = run(&mut a, 1).unwrap();
    a.select(0, film);
    a.run(Cmd::HistUndo(id));
    assert!(a.deleting);
    a.sizes.1.insert(at("F"), Some((0, 0)));
    for forever in [true, false] {
        a.delete_now(forever);
        assert!(a.del_queue.is_empty() && a.del_now.is_none(), "{}", title(&a));
        assert!(title(&a).contains("Trwa usuwanie albo cofanie"), "{}", title(&a))
    }
    wait(&mut a);
    assert!(Path::new(&at("F\\a")).exists() && a.sizes.1.is_empty());
    std::fs::remove_dir_all(&d).unwrap()
}
/// Ctrl+Z po cofnięciu na dysku nie wkłada takiego usunięcia z powrotem.
#[test]
fn second_undo_does_not_bring_the_delete_back() {
    let (_g, mut a) = app();
    let d = dir("twice");
    let at = |s: &str| format!("{d}\\{s}");
    ["F\\a", "other"].iter().for_each(|f| put(&at(f)));
    a.plan.ops = vec![
        op(Kind::Move, &at("F\\a"), &at("x\\a")),
        op(Kind::Delete, &at("F"), ""),
        op(Kind::Delete, &at("other"), ""),
    ];
    let id = run(&mut a, 1).unwrap();
    a.run(Cmd::DropOps(vec![at("F"), at("other")]));
    assert_eq!(a.plan.ops, []);
    a.run(Cmd::HistUndo(id));
    wait(&mut a);
    a.run(Cmd::Undo);
    assert_eq!(a.plan.ops, [op(Kind::Delete, &at("other"), "")], "obce usunięcie wraca, F nie");
    std::fs::remove_dir_all(&d).unwrap()
}
/// Skasowane od razu dowiązanie, przez które plan coś ratował.
#[test]
fn deleting_a_junction_takes_the_delete_behind_it() {
    let (_g, mut a) = app();
    let d = dir("junk");
    let at = |s: &str| format!("{d}\\{s}");
    put(&at("A\\a"));
    junction(&at("J"), &at("A"));
    a.plan.ops = vec![op(Kind::Move, &at("J\\a"), &at("x\\a")), op(Kind::Delete, &at("A"), "")];
    a.undo.push(Und::Plan(a.plan.clone()));
    let paths = vec![at("J")];
    let (ids, epoch) = (vec![], a.epoch);
    let job = DelJob { ids, paths, forever: true, epoch, was: vec![], keep: vec![], label: "J".into() };
    a.start_delete(job, true);
    wait(&mut a);
    assert!(!Path::new(&at("J")).exists());
    assert_eq!(a.plan.ops, []);
    assert!(title(&a).contains("Wycofane też usunięcie: A"), "{}", title(&a));
    assert!(a.undo.iter().all(|u| !matches!(u, Und::Plan(p) if dels(p) > 0)), "Ctrl+Z też go nie odda");
    std::fs::remove_dir_all(&d).unwrap()
}
#[test]
fn a_delete_written_twice_goes_twice() {
    let (_g, mut a) = app();
    let d = dir("two");
    let at = |s: &str| format!("{d}\\{s}");
    put(&at("srv\\F\\a"));
    junction(&at("J"), &at("srv"));
    let ops = [
        op(Kind::Move, &at("srv\\F\\a"), &at("a")),
        op(Kind::Delete, &at("srv\\F"), ""),
        op(Kind::Delete, &at("J\\F"), ""),
    ];
    a.plan.ops = ops.to_vec();
    a.run(Cmd::DropOps(vec![at("srv\\F\\a")]));
    assert_eq!(a.plan.ops, []);
    // zamiana: stare usuwane dwa razy, nowe już nie przyjdzie
    put(&at("n"));
    a.plan.ops = vec![op(Kind::Move, &at("n"), &at("srv\\F")), ops[1].clone(), ops[2].clone()];
    a.run(Cmd::DropOps(vec![at("n")]));
    assert_eq!(a.plan.ops, []);
    std::fs::remove_dir(at("J")).unwrap();
    std::fs::remove_dir_all(&d).unwrap()
}
#[test]
fn a_proposal_that_adds_nothing_does_not_undo_something_else() {
    let (_g, mut a) = app();
    let d = dir("nothing");
    let at = |s: &str| format!("{d}\\{s}");
    ["F\\keep", "other"].iter().for_each(|f| put(&at(f)));
    let item = |op: Op| px_agent::Item { op, size: 1, why: String::new() };
    let rescue = op(Kind::Move, &at("F\\keep"), &at("keep"));
    a.edit_plan(|p| p.add(op(Kind::Delete, &at("other"), "")));
    let mine = a.plan.clone();
    a.props = vec![px_agent::Proposal {
        id: "p1".into(),
        who: "test".into(),
        items: vec![item(rescue), item(op(Kind::Delete, &at("F"), ""))],
        reason: String::new(),
        when: 0,
    }];
    a.run(Cmd::Accept("p1".into(), vec![1]));
    let t = title(&a);
    assert!(t.contains("Nie dodałem usunięcia: F") && !t.contains("Ctrl+Z"), "{t}");
    assert_eq!((&a.plan, a.props.len()), (&mine, 1), "propozycja czeka dalej");
    a.run(Cmd::Undo);
    assert_eq!(a.plan, mine, "Ctrl+Z nie cofa wcześniejszej zmiany");
    std::fs::remove_dir_all(&d).unwrap()
}
/// Nowe idzie na miejsce starego przez dowiązanie: wycofanie czegoś obcego zostawia obie zmiany.
#[test]
fn an_unrelated_change_leaves_a_swap_through_a_junction() {
    let (_g, mut a) = app();
    let d = dir("swap");
    let at = |s: &str| format!("{d}\\{s}");
    ["srv\\T", "n", "z"].iter().for_each(|f| put(&at(f)));
    junction(&at("J"), &at("srv"));
    let swap = [op(Kind::Delete, &at("srv\\T"), ""), op(Kind::Move, &at("n"), &at("J\\T"))];
    a.plan.ops = [&swap[..], &[op(Kind::Move, &at("z"), &at("z2"))]].concat();
    a.run(Cmd::DropOps(vec![at("z")]));
    assert_eq!(a.plan.ops, swap);
    // zależności z ostatniego sprawdzenia wystarczą, choć dowiązania już nie widać
    a.ties = px_plan::Ties::new(&a.plan.ops);
    std::fs::remove_dir(at("J")).unwrap();
    a.run(Cmd::DropOps(vec![at("n")]));
    assert_eq!(a.plan.ops, []);
    std::fs::remove_dir_all(&d).unwrap()
}
#[test]
fn another_target_removes_the_delete_that_made_room() {
    let (_g, mut a) = app();
    let d = dir("target");
    let at = |s: &str| format!("{d}\\{s}");
    ["T", "n"].iter().for_each(|f| put(&at(f)));
    let new = op(Kind::Move, &at("n"), &at("T"));
    a.plan.ops = vec![op(Kind::Delete, &at("T"), ""), new.clone()];
    a.fixing = Some(new);
    a.fix_picked(at("inne"), true);
    assert_eq!(a.plan.ops, [op(Kind::Move, &at("n"), &at("inne\\T"))]);
    std::fs::remove_dir_all(&d).unwrap()
}
/// Tysiąc zajętych celów: jeden odczyt dysku na zmianę, nie na każdą parę (to trwało minutami).
#[test]
fn a_thousand_busy_targets_are_quick() {
    let (_g, mut a) = app();
    let d = dir("busy");
    let at = |s: &str, i: usize| format!("{d}\\{s}\\{i}");
    for s in ["S", "T"] {
        std::fs::create_dir_all(format!("{d}\\{s}")).unwrap();
        (0..1000).for_each(|i| std::fs::write(at(s, i), "x").unwrap())
    }
    a.plan.ops = (0..1000).map(|i| op(Kind::Move, &at("S", i), &at("T", i))).collect();
    let ops = a.plan.clone();
    a.issues = a.plan.validate(&[]);
    for (label, n) in [("Zastąp", 2000), ("Zachowaj oba", 1000)] {
        a.plan = ops.clone();
        let t = Instant::now();
        check(&mut a);
        let cards = t.elapsed();
        let b = a.cards.iter().flat_map(|c| &c.btn).find(|b| b.label.contains(label)).unwrap().clone();
        let t = Instant::now();
        let Does::Run(c) = b.does else { panic!() };
        a.run(c);
        let click = t.elapsed();
        eprintln!("{label}: sprawdzenie z kartami {cards:?}, kliknięcie {click:?}");
        assert_eq!(a.plan.ops.len(), n);
        assert!(click.as_secs_f64() < 2.0 && cards.as_secs() < 5, "{label}")
    }
    std::fs::remove_dir_all(&d).unwrap()
}
