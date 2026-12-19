//! AI: sprawdzanie połączeń, wybór modelu, czat o uwagach i klucze API.
use super::*;
use px_agent::{ai, Turn};
use px_core::{fmt_size, inside};

#[derive(Clone, Debug, PartialEq)]
pub enum AiCmd {
    Detect,
    Model(String),
    /// otwiera albo zamyka czat; z id od razu na tej uwadze
    Chat(Option<String>),
    Pick(String),
    Send,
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
            AiCmd::Chat(id) => {
                self.chat_open = id.is_some() || !self.chat_open;
                if let Some(id) = id {
                    self.chat_note = Some(id)
                }
                if self.chat_open {
                    self.agents_open = false;
                    if self.chat_note.is_none() {
                        self.chat_note = self.notes.last().map(|n| n.id.clone())
                    }
                    if self.ai.is_none() {
                        self.ai_detect()
                    }
                }
            }
            AiCmd::Pick(id) => self.chat_note = Some(id),
            AiCmd::Send => self.chat_send(),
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
    fn chat_send(&mut self) {
        let Some(id) = self.chat_note.clone() else { return };
        if self.chat_busy.is_some() {
            return;
        }
        let Some(m) = self.chat_model() else {
            return self.note(
                tr!("Brak połączenia z AI", "No AI connection"),
                tr!("Ustawienia → AI i agenci", "Settings → AI and agents"),
                true,
            );
        };
        let text = std::mem::take(&mut self.chat_text).trim().to_string();
        if !text.is_empty() {
            if let Err(e) = px_agent::say(&id, Turn { me: true, text, model: String::new(), proposal: String::new() }) {
                return self.note(tr!("Czat", "Chat"), &e, true);
            }
        }
        self.notes = px_agent::notes();
        let Some(n) = self.notes.iter().find(|n| n.id == id).cloned() else { return };
        // zawartość folderu z wczytanego skanu: model widzi pełne ścieżki, które może zaproponować
        let mut listing = vec![];
        for t in self.trees.iter().flatten() {
            if inside(&n.path, &t.root) {
                if let Some(i) = t.find(&n.path) {
                    let mut k: Vec<_> = t.kids(i).to_vec();
                    k.sort_by_key(|&k| std::cmp::Reverse(t.get(k).size));
                    listing = k.iter().map(|&k| (t.path(k), fmt_size(t.get(k).size))).collect();
                    break;
                }
            }
        }
        let en = match self.s.ai_lang {
            0 => px_core::lang::en(),
            l => l == 2,
        };
        let names = match (self.s.ai_names, en) {
            (1, _) | (0, false) => "Name new folders in Polish.",
            (2, _) | (0, true) => "Name new folders in English.",
            _ => "Keep the language of existing names.",
        };
        let planned: Vec<String> = self
            .plan
            .ops
            .iter()
            .filter(|o| inside(&o.src, &n.path) || inside(&o.dst, &n.path))
            .map(|o| format!("{:?} \"{}\" -> \"{}\"", o.kind, o.src, o.dst).to_lowercase())
            .collect();
        let prompt = px_agent::chat_prompt(&n, &listing, &planned, en, names);
        self.chat_busy = Some(id.clone());
        let (mid, name) = (m.id, m.name);
        self.bg(move || Msg::Chat(id, name, ai::ask(&mid, &prompt)))
    }
    pub(crate) fn got_chat(&mut self, id: String, model: String, r: Result<String, String>) {
        self.chat_busy = None;
        let Some(n) = px_agent::notes().into_iter().find(|n| n.id == id) else { return };
        let turn = match r {
            Ok(reply) => {
                let (mut text, prop) = px_agent::chat_reply(&n, &model, &reply);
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
        if let Err(e) = px_agent::say(&id, turn) {
            self.note(tr!("Czat", "Chat"), &e, true)
        }
        self.notes = px_agent::notes();
        self.props = px_agent::proposals()
    }
}
