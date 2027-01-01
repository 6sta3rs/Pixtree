//! Zmiana nazwy, nowy folder i cofanie.
use crate::commands::*;
use px_core::ROOT;
use px_plan::{Kind, Op};

impl App {
    pub(crate) fn start_rename(&mut self) {
        if let Some(&k) = self.targets().first() {
            if k.1 != RKey::Real(ROOT) {
                let text = {
                    let cx = self.cx();
                    match cx.real(k).and_then(|r| self.ov.mark.get(&r)).map(|&i| &self.plan.ops[i]) {
                        Some(o) if o.kind == Kind::Rename => o.dst.rsplit('\\').next().unwrap_or("").to_string(),
                        _ => cx.name(k),
                    }
                };
                let view = self.show_row(k);
                self.edit = Some(Edit { key: k, view, text, fresh: true, note: false })
            }
        }
    }
    /// Uwaga dla agenta do zaznaczonego folderu albo pliku, np. „zła nazwa, zmień na Projekty”.
    pub(crate) fn start_note(&mut self) {
        let Some(&k) = self.targets().first() else { return };
        let Some((d, i)) = self.cx().real(k) else { return };
        let path = self.cx().tree(d).path(i);
        let text = self.note_at(&path).map(|n| n.text.clone()).unwrap_or_default();
        let view = self.show_row(k);
        self.edit = Some(Edit { key: k, view, text, fresh: true, note: true })
    }
    pub(crate) fn note_at(&self, path: &str) -> Option<&px_agent::Note> {
        let p = px_core::norm(path);
        self.notes.iter().find(|n| px_core::norm(&n.path) == p)
    }
    /// Koniec edycji nazwy: zmiana trafia do planu, nie na dysk.
    pub fn finish_edit(&mut self, ok: bool) {
        let Some(e) = self.edit.take() else { return };
        if e.note {
            let Some((d, i)) = self.cx().real(e.key).filter(|_| ok) else { return };
            let path = self.cx().tree(d).path(i);
            match px_agent::set_note(&path, &e.text) {
                Ok(()) => {
                    self.notes = px_agent::notes();
                    if !e.text.trim().is_empty() {
                        self.note(
                            tr!("Uwaga zapisana", "Note saved"),
                            tr!(
                                "Zapytaj AI w czacie albo poczekaj na agenta.",
                                "Ask AI in the chat or wait for an agent."
                            ),
                            false,
                        );
                        if let Some(t) = &mut self.toast {
                            t.btn = Some((tr!("Zapytaj AI", "Ask AI").into(), Cmd::Ai(AiCmd::Chat(Some(path)))))
                        }
                    }
                }
                Err(err) => self.note(tr!("Nie zapisałem uwagi", "Could not save the note"), &err, true),
            }
            return;
        }
        let name = e.text.trim().to_string();
        if !ok || name.is_empty() || !self.cx().exists(e.key) {
            return;
        }
        if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) || name.ends_with('.') {
            self.note(
                tr!("Tej nazwy Windows nie przyjmie", "Windows will not accept this name"),
                tr!(
                    "Nie może mieć znaków \\ / : * ? \" < > | ani kropki na końcu.",
                    "It cannot contain \\ / : * ? \" < > | or end with a dot."
                ),
                true,
            );
            return;
        }
        let cx = self.cx();
        let path = match e.key.1 {
            RKey::Virt(_) => cx.path(e.key),
            _ => {
                let (d, i) = cx.real(e.key).unwrap();
                cx.tree(d).path(i)
            }
        };
        let new = format!("{}\\{name}", path.rsplit_once('\\').map_or("", |x| x.0));
        let virt = matches!(e.key.1, RKey::Virt(_));
        if new != path && px_core::norm(&new) != px_core::norm(&path) && cx.at(&new).is_some() {
            self.note(tr!("Taka nazwa już tu jest", "That name already exists here"), &new, true);
            return;
        }
        let v = e.view;
        let ok =
            self.edit_plan(|p| {
                if virt {
                    retarget(p, &path, &new);
                    Ok(())
                } else if let Some(o) = p.ops.iter_mut().find(|o| {
                    matches!(o.kind, Kind::Move | Kind::Copy) && px_core::norm(&o.src) == px_core::norm(&path)
                }) {
                    let d = format!("{}\\{name}", o.dst.rsplit_once('\\').map_or("", |x| x.0));
                    o.dst = d;
                    Ok(())
                } else if new == path {
                    p.remove(&path);
                    Ok(())
                } else {
                    p.add(Op { kind: Kind::Rename, src: path.clone(), dst: new.clone(), task: String::new() })
                }
            });
        if ok {
            // jeszcze w tej klatce rysują się miejsca, które pytają nakładkę o numery operacji
            self.rebuild()
        }
        if ok && virt {
            if let Some(k) = self.cx().at(&new) {
                self.open_to(v, k);
                self.select(v, k)
            }
        }
    }
    pub(crate) fn new_dir(&mut self, at: Option<Key>) {
        let at = at.or_else(|| self.targets().first().copied()).unwrap_or((self.cur(), RKey::Real(ROOT)));
        let cx = self.cx();
        if cx.trees.get(at.0 as usize).is_none_or(|t| t.is_none()) {
            return;
        }
        let at = if cx.is_dir(at) { at } else { cx.parent(at).unwrap_or(at) };
        let dir = cx.path(at).trim_end_matches('\\').to_string();
        let mut n = 1;
        let name = tr!("Nowy folder", "New folder");
        let p = loop {
            let p = format!("{dir}\\{name}{}", if n == 1 { String::new() } else { format!(" {n}") });
            if cx.at(&p).is_none() {
                break p;
            }
            n += 1
        };
        let path = p.clone();
        if !self.edit_plan(|q| q.add(Op { kind: Kind::NewDir, src: p, dst: String::new(), task: String::new() })) {
            return;
        }
        self.rebuild();
        let v = if self.page == Page::Struct { ST_R } else { at.0 };
        self.map_full = false;
        if let Some(k) = self.cx().at(&path) {
            self.open_to(v, k);
            self.select(v, k);
            self.edit = Some(Edit { key: k, view: v, text: name.into(), fresh: true, note: false })
        }
    }
    pub(crate) fn undo_last(&mut self) {
        if self.working() {
            return;
        }
        // wykonany plan nie ma numerów węzłów, a jego cofnięcie to nieraz godziny kopiowania
        if let Some(&Und::History(id, ref ids)) = self.undo.last() {
            if self.undid || ids.is_empty() && self.page != Page::Result {
                return self.ask_undo(id);
            }
            return self.undo_entry(id);
        }
        if let Some(Und::Plan(p)) = self.undo.pop() {
            (self.plan, self.undid) = (p, true);
            return self.save_plan();
        }
        self.note(
            tr!("Nie ma czego cofać", "Nothing to undo"),
            tr!("Starsze zmiany cofniesz w Historii.", "Undo older changes in History."),
            false,
        )
    }
    /// Pliki wracają na dysku dopiero po kliknięciu w dymku, kolejne Ctrl+Z tylko pyta jeszcze raz.
    fn ask_undo(&mut self, id: u64) {
        self.note(
            tr!("Cofnąć też zmiany na dysku?", "Undo the changes on disk too?"),
            tr!("Pliki wrócą na stare miejsca.", "The files go back to where they were."),
            false,
        );
        if let Some(t) = &mut self.toast {
            t.btn = Some((tr!("Cofnij na dysku", "Undo on disk").into(), Cmd::HistUndo(id)));
            t.until += std::time::Duration::from_secs(10)
        }
    }
    pub(crate) fn undo_entry(&mut self, id: u64) {
        if self.working() || self.archiving() && self.archive_needs(&px_plan::undo_paths(id)) {
            return;
        }
        // wpis zostaje na liście, aż cofnięcie się uda
        let ids = self.undo.iter().find_map(|u| match u {
            Und::History(i, v) if *i == id => Some(v.clone()),
            _ => None,
        });
        let ids = ids.unwrap_or_default();
        self.note(
            tr!("Cofam zmianę…", "Undoing the change…"),
            tr!(
                "Przy dużych folderach to potrwa. Nie wyłączaj komputera.",
                "Large folders take a while. Don't turn off the computer."
            ),
            false,
        );
        self.deleting = true;
        self.spare(id);
        let e = self.epoch;
        self.bg(move || Msg::Undone(e, id, ids, safe(|| px_plan::undo(id)).unwrap_or_else(|| Err(crash().into()))));
    }
}
