//! Wybrany plik albo folder: dokończenie tego, o co pytało okno.
use crate::{state::*, work::*};
use px_core::{plural, ROOT};
use px_plan::{Kind, Plan};

impl App {
    pub(crate) fn got_picked(&mut self, k: Pick, p: std::path::PathBuf) {
        let s = p.to_string_lossy().to_string();
        match k {
            Pick::Scan => {
                let d = self.add_folder(&s);
                self.show(d);
                self.page = Page::Tree;
                self.start_scan(d, false)
            }
            Pick::Move | Pick::Copy => {
                let t = std::mem::take(&mut self.held);
                self.plan_to(if k == Pick::Move { Kind::Move } else { Kind::Copy }, &t, &s)
            }
            Pick::PlanLoad => match Plan::load(&p) {
                Ok(n) => {
                    let c = n.ops.len() as u64;
                    self.edit_plan(|o| {
                        *o = n;
                        Ok(())
                    });
                    self.note("Plan wczytany", &format!("{c} {}", plural(c, "operacja", "operacje", "operacji")), false)
                }
                Err(e) => self.note("Nie wczytałem planu", &e, true),
            },
            Pick::PlanSave => {
                let r = self.plan.save(&p);
                match r {
                    Ok(()) => self.note("Plan zapisany", &s, false),
                    Err(e) => self.note("Nie zapisałem planu", &e, true),
                }
            }
            Pick::Csv => {
                if let Some(t) = self.trees[self.cur() as usize].clone() {
                    let at = self.active_real().map_or(ROOT, |x| x.1);
                    self.note("Zapisuję CSV…", &s, false);
                    self.bg(move || match px_tools::export_csv(&t, at, &p) {
                        Ok(n) => Msg::Note(format!("CSV gotowy: {} wierszy", px_core::fmt_num(n)), false),
                        Err(e) => Msg::Note(format!("CSV: {e}"), true),
                    })
                }
            }
            Pick::Report => {
                let t = crate::pages::bench_report(self);
                match std::fs::write(&p, t) {
                    Ok(()) => self.note("Raport zapisany", &s, false),
                    Err(e) => self.note("Nie zapisałem raportu", &e.to_string(), true),
                }
            }
            Pick::Rule(i) => {
                let n = crate::pages::RULES[i].0;
                self.s.rules.retain(|r| r.0 != n);
                self.s.rules.push((n.to_string(), s))
            }
        }
    }
}
