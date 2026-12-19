//! Wybrany plik albo folder: dokończenie tego, o co pytało okno.
use crate::{state::*, work::*};
use px_core::ROOT;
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
                    self.plan_reveal = true;
                    self.note(
                        tr!("Plan wczytany", "Plan loaded"),
                        &format!("{c} {}", trn!(c, "operacja", "operacje", "operacji"; "operation", "operations")),
                        false,
                    )
                }
                Err(e) => self.note(tr!("Nie wczytałem planu", "Could not load the plan"), &e, true),
            },
            Pick::PlanSave => {
                let r = self.plan.save(&p);
                match r {
                    Ok(()) => self.note(tr!("Plan zapisany", "Plan saved"), &s, false),
                    Err(e) => self.note(tr!("Nie zapisałem planu", "Could not save the plan"), &e, true),
                }
            }
            Pick::Csv => {
                if let Some(t) = self.trees[self.cur() as usize].clone() {
                    let at = self.active_real().map_or(ROOT, |x| x.1);
                    self.note(tr!("Zapisuję CSV…", "Saving CSV…"), &s, false);
                    self.bg(move || match px_tools::export_csv(&t, at, &p) {
                        Ok(n) => {
                            Msg::Note(trf!("CSV gotowy: {} wierszy", "CSV ready: {} rows", px_core::fmt_num(n)), false)
                        }
                        Err(e) => Msg::Note(format!("CSV: {e}"), true),
                    })
                }
            }
            Pick::Report => {
                let t = crate::pages::bench_report(self);
                match std::fs::write(&p, t) {
                    Ok(()) => self.note(tr!("Raport zapisany", "Report saved"), &s, false),
                    Err(e) => {
                        self.note(tr!("Nie zapisałem raportu", "Could not save the report"), &e.to_string(), true)
                    }
                }
            }
            Pick::Rule(i) => {
                let n = crate::pages::RULES[i];
                self.s.rules.retain(|r| r.0 != n);
                self.s.rules.push((n.to_string(), s))
            }
        }
    }
}
