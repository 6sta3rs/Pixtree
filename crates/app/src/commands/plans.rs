//! Lista planów: otwieranie, zamykanie, nowy plan, nazwa, kolor flagi, usuwanie i import.
use super::*;
use crate::planning::library::{self, file};
use px_plan::Plan;

#[derive(Clone, Debug, PartialEq)]
pub enum PlanCmd {
    Toggle,
    Open(String),
    /// wyjście z planu: drzewo bez zmian z planu, plan zostaje na liście
    Close,
    New,
    Delete(String),
    Color(String, u8),
    Rename(String, String),
    /// import po oknie brakujących plików: true = bez brakujących
    Import(bool),
    ImportCancel,
}

impl App {
    pub(crate) fn plans(&mut self, c: PlanCmd) {
        match c {
            PlanCmd::Toggle => {
                self.plans_open = !self.plans_open;
                self.plan_name = None;
                if self.plans_open {
                    self.lib.refresh()
                }
            }
            PlanCmd::Open(id) => {
                // nieczytelnego planu nie otwieram jako pustego: pierwszy zapis skasowałby jego plik
                match Plan::load(&file(&id)) {
                    Ok(p) if self.lib.get(&id).is_some() => {
                        if self.switch_plan(Some(id), p) {
                            self.plans_open = false
                        }
                    }
                    Ok(_) => {}
                    Err(e) => self.note(tr!("Nie otworzyłem planu", "Could not open the plan"), &e, true),
                }
            }
            PlanCmd::Close => {
                if self.switch_plan(None, Plan::default()) {
                    self.plans_open = false;
                    self.note(
                        tr!("Plan zamknięty", "Plan closed"),
                        tr!("Wrócisz do niego ikoną flagi obok szukania.", "Reopen it with the flag next to search."),
                        false,
                    )
                }
            }
            PlanCmd::New => {
                let n = tr!("Nowy plan", "New plan");
                let id = self.lib.add(n, crate::widgets::now());
                if self.switch_plan(Some(id.clone()), Plan::default()) {
                    self.plan_name = Some((id, n.into()))
                } else {
                    self.lib.list.retain(|e| e.id != id)
                }
            }
            PlanCmd::Delete(id) => {
                if self.lib.active.as_deref() == Some(id.as_str()) && !self.switch_plan(None, Plan::default()) {
                    return;
                }
                self.lib.remove(&id);
                self.store_lib()
            }
            PlanCmd::Color(id, c) => {
                if let Some(e) = self.lib.get_mut(&id) {
                    e.color = c
                }
                self.store_lib()
            }
            PlanCmd::Rename(id, n) => {
                let n = n.trim();
                if let (Some(e), false) = (self.lib.get_mut(&id), n.is_empty()) {
                    e.name = n.chars().take(60).collect()
                }
                self.plan_name = None;
                self.store_lib()
            }
            PlanCmd::Import(drop) => {
                let Some(mut i) = self.import.take() else { return };
                if drop {
                    let mut k = 0;
                    i.plan.ops.retain(|_| {
                        k += 1;
                        !i.missing.contains(&(k - 1))
                    })
                }
                self.import_plan(&i.name, i.plan)
            }
            PlanCmd::ImportCancel => self.import = None,
        }
    }
    /// Wczytany z pliku plan: od razu na listę albo najpierw okno z brakującymi plikami.
    pub(crate) fn picked_plan(&mut self, p: &std::path::Path) {
        match Plan::load(p) {
            Ok(n) => {
                let missing = library::missing(&n, |s| std::fs::symlink_metadata(s).is_ok());
                let name = library::name_of(p);
                if missing.is_empty() {
                    self.import_plan(&name, n)
                } else {
                    self.import = Some(Import { name, plan: n, missing })
                }
            }
            Err(e) => self.note(tr!("Nie wczytałem planu", "Could not load the plan"), &e, true),
        }
    }
    fn import_plan(&mut self, name: &str, p: Plan) {
        let c = p.ops.len() as u64;
        // w trakcie wykonywania planu nic nie dodaję: wpis bez pliku zostałby na liście
        if self.working() {
            return;
        }
        let id = self.lib.add(name, crate::widgets::now());
        if self.switch_plan(Some(id), p) {
            self.note(
                tr!("Plan wczytany", "Plan loaded"),
                &format!("{name}: {c} {}", trn!(c, "zmiana", "zmiany", "zmian"; "change", "changes")),
                false,
            )
        }
    }
    /// Podmienia otwarty plan. Cofanie zmian dotyczyło poprzedniego planu, więc znika.
    fn switch_plan(&mut self, id: Option<String>, p: Plan) -> bool {
        if self.working() {
            return false;
        }
        self.lib.active = id;
        self.plan = p;
        self.undo.retain(|u| !matches!(u, Und::Plan(_)));
        self.plan_reveal = true;
        self.save_plan();
        self.store_lib();
        true
    }
    fn store_lib(&mut self) {
        if let Err(e) = self.lib.save() {
            self.note(tr!("Nie zapisałem listy planów", "Could not save the plan list"), &e, true)
        }
    }
}
