//! Start planu: co czeka, co nie ruszy i czy duplikaty nadal są duplikatami.
use super::{problems, problems::stuck};
use crate::{state::*, work::*};
use px_plan::{Exec, Kind, Plan, State, Why};
use std::collections::HashMap;
use std::io::Read;
use std::sync::{atomic::Ordering::Relaxed, Arc};
use std::time::Instant;

/// Ścieżka, rozmiar i data pliku ze skanu.
type Seen = (String, u64, u32);

impl App {
    /// Na co musi poczekać start planu.
    pub(crate) fn held_up(&self) -> Option<&'static str> {
        if self.deleting {
            Some(tr!("Ruszy po trwającym usuwaniu albo cofaniu.", "Starts after the current delete or undo."))
        } else if self.archiving() {
            Some(tr!("Ruszy, gdy skończy się archiwum.", "Starts when the archive finishes."))
        } else if self.disks.iter().any(|d| d.job.is_some()) {
            Some(tr!("Ruszy, gdy skończy się skan.", "Starts when the scan finishes."))
        } else if self.checking || self.dirty {
            Some(tr!("Ruszy, gdy skończę sprawdzać plan.", "Starts when the plan check finishes."))
        } else {
            None
        }
    }
    /// Ile jest problemów i ile uwag.
    pub fn count_issues(&self) -> (u64, u64) {
        let e = self.cards.iter().filter(|c| c.bad).count();
        (e as u64, (self.cards.len() - e) as u64)
    }
    pub(crate) fn execute(&mut self) {
        if self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
            self.page = Page::Exec;
            return;
        }
        let bad = stuck(&self.issues).len();
        if self.held_up().is_some() {
            self.waiting = Some((self.plan.clone(), bad));
            self.s.plan_open = true; // panel pokazuje, że start czeka
            self.page = Page::Review;
            return;
        }
        if bad >= self.plan.ops.len() {
            self.page = Page::Review;
            self.note(
                tr!("Żadna zmiana nie może teraz ruszyć", "No change can start now"),
                tr!("Wybierz rozwiązanie na liście problemów.", "Pick a solution in the list of problems."),
                true,
            );
            return;
        }
        let p = Arc::new(Exec::default());
        let o = px_plan::Opts { hash: self.s.hash, permanent: self.s.permanent };
        let bad = stuck(&self.issues);
        let before = self.before(&bad);
        let sizes = (0..self.plan.ops.len()).map(|i| crate::pages::op_size(self, i)).collect();
        let free = self.disks.iter().enumerate().map(|(i, d)| (d.d.free, self.ov.free_after(i, d.d.free).0)).collect();
        self.exec = Some(ExecJob {
            p: p.clone(),
            plan: self.plan.clone(),
            start: Instant::now(),
            report: None,
            free,
            o,
            eta: Default::default(),
            before,
            sizes,
            cards: vec![],
            undone: false,
            saved: 0,
        });
        self.page = Page::Exec;
        let (plan, trees, roots) = (self.plan.clone(), self.trees.clone(), self.roots());
        let guard: HashMap<String, (Seen, Vec<Seen>)> =
            self.s.guard.iter().map(|g| (g.0 .0.clone(), g.clone())).collect();
        self.bg(move || {
            let r = safe(|| {
                let bad = changed(&plan, &guard, &p);
                p.hold.lock().unwrap().extend(bad);
                px_plan::execute(&plan, o, &p)
            });
            let r = r.unwrap_or_else(|| px_plan::Report {
                failed: vec![(String::new(), crash().into())],
                ..Default::default()
            });
            let st = p.status.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let went = p.went.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let (left, t) = super::execute::after_exec(&plan, &st, &went, &trees, &roots);
            let cards = problems::after_run(&left.ops, &st);
            Msg::Exec(left, r, t, cards)
        });
    }
    /// Zlecony wcześniej start rusza sam, gdy nic już nie trwa. Zmieniony plan albo nowe problemy go odwołują.
    pub(crate) fn start_waiting(&mut self) {
        let Some((plan, bad)) = &self.waiting else { return };
        if *plan != self.plan {
            self.waiting = None;
            let l = tr!("Plan nie ruszy: zmienił się po zleceniu startu", "The plan will not start: it changed");
            match &mut self.toast {
                // „Cofnij” po usuwaniu, na które czekał plan, zostaje
                Some(t) if t.btn.is_some() => t.text = format!("{l}. {}", t.text),
                _ => self.note(l, tr!("Sprawdź go i wykonaj jeszcze raz.", "Check it and run it again."), true),
            }
        } else if self.held_up().is_none() {
            let new = stuck(&self.issues).len() > *bad;
            self.waiting = None;
            if new {
                self.page = Page::Review;
                self.note(
                    tr!("Nie zacząłem: plan ma problemy", "Not started: the plan has problems"),
                    tr!("Możesz je naprawić albo wykonać resztę.", "You can fix them or run the rest."),
                    true,
                )
            } else {
                self.execute()
            }
        }
    }
}
/// Usunięcia duplikatów, których nie wolno zacząć: plik się zmienił, a żadna z kopii, które mają zostać, nie jest z nim zgodna.
fn changed(plan: &Plan, guard: &HashMap<String, (Seen, Vec<Seen>)>, p: &Exec) -> Vec<(usize, Why, String)> {
    if guard.is_empty() {
        return vec![];
    }
    // prawdziwe miejsca: przez dowiązanie plik wygląda na własną kopię, a kopia na taką, której plan nie usuwa
    let at = |p: &str| px_core::norm(&px_plan::real(p));
    let real = Plan {
        ops: plan.ops.iter().map(|o| px_plan::Op { src: px_plan::key(&o.src), ..o.clone() }).collect(),
        tasks: vec![],
    };
    let ix = real.index();
    let bad = |src: &str| {
        let Some((a, keep)) = guard.get(src).filter(|_| px_plan::exists(src)) else { return false };
        let here = at(src);
        let keep: Vec<&Seen> = keep
            .iter()
            .filter(|k| {
                let k = at(&k.0);
                k != here && !matches!(ix.state(&k), State::Delete(_))
            })
            .collect();
        // nic się nie zmieniło od porównania treści
        if same(&a.0, a.1, a.2) && keep.iter().any(|k| same(&k.0, k.1, k.2)) {
            return false;
        }
        *p.current.lock().unwrap() = src.into();
        let found = keep.iter().any(|k| equal(src, &k.0, p).unwrap_or(false));
        // zatrzymane w połowie: nic nie wiadomo, a po zatrzymaniu i tak nic nie ruszy
        !found && !p.stop.load(Relaxed)
    };
    let del = plan.ops.iter().enumerate().filter(|(_, o)| o.kind == Kind::Delete && bad(&o.src));
    del.map(|(i, o)| {
        let t = trf!(
            "nie usunięto, bo nie ma już drugiego takiego samego pliku: {}",
            "not deleted, because there is no other identical file any more: {}",
            o.src
        );
        (i, Why::Duplicate, t)
    })
    .collect()
}
/// Czy oba pliki mają tę samą treść.
fn equal(a: &str, b: &str, p: &Exec) -> std::io::Result<bool> {
    let (mut f, mut g) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    if f.metadata()?.len() != g.metadata()?.len() {
        return Ok(false);
    }
    let (mut x, mut y) = (vec![0; 1 << 20], vec![0; 1 << 20]);
    loop {
        let n = f.read(&mut x)?;
        if n == 0 {
            return Ok(g.read(&mut y)? == 0);
        }
        g.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] || p.stop.load(Relaxed) {
            return Ok(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tests::{app, op};

    #[test]
    fn changed_duplicate_is_deleted_only_with_an_equal_copy() {
        let d = std::env::temp_dir().join(format!("pixtree-dup-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let at = |s: &str| d.join(s).to_string_lossy().to_string();
        for (n, t) in [("a", "1234"), ("b", "1234"), ("c", "123x")] {
            std::fs::write(at(n), t).unwrap()
        }
        // data 1 z 1970 roku: od szukania duplikatów każdy plik się zmienił
        let seen = |n: &str| (at(n), 4, 1);
        let run = |keep: &[&str], more: &[&str]| {
            let guard = [(at("a"), (seen("a"), keep.iter().map(|k| seen(k)).collect()))].into();
            let ops = ["a"].iter().chain(more).map(|n| op(Kind::Delete, &at(n), "")).collect();
            changed(&Plan { ops, tasks: vec![] }, &guard, &Exec::default())
                .iter()
                .map(|x| (x.0, x.1))
                .collect::<Vec<_>>()
        };
        assert_eq!(run(&["b"], &[]), [], "ta sama treść");
        assert_eq!(run(&["c", "b"], &[]), []);
        assert_eq!(run(&["c"], &[]), [(0, Why::Duplicate)], "inna treść");
        assert_eq!(run(&["b"], &["b"]), [(0, Why::Duplicate)], "kopia też ma zniknąć");
        assert_eq!(run(&["a", "x"], &[]), [(0, Why::Duplicate)], "plik nie jest własną kopią");
        let _ = std::fs::remove_dir_all(&d);
    }
    /// Kopia oglądana przez dowiązanie to ten sam plik, a skasowana razem z folderem, na który ono pokazuje, żadną kopią nie jest.
    #[test]
    fn a_file_seen_through_a_junction_is_not_its_own_copy() {
        let d = std::env::temp_dir().join(format!("pixtree-dupj-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let at = |s: &str| d.join(s).to_string_lossy().to_string();
        for f in ["A", "C"] {
            std::fs::create_dir_all(at(f)).unwrap();
            std::fs::write(at(&format!("{f}\\f")), "1234").unwrap()
        }
        let c = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &at("B"), &at("A")]).output().unwrap();
        assert!(c.status.success());
        let m = std::fs::metadata(at("A\\f")).unwrap().modified().unwrap();
        let mtime = m.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as u32;
        // data bez zmian (szybka droga) i zmieniona (porównanie treści)
        for t in [mtime, 1] {
            let seen = |n: &str| (at(n), 4, t);
            let run = |del: &[&str], keep: &str| {
                let guard = [(at(del[0]), (seen(del[0]), vec![seen(keep)]))].into();
                let ops = del.iter().map(|n| op(Kind::Delete, &at(n), "")).collect();
                changed(&Plan { ops, tasks: vec![] }, &guard, &Exec::default()).len()
            };
            assert_eq!(run(&["A\\f"], "B\\f"), 1, "{t}: sam jest swoją kopią");
            assert_eq!(run(&["C\\f", "A"], "B\\f"), 1, "{t}: kopia znika razem z A");
            assert_eq!(run(&["C\\f"], "B\\f"), 0, "{t}: prawdziwa kopia");
        }
        // zatrzymanie w trakcie to nie „brak drugiego pliku”
        let guard = [(at("C\\f"), ((at("C\\f"), 4, 1), vec![(at("A\\f"), 4, 1)]))].into();
        let e = Exec::default();
        e.stop.store(true, Relaxed);
        let p = Plan { ops: vec![op(Kind::Delete, &at("C\\f"), "")], tasks: vec![] };
        assert_eq!(changed(&p, &guard, &e), []);
        let _ = std::fs::remove_dir(at("B"));
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn start_waits_for_the_check_and_stops_at_new_problems() {
        let (_g, mut a) = app();
        a.plan.ops = vec![op(Kind::Delete, "C:\\A\\proj", "")];
        (a.dirty, a.checking) = (false, true);
        a.execute();
        assert!(a.waiting.is_some() && a.exec.is_none());
        a.start_waiting();
        assert!(a.waiting.is_some() && a.exec.is_none(), "sprawdzanie jeszcze trwa");
        // sprawdzanie znalazło problem, o którym użytkownik nie wiedział
        a.issues = vec![px_plan::Issue {
            level: px_plan::Level::Error,
            why: Why::Protected,
            op: Some(0),
            title: String::new(),
            text: String::new(),
        }];
        a.checking = false;
        a.start_waiting();
        assert!(a.waiting.is_none() && a.exec.is_none() && a.page == Page::Review);
        // zmiana planu odwołuje zlecony start
        a.issues.clear();
        a.checking = true;
        a.execute();
        a.plan.ops.clear();
        a.checking = false;
        a.start_waiting();
        assert!(a.waiting.is_none() && a.exec.is_none());
    }
}
