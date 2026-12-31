//! Współpraca z agentami: propozycje zmian, dziennik i poziom dostępu (pliki w px_core::data_dir()).
pub mod ai;
mod chat;
#[cfg(test)]
mod chat_tests;
mod config;
mod files;
mod journal;
mod notes;
mod paths;
mod proposals;
#[cfg(test)]
mod tests;
mod text;

pub use chat::{chat_langs, chat_prompt, chat_reply, failed, say};
pub use config::{config, load_protected, set_config, set_language};
pub use journal::{log, log_tail};
pub use notes::{answer_note, notes, set_note};
pub use paths::{drive_path, refuse};
pub use proposals::{close, closed, proposals, recent_closed, submit};
pub use text::{clean, new_id, now, same_agent, unknown_agent};

use px_plan::Op;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub op: Op,
    pub size: u64,
    /// krótkie uzasadnienie agenta
    pub why: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub id: String,
    pub who: String,
    pub reason: String,
    /// sekundy od 1970
    pub when: u64,
    pub items: Vec<Item>,
}
/// Uwaga użytkownika do pliku albo folderu, którą ma obsłużyć agent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub path: String,
    pub text: String,
    /// sekundy od 1970
    pub when: u64,
    /// co agent z nią zrobił; pusta = czeka
    #[serde(default)]
    pub answer: String,
    /// rozmowa o tej uwadze w czacie pixtree
    #[serde(default)]
    pub chat: Vec<Turn>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    /// true = użytkownik, false = AI
    pub me: bool,
    pub text: String,
    /// nazwa modelu przy odpowiedzi AI
    #[serde(default)]
    pub model: String,
    /// propozycja, którą ta odpowiedź utworzyła
    #[serde(default)]
    pub proposal: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogLine {
    pub when: u64,
    pub who: String,
    pub text: String,
    pub error: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Access {
    PlanAndSearch,
    SearchOnly,
    Off,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config {
    pub access: Access,
    pub paused: bool,
    /// zablokowane nazwy agentów
    pub blocked: Vec<String>,
}
impl Default for Config {
    fn default() -> Self {
        Config { access: Access::PlanAndSearch, paused: false, blocked: vec![] }
    }
}

/// Zamknięta propozycja: co zdecydował użytkownik.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Closed {
    pub id: String,
    pub who: String,
    pub outcome: String,
    /// sekundy od 1970
    pub when: u64,
}
