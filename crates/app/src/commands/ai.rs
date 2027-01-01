//! AI: sprawdzanie połączeń, wybór modelu, czat o folderze i klucze API.
use super::*;
use px_agent::{ai, Turn};
use px_core::{fmt_size, inside, ROOT};

#[derive(Clone, Debug, PartialEq)]
pub enum AiCmd {
    Detect,
    Model(String),
    /// otwiera albo zamyka czat; ze ścieżką od razu o tym folderze
    Chat(Option<String>),
    /// rozmowa o innym folderze
    Pick(String),
    Send,
    /// gotowe pytanie z pustego czatu
    Ask(String),
    KeyOpen,
    KeyTest,
    KeySave,
    KeyDelete(String),
    KeyClose,
}

impl App {
    pub(crate) fn ai_cmd(&mut self, c: AiCmd) {
        match c {
            AiCmd::Detect => self.ai_detect(),
            AiCmd::Model(m) => self.s.ai_model = m,
            AiCmd::Chat(at) => self.toggle_chat(at),
            AiCmd::Pick(path) => self.chat_about(path),
            AiCmd::Send => {
                let q = self.chat_text.clone();
                if self.chat_send(&q) {
                    self.chat_text.clear()
                }
            }
            AiCmd::Ask(q) => drop(self.chat_send(&q)),
            AiCmd::KeyOpen => self.key_dlg = Some(KeyDlg { prov: 0, key: String::new(), test: None, busy: false }),
            AiCmd::KeyClose => self.key_dlg = None,
            AiCmd::KeyTest => {
                if let Some(k) = &mut self.key_dlg {
                    k.busy = true;
                    let (p, key) = (ai::PROVIDERS[k.prov].0, k.key.trim().to_string());
                    self.bg(move || Msg::KeyTest(ai::test_key(p, &key)))
                }
            }
            AiCmd::KeySave => {
                let Some(k) = self.key_dlg.take() else { return };
                match ai::set_key(ai::PROVIDERS[k.prov].0, k.key.trim()) {
                    Ok(()) => {
                        self.note(
                            tr!("Klucz zapisany", "Key saved"),
                            tr!("W Menedżerze poświadczeń Windows.", "In Windows Credential Manager."),
                            false,
                        );
                        self.ai_detect()
                    }
                    Err(e) => self.note(tr!("Nie zapisałem klucza", "Could not save the key"), &e, true),
                }
            }
            AiCmd::KeyDelete(p) => {
                ai::delete_key(&p);
                self.ai_detect()
            }
        }
    }
    fn ai_detect(&mut self) {
        if !self.ai_checking {
            self.ai_checking = true;
            self.bg(|| Msg::Ai(ai::detect()))
        }
    }
    /// Nazwa wybranego modelu albo pierwszego dostępnego (gdy wybrany zniknął).
    pub(crate) fn chat_model(&self) -> Option<ai::Model> {
        let all = ai::models(self.ai.as_ref()?);
        all.iter().find(|m| m.id == self.s.ai_model).or(all.first()).cloned()
    }
    /// Czat stoi obok drzewa albo Struktury; na innych ekranach czeka schowany.
    pub(crate) fn chat_shown(&self) -> bool {
        self.chat_open && matches!(self.page, Page::Tree | Page::Struct)
    }
    fn toggle_chat(&mut self, at: Option<String>) {
        if at.is_none() && self.chat_shown() {
            self.chat_open = false;
            return;
        }
        if self.shown().is_empty() {
            return;
        }
        if !matches!(self.page, Page::Tree | Page::Struct) {
            self.run(Cmd::Page(Page::Tree))
        }
        if let Some(p) = at {
            self.chat_about(p)
        } else if !self.chat_open || self.chat_at.is_none() {
            self.chat_at = self.chat_here()
        }
        (self.chat_open, self.chat_focus, self.agents_open) = (true, true, false);
        if self.ai.is_none() {
            self.ai_detect()
        }
    }
    /// Rozmowa o tym folderze. Obok czatu w małym oknie mieści się jeden panel: ten z folderem.
    fn chat_about(&mut self, path: String) {
        let d = self.cx().at(&path).map(|k| k.0);
        if let Some(d) = d.filter(|d| self.page == Page::Tree && self.shown().contains(d)) {
            self.focus = d
        }
        self.chat_at = Some(path)
    }
    /// Folder pod kursorem drzewa: dla pliku jego folder, a bez wskazanego wiersza cały dysk.
    pub(crate) fn chat_here(&self) -> Option<String> {
        let (d, i) = self.active_real().unwrap_or((self.cur(), ROOT));
        let t = self.trees.get(d as usize)?.as_ref()?;
        Some(t.path(if t.get(i).is_dir() { i } else { t.get(i).parent }))
    }
    /// Rozmowa o bieżącym folderze, jeśli już była.
    pub(crate) fn chat_note(&self) -> Option<&px_agent::Note> {
        self.note_at(self.chat_at.as_ref()?)
    }
    /// Folder rozmowy w wczytanym skanie.
    fn chat_dir(&self) -> Option<(&px_core::Tree, px_core::Id)> {
        let p = self.chat_at.as_ref()?;
        self.trees.iter().flatten().find_map(|t| Some((&**t, t.find(p)?)))
    }
    /// Folder rozmowy zniknął ze skanu: AI nie dostałoby jego zawartości.
    pub(crate) fn chat_gone(&self) -> bool {
        self.chat_at.is_some() && self.chat_dir().is_none()
    }
    fn chat_send(&mut self, q: &str) -> bool {
        let Some((id, m, prompt)) = self.chat_question(q) else { return false };
        // po kliknięciu pytania Enter ma trafiać do pola czatu, a nie w wiersz drzewa
        (self.chat_busy, self.chat_focus) = (Some(id.clone()), true);
        self.bg(move || Msg::Chat(id, m.name, ai::ask(&m.id, &prompt)));
        true
    }
    /// Zapisuje pytanie przy folderze rozmowy i układa je dla modelu: (uwaga, model, całe pytanie).
    /// None: teraz nie da się wysłać i niczego nie zapisano.
    pub(crate) fn chat_question(&mut self, q: &str) -> Option<(String, ai::Model, String)> {
        if self.chat_busy.is_some() {
            return None;
        }
        // najpierw model i folder: bez nich nie może zostać uwaga, na którą nikt nie odpowie
        let (m, path) = (self.chat_model()?, self.chat_at.clone()?);
        // zawartość folderu z wczytanego skanu: model widzi pełne ścieżki, które może zaproponować
        let (t, i) = self.chat_dir()?;
        let mut k: Vec<_> = t.kids(i).iter().filter(|&&k| !t.get(k).is_gone()).collect();
        k.sort_by_key(|&&k| std::cmp::Reverse(t.get(k).size));
        let listing: Vec<_> = k.iter().map(|&&k| (t.path(k), fmt_size(t.get(k).size))).collect();
        self.notes = px_agent::notes();
        let old = self.note_at(&path).map(|n| n.id.clone());
        let r = match old {
            None => px_agent::set_note(&path, q),
            Some(_) if q.trim().is_empty() => Ok(()),
            // `set_note` podmieniłoby tekst uwagi i skasowało jej odpowiedź
            Some(id) => {
                px_agent::say(&id, Turn { me: true, text: q.into(), model: String::new(), proposal: String::new() })
            }
        };
        if let Err(e) = r {
            self.note(tr!("Pytanie nie zostało zapisane", "The question was not saved"), &e, true);
            return None;
        }
        self.notes = px_agent::notes();
        let n = self.note_at(&path)?.clone();
        // bez etykiet: sama litera wystarcza, żeby wskazać cel
        let real = self.disks.iter().filter(|d| d.d.root.len() <= 3 && !d.gone && d.d.total > 0);
        let drives: Vec<_> = real.map(|d| (d.d.root.clone(), fmt_size(d.d.free))).collect();
        let (en, names) = px_agent::chat_langs(self.s.ai_lang, self.s.ai_names, px_core::lang::en());
        let planned: Vec<String> = self
            .plan
            .ops
            .iter()
            .filter(|o| inside(&o.src, &n.path) || inside(&o.dst, &n.path))
            .map(|o| format!("{:?} \"{}\" -> \"{}\"", o.kind, o.src, o.dst).to_lowercase())
            .collect();
        let prompt = px_agent::chat_prompt(&n, &listing, &drives, &planned, en, names);
        Some((n.id, m, prompt))
    }
    /// Przyjęta propozycja z czatu zostaje w rozmowie: widzi to użytkownik, a przy następnym pytaniu także model.
    pub(crate) fn chat_added(&mut self, proposal: &str, n: u64, size: u64) {
        let Some(id) = self.notes.iter().find(|n| n.chat.iter().any(|t| t.proposal == proposal)).map(|n| n.id.clone())
        else {
            return;
        };
        let what = trn!(n, "zmiana", "zmiany", "zmian"; "change", "changes");
        // „przyjęte”, a nie „w planie”: to zostaje prawdą także po Ctrl+Z
        let text =
            trf!("✓ Propozycja przyjęta: {n} {what} · {}", "✓ Proposal accepted: {n} {what} · {}", fmt_size(size));
        if let Err(e) = px_agent::say(&id, Turn { me: true, text, model: String::new(), proposal: String::new() }) {
            self.note(tr!("Zapytaj AI", "Ask AI"), &e, true)
        }
        self.notes = px_agent::notes()
    }
    pub(crate) fn got_chat(&mut self, id: String, model: String, r: Result<String, String>) {
        self.chat_busy = None;
        let Some(n) = px_agent::notes().into_iter().find(|n| n.id == id) else { return };
        let turn = match r {
            Ok(reply) => {
                let size = |p: &str| {
                    let t = self.trees.iter().flatten();
                    t.filter(|t| inside(p, &t.root)).find_map(|t| Some(t.get(t.find(p)?).size)).unwrap_or(0)
                };
                let (mut text, prop) = px_agent::chat_reply(&n, &model, &reply, size);
                let proposal = match prop {
                    Ok(p) => p.unwrap_or_default(),
                    Err(e) => {
                        text += &trf!("\n(Propozycja nieprawidłowa: {})", "\n(Invalid proposal: {})", e);
                        String::new()
                    }
                };
                let short: String = text.chars().take(200).collect();
                let _ = px_agent::answer_note(&id, &short);
                Turn { me: false, text, model, proposal }
            }
            Err(e) => Turn { me: false, text: trf!("Błąd: {}", "Error: {}", e), model, proposal: String::new() },
        };
        let name = crate::panels::leaf(&n.path);
        let title = if px_agent::failed(&turn) {
            trf!("AI nie odpowiedziało: {name}", "AI did not answer: {name}")
        } else {
            trf!("AI odpowiedziało: {name}", "AI answered: {name}")
        };
        let saved = px_agent::say(&id, turn);
        self.notes = px_agent::notes();
        self.props = px_agent::proposals();
        if let Err(e) = saved {
            self.note(tr!("Zapytaj AI", "Ask AI"), &e, true)
        } else if !self.chat_shown() || self.chat_note().is_none_or(|x| x.id != id) {
            self.note(&title, "", false);
            if let Some(t) = &mut self.toast {
                t.btn = Some((tr!("Otwórz czat", "Open chat").into(), Cmd::Ai(AiCmd::Chat(Some(n.path)))));
                t.until += std::time::Duration::from_secs(10)
            }
        }
    }
}
