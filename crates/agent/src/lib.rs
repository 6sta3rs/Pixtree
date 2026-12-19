//! Współpraca z agentami: propozycje zmian, dziennik i poziom dostępu (pliki w px_core::data_dir()).
use px_plan::Op;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item { pub op: Op, pub size: u64, /// krótkie uzasadnienie agenta
    pub why: String }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proposal { pub id: String, pub who: String, pub reason: String, /// sekundy od 1970
    pub when: u64, pub items: Vec<Item> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LogLine { pub when: u64, pub who: String, pub text: String, pub error: bool }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Access { PlanAndSearch, SearchOnly, Off }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Config { pub access: Access, pub paused: bool, /// zablokowane nazwy agentów
    pub blocked: Vec<String> }
impl Default for Config { fn default() -> Self { Config { access: Access::PlanAndSearch, paused: false, blocked: vec![] } } }

pub fn config() -> Config { Config::default() }
pub fn set_config(_c: &Config) -> Result<(), String> { Ok(()) }
/// Oczekujące propozycje, najstarsza pierwsza. Tanie: okno pyta co sekundę.
pub fn proposals() -> Vec<Proposal> { vec![] }
pub fn submit(_p: &Proposal) -> Result<(), String> { Ok(()) }
/// Użytkownik przyjął albo odrzucił; `outcome` trafia do dziennika i do agenta przy następnym pytaniu.
pub fn close(_id: &str, _outcome: &str) {}
pub fn log_tail(_n: usize) -> Vec<LogLine> { vec![] }
