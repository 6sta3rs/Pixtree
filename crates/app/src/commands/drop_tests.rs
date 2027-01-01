//! Usunięcie, które czekało na inną zmianę, nie zostaje w planie bez niej, którędykolwiek ta zmiana odejdzie.
use super::*;
use crate::model::tests::{app, op};
use crate::planning::{library, problems::checked, problems::Does};
use px_plan::{Exec, Op, Plan, Status, Why};
use std::sync::Arc;

pub(super) fn dir(name: &str) -> String {
    let d = std::env::temp_dir().join(format!("pixtree-drop-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::canonicalize(&d).unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string()
}
pub(super) fn put(p: &str) {
    std::fs::create_dir_all(p.rsplit_once('\\').unwrap().0).unwrap();
    std::fs::write(p, p).unwrap()
}
pub(super) fn junction(link: &str, to: &str) {
    let c = std::process::Command::new("cmd").args(["/c", "mklink", "/J", link, to]).output().unwrap();
    assert!(c.status.success())
}
pub(super) fn check(a: &mut App) {
    a.issues = a.plan.validate(&[]);
    a.cards = checked(&a.plan.ops, &a.issues)
}
/// Pierwsze przyciski wszystkich kart, które wolno użyć naraz.
fn repair_all(a: &mut App) {
    check(a);
    let v = a.cards.iter().filter(|c| c.bad && c.auto).filter_map(|c| match &c.btn[0].does {
        Does::Run(Cmd::Fix(f)) => Some(f.clone()),
        _ => None,
    });
    a.run(Cmd::Fix(v.flatten().collect()))
}
fn press(a: &mut App, label: &str) {
    check(a);
    let b = a.cards.iter().flat_map(|c| &c.btn).find(|b| b.label == label).unwrap_or_else(|| panic!("{label}")).clone();
    let Does::Run(c) = b.does else { panic!() };
    a.run(c)
}

#[test]
fn removing_the_failed_ones_after_stop_takes_the_waiting_delete() {
    let (_g, mut a) = app();
    let d = dir("stop");
    let at = |s: &str| format!("{d}\\{s}");
    put(&at("F\\a"));
    put(&at("F\\b"));
    let plan = Plan {
        ops: vec![
            op(Kind::Move, &at("F\\a"), &at("x\\a")),
            op(Kind::Move, &at("F\\b"), &at("x\\b")),
            op(Kind::Delete, &at("F"), ""),
        ],
        tasks: vec![],
    };
    // „b” zdążyło pojechać, a usunięcie folderu jeszcze czekało
    let p = Arc::new(Exec::default());
    let st = vec![Status::Failed(Why::Locked, "zajęty".into()), Status::Done, Status::Skipped];
    *p.status.lock().unwrap() = st.clone();
    a.plan = plan.clone();
    a.exec = Some(crate::state::ExecJob {
        p,
        plan: plan.clone(),
        start: std::time::Instant::now(),
        report: None,
        free: vec![],
        o: px_plan::Opts { hash: true, permanent: true },
        eta: Default::default(),
        before: crate::planning::eta::Before::Unknown,
        sizes: vec![],
        cards: vec![],
        undone: false,
        saved: 0,
    });
    let rep = px_plan::Report { done: 1, failed: vec![(at("F\\a"), "zajęty".into())], ..Default::default() };
    a.got_exec(plan.left(&st, &[]), rep, vec![]);
    assert_eq!(a.plan.ops.len(), 2);
    a.run(Cmd::SkipFailed);
    assert_eq!(a.plan.ops, [], "folder F ma w sobie „a”, którego nikt już nie ratuje");
    a.run(Cmd::Undo);
    assert_eq!(a.plan.ops.len(), 2, "Ctrl+Z oddaje obie");
}
#[test]
fn delete_behind_a_junction_is_found() {
    let (_g, mut a) = app();
    let d = dir("junction");
    let at = |s: &str| format!("{d}\\{s}");
    put(&at("A\\keep-renamed"));
    put(&at("x"));
    junction(&at("J"), &at("A"));
    let ops = vec![op(Kind::Move, &at("J\\missing"), &at("x")), op(Kind::Delete, &at("A"), "")];
    a.plan.ops = ops.clone();
    repair_all(&mut a);
    assert_eq!(a.plan.ops, [], "karta");
    // okno importu
    let p = Plan { ops: ops.clone(), tasks: vec![] };
    assert_eq!(library::missing(&p, px_plan::exists), [0, 1], "import");
    // ✕ w panelu i „Wycofaj z planu”, choć przeniesienie jest poprawne
    put(&at("A\\missing"));
    a.plan.ops = vec![op(Kind::Move, &at("J\\missing"), &at("y")), ops[1].clone()];
    check(&mut a);
    a.run(Cmd::DropOps(vec![at("J\\missing")]));
    assert_eq!(a.plan.ops, [], "krzyżyk");
    assert!(a.toast.as_ref().is_some_and(|t| t.title.contains("usunięcie")), "mówi, że zniknęło też usunięcie");
}
#[test]
fn removing_a_move_takes_every_delete_that_waited() {
    let (_g, mut a) = app();
    let d = dir("both");
    let at = |s: &str| format!("{d}\\{s}");
    put(&at("A\\1"));
    put(&at("B\\2"));
    let ops =
        [op(Kind::Move, &at("A\\1"), &at("B\\1")), op(Kind::Delete, &at("B"), ""), op(Kind::Delete, &at("A"), "")];
    a.plan.ops = ops.to_vec();
    press(&mut a, "Wycofaj przeniesienie i usunięcie źródła");
    assert_eq!(a.plan.ops, [ops[1].clone()], "B nikt nie miał ratować, A tak");
    // świadoma decyzja po dwóch kliknięciach zostaje
    a.plan.ops = vec![op(Kind::Move, &at("A\\nie-ma"), &at("y")), ops[2].clone()];
    press(&mut a, "Usuń folder mimo to");
    assert_eq!(a.plan.ops, [ops[2].clone()]);
}
/// To samo, gdy zmiana znika przy edycji planu: przeciągnięta z powrotem, zmieniona nazwa, zastąpiona inną.
#[test]
fn edits_that_drop_the_reason_drop_the_delete() {
    let (_g, mut a) = app();
    let d = dir("edits");
    let at = |s: &str| format!("{d}\\{s}");
    for f in ["old", "new", "F\\keep"] {
        put(&at(f))
    }
    let rescue = [op(Kind::Move, &at("F\\keep"), &at("keep")), op(Kind::Delete, &at("F"), "")];
    a.plan.ops = rescue.to_vec();
    a.edit_plan(|p| {
        p.remove(&at("F\\keep"));
        Ok(())
    });
    assert_eq!(a.plan.ops, []);
    // inny cel tego samego elementu dalej go ratuje
    a.plan.ops = rescue.to_vec();
    a.edit_plan(|p| p.add(op(Kind::Move, &at("F\\keep"), &at("inne"))));
    assert_eq!(a.plan.ops.len(), 2);
    // stare miało ustąpić miejsca nowemu, a nowe idzie gdzie indziej
    a.plan.ops = vec![op(Kind::Delete, &at("old"), ""), op(Kind::Move, &at("new"), &at("old"))];
    a.edit_plan(|p| p.add(op(Kind::Move, &at("new"), &at("obok"))));
    assert_eq!(a.plan.ops, [op(Kind::Move, &at("new"), &at("obok"))]);
    // dodawanie niczego nie zabiera
    a.plan.ops = rescue.to_vec();
    a.edit_plan(|p| p.add(op(Kind::Delete, &at("old"), "")));
    assert_eq!(a.plan.ops.len(), 3);
}
#[test]
fn accepting_a_part_of_a_proposal_leaves_out_the_delete_that_waited() {
    let (_g, mut a) = app();
    let d = dir("agent");
    let at = |s: &str| format!("{d}\\{s}");
    put(&at("F\\keep"));
    let item = |op: Op| px_agent::Item { op, size: 1, why: String::new() };
    a.props = vec![px_agent::Proposal {
        id: "p1".into(),
        who: "test".into(),
        items: vec![
            item(op(Kind::Move, &at("F\\keep"), &at("keep"))),
            item(op(Kind::Delete, &at("F"), "")),
            item(op(Kind::NewDir, &at("n"), "")),
        ],
        reason: String::new(),
        when: 0,
    }];
    a.run(Cmd::Accept("p1".into(), vec![1, 2]));
    assert_eq!(a.plan.ops.iter().map(|o| o.kind).collect::<Vec<_>>(), [Kind::NewDir]);
}
#[test]
fn replacing_never_drops_another_change_of_the_old_item() {
    let (_g, mut a) = app();
    let d = dir("replace");
    let at = |s: &str| format!("{d}\\{s}");
    put(&at("T"));
    put(&at("X"));
    let ops = [op(Kind::Copy, &at("T"), &at("U")), op(Kind::Move, &at("X"), &at("T"))];
    a.plan.ops = ops.to_vec();
    check(&mut a);
    assert!(a.cards.iter().any(|c| c.bad));
    assert!(!a.cards.iter().flat_map(|c| &c.btn).any(|b| b.label.contains("Zastąp")), "nie ma czego obiecywać");
    a.run(Cmd::Fix(vec![Fix::Swap(vec![ops[1].clone()])]));
    assert_eq!(a.plan.ops, ops);
}
/// Dwa takie same wiersze w pliku planu to jedna zmiana.
#[test]
fn repeated_lines_do_not_block_the_plan() {
    let (_g, mut a) = app();
    let d = dir("lines");
    put(&format!("{d}\\old"));
    let f = std::path::PathBuf::from(format!("{d}\\p.filemap"));
    let up = d.to_uppercase();
    std::fs::write(&f, format!("delete \"{d}\\old\"\ndelete \"{d}\\old\"\ndelete \"{up}\\OLD\"\n")).unwrap();
    a.picked_plan(&f);
    check(&mut a);
    assert_eq!((a.plan.ops.len(), a.cards.iter().filter(|c| c.bad).count()), (1, 0));
}
