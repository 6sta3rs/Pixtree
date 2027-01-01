//! Co zatrzymuje plan i jakim jednym kliknięciem ruszyć dalej. Pierwszy wybór jest zalecany.
use crate::commands::{taken, Cmd, Fix};
use crate::state::Page;
use px_core::inside;
use px_plan::{key, Issue, Kind, Level, Op, Status, Ties, Why};
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq)]
pub enum Does {
    Run(Cmd),
    /// najpierw pyta, na który dysk
    Disks(Vec<Op>),
}
#[derive(Clone, Debug)]
pub struct Btn {
    pub label: String,
    pub does: Does,
    /// dopiero drugie kliknięcie działa
    pub ask: bool,
}
#[derive(Clone, Debug)]
pub struct Card {
    pub bad: bool,
    pub title: String,
    pub text: String,
    pub ops: Vec<Op>,
    pub btn: Vec<Btn>,
    /// zalecany wybór niczego nie usuwa ani nie zastępuje, więc może go użyć „Napraw wszystkie”
    pub auto: bool,
}
/// Problem jednej operacji: (numer, powód, czy błąd, tytuł, tekst).
type Found = (Option<usize>, Why, bool, String, String);
/// Tyle podobnych problemów ma osobne karty; więcej trafia na jedną.
const APART: usize = 4;

#[cfg(test)]
pub fn checked(ops: &[Op], issues: &[Issue]) -> Vec<Card> {
    review(ops, issues, &Ties::new(ops))
}
/// Karty z wyniku sprawdzania.
pub fn review(ops: &[Op], issues: &[Issue], ties: &Ties) -> Vec<Card> {
    let bad = |i: &Issue| i.level == Level::Error;
    cards(ops, issues.iter().map(|i| (i.op, i.why, bad(i), i.title.clone(), i.text.clone())).collect(), ties, false)
}
/// Karty z wykonania. `left` to plan z tym, co zostało. To, co widać też bez wykonywania, znajdzie samo ponowne sprawdzenie.
pub fn after_run(left: &[Op], st: &[Status]) -> Vec<Card> {
    let rest = st.iter().filter(|s| **s != Status::Done).enumerate();
    let found = rest.filter_map(|(i, s)| match s {
        Status::Failed(w, m) => Some((Some(i), *w, true, title(*w, left.get(i)?)?.to_string(), m.clone())),
        _ => None,
    });
    cards(left, found.collect(), &Ties::new(left), true)
}
fn title(w: Why, o: &Op) -> Option<&'static str> {
    Some(match w {
        Why::Locked => tr!("Tego używa inny program", "Another program uses this"),
        Why::Changed => tr!("Oryginał zmienił się w trakcie", "The original changed during the run"),
        Why::Space => tr!("Zabrakło miejsca", "Out of space"),
        Why::Bin => tr!("Kosz tego nie przyjął", "The Recycle Bin did not take this"),
        Why::Gone if o.kind == Kind::Delete => tr!("Nie widać tego w Koszu", "Not found in the Recycle Bin"),
        Why::Rights => tr!("Windows odmówił dostępu", "Windows denied access"),
        Why::Cloud => tr!("Plik jest tylko w chmurze", "The file is only in the cloud"),
        Why::Unfit => tr!("Ten dysk nie przechowa tych danych", "This drive cannot store this data"),
        Why::Differs => tr!("Kopia różni się od oryginału", "The copy differs from the original"),
        Why::Part => tr!("Usunięta została tylko część", "Only a part was deleted"),
        Why::Leftover => tr!("Zostało coś z przeniesionego oryginału", "Something is left of the moved original"),
        Why::Duplicate => tr!("Duplikat albo jego kopia się zmieniły", "A duplicate or its copy has changed"),
        Why::Other => tr!("Nie udało się", "It did not work"),
        _ => return None,
    })
}
fn cards(ops: &[Op], found: Vec<Found>, ties: &Ties, ran: bool) -> Vec<Card> {
    let mut out: Vec<(String, Vec<usize>, Found)> = vec![];
    for f in &found {
        let n = found.iter().filter(|g| g.1 == f.1).count();
        let own = match f.1 {
            Why::Held => continue, // rozwiąże to karta operacji, na którą czeka
            Why::Twice | Why::SameTarget | Why::Doomed => true,
            Why::Loop => false,
            _ => n <= APART,
        };
        let id = format!("{:?}{}{}", f.1, f.3, if own { &f.4 } else { "" });
        match out.iter_mut().find(|x| x.0 == id) {
            Some(x) => x.1.extend(f.0),
            None => out.push((id, f.0.into_iter().collect(), f.clone())),
        }
    }
    out.sort_by_key(|x| !x.2 .2);
    out.into_iter()
        .map(|(_, mut v, (_, why, bad, title, text))| {
            v.retain(|&i| i < ops.len());
            v.sort();
            v.dedup();
            let (btn, auto) = if v.is_empty() { (vec![], false) } else { choices(ops, ties, &v, why, ran) };
            Card { bad, title, text, ops: list(ops, &v), btn, auto: auto && bad }
        })
        .collect()
}
fn list(ops: &[Op], v: &[usize]) -> Vec<Op> {
    v.iter().map(|&i| ops[i].clone()).collect()
}
fn choices(ops: &[Op], ties: &Ties, mine: &[usize], why: Why, ran: bool) -> (Vec<Btn>, bool) {
    let btn = |l: &str, does| Btn { label: l.into(), does, ask: false };
    let run = |l: &str, c| btn(l, Does::Run(c));
    let fix = |l: &str, f| run(l, Cmd::Fix(vec![f]));
    let ask = |l: &str, f| Btn { ask: true, ..fix(l, f) };
    let all = list(ops, mine);
    let one = (all.len() == 1).then(|| all[0].clone());
    let out = ties.with(mine);
    let drop = || {
        let l = match out.len() {
            1 => tr!("Wycofaj", "Remove").to_string(),
            2 => tr!("Wycofaj oba", "Remove both").into(),
            n => trf!("Wycofaj {n}", "Remove {n}"),
        };
        fix(&l, Fix::Drop(list(ops, &out)))
    };
    let again = || run(tr!("Spróbuj ponownie", "Try again"), Cmd::Execute);
    let bin = || run(tr!("Otwórz Kosz", "Open Recycle Bin"), Cmd::RecycleBin);
    let show = |p: &str| run(tr!("Pokaż w Eksploratorze", "Show in Explorer"), Cmd::ExplorerPath(p.into()));
    let disks = || btn(tr!("Inny dysk", "Other drive"), Does::Disks(all.clone()));
    let both = |v| {
        let l = if all.len() > 2 { tr!("Zachowaj wszystkie", "Keep all") } else { tr!("Zachowaj oba", "Keep both") };
        fix(l, Fix::Beside(v))
    };
    let some = |f: &dyn Fn(&Op) -> bool| all.iter().filter(|o| f(o)).cloned().collect::<Vec<_>>();
    let del = |o: &Op| o.kind == Kind::Delete;
    match why {
        Why::Twice => {
            let mut v: Vec<&Op> = all.iter().collect();
            v.sort_by_key(|o| del(o));
            let keep = |o: &Op| {
                let l = match o.kind {
                    Kind::Move => tr!("Zostaw przeniesienie", "Keep the move"),
                    Kind::Copy => tr!("Zostaw kopię", "Keep the copy"),
                    Kind::Rename => tr!("Zostaw nową nazwę", "Keep the rename"),
                    _ => tr!("Zostaw usunięcie", "Keep the delete"),
                };
                // dwie takie same różnią się celem
                let same = all.iter().filter(|x| x.kind == o.kind).count() > 1 && !o.dst.is_empty();
                let l = if same { format!("→ {}", o.dst) } else { l.into() };
                fix(&l, Fix::Drop(all.iter().filter(|x| *x != o).cloned().collect()))
            };
            let clear = v.len() == 2 && !del(v[0]) && del(v[1]);
            (v.into_iter().take(3).map(keep).collect(), clear)
        }
        Why::SameTarget if all.len() > 1 => {
            let v = ties.with(&mine[1..]);
            let l = tr!("Zostaw tylko pierwszą", "Keep only the first");
            (vec![both(all[1..].to_vec()), fix(l, Fix::Drop(list(ops, &v)))], true)
        }
        Why::Doomed => {
            let v = ties.with(&mine.iter().copied().filter(|&i| !del(&ops[i])).collect::<Vec<_>>());
            // oprócz usunięcia z tej karty na przeniesienie mogło czekać inne, z folderu, z którego ono zabiera
            let l = if v.iter().any(|&i| del(&ops[i])) {
                tr!("Wycofaj przeniesienie i usunięcie źródła", "Remove the move and the source delete")
            } else {
                tr!("Wycofaj przeniesienie", "Remove the move")
            };
            let keep = fix(tr!("Wycofaj usunięcie", "Remove the delete"), Fix::Drop(some(&del)));
            (vec![keep, fix(l, Fix::Drop(list(ops, &v)))], true)
        }
        Why::Exists | Why::Taken => {
            let mut v = vec![fix(tr!("Zachowaj oba", "Keep both"), Fix::Beside(all.clone()))];
            // celu, w którym leży źródło, nie da się zastąpić, a z tym, co plan już zmienia, nie wiadomo, co by się stało
            let busy = if why == Why::Exists { taken(ops) } else { Default::default() };
            if why == Why::Exists
                && all.iter().all(|o| !o.dst.is_empty() && !inside(&o.src, &o.dst) && !busy.contains(&key(&o.dst)))
            {
                v.push(fix(tr!("Zastąp, stare do Kosza", "Replace, old to Bin"), Fix::Swap(all.clone())))
            }
            v.push(drop());
            (v, true)
        }
        Why::Inside | Why::UnderFile => {
            let to = one
                .filter(|o| !o.dst.is_empty())
                .map(|o| fix(tr!("Wybierz inny cel", "Pick another target"), Fix::Target(o)));
            (to.into_iter().chain([drop()]).collect(), false)
        }
        Why::Loop => {
            let mut v: Vec<usize> = mine.to_vec();
            v.sort_by_key(|&i| !del(&ops[i]));
            let name = |i: usize| ops[i].src.rsplit('\\').next().unwrap_or("").to_string();
            let one = |i: usize| {
                let l = trf!("Wycofaj: {}", "Remove: {}", name(i));
                fix(&l, Fix::Drop(list(ops, &ties.with(&[i]))))
            };
            (v.into_iter().take(2).map(one).collect(), true)
        }
        Why::Gone if all.iter().all(del) => (vec![bin(), drop()], false),
        Why::Gone => {
            let pick = one.map(|o| fix(tr!("Wskaż ponownie", "Find it again"), Fix::Source(o)));
            if out.len() == all.len() {
                return (pick.into_iter().chain([drop()]).collect(), false);
            }
            // element mógł zostać w tym folderze pod nową nazwą
            let rest = ask(tr!("Usuń folder mimo to", "Delete the folder anyway"), Fix::Only(all.clone()));
            ([drop()].into_iter().chain(pick).chain([rest]).collect(), true)
        }
        Why::Arrived => (vec![drop(), show(&all[0].dst)], true),
        Why::Path | Why::Protected => (vec![drop()], true),
        Why::Drive => {
            let back = run(tr!("Sprawdź ponownie", "Check again"), if ran { Cmd::Execute } else { Cmd::PlanCheck });
            let here = |o: &Op| !o.dst.is_empty() && o.src.get(..3).is_some_and(px_plan::exists);
            let to = all.iter().all(here).then(disks);
            ([back].into_iter().chain(to).chain([drop()]).collect(), false)
        }
        Why::Space => (vec![disks(), bin(), drop()], false),
        Why::Unfit => (vec![disks(), drop()], false),
        Why::Bin => {
            let l = tr!("Usuń na stałe", "Delete permanently");
            (vec![bin(), drop(), ask(l, Fix::Forever(all.clone()))], false)
        }
        Why::Duplicate => {
            let find = run(tr!("Szukaj ponownie", "Search again"), Cmd::Page(Page::Dups));
            (vec![fix(tr!("Zachowaj plik", "Keep the file"), Fix::Drop(all.clone())), find], true)
        }
        Why::Cloud | Why::Part | Why::Leftover => (vec![show(&all[0].src), drop()], false),
        _ if ran => (vec![again(), drop()], false),
        _ => (vec![drop()], false),
    }
}
/// Operacje, które na pewno nie ruszą.
pub fn stuck(issues: &[Issue]) -> HashSet<usize> {
    issues.iter().filter(|i| i.level == Level::Error).filter_map(|i| i.op).collect()
}
