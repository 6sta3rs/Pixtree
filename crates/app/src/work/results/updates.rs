//! Wyniki sprawdzania i instalowania aktualizacji.
use crate::system::update;
use crate::{state::*, work::*};
use std::time::Instant;

impl App {
    pub(crate) fn got_update(&mut self, quiet: bool, r: Result<Option<update::Release>, String>) {
        self.upd = match r {
            Ok(Some(n)) => {
                if quiet && self.toast.is_none() {
                    self.toast = Some(Toast {
                        title: trf!("Jest nowa wersja {}", "Version {} is available", update::version(n.build)),
                        text: String::new(),
                        btn: Some((tr!("Zobacz", "View").into(), Cmd::Updates)),
                        until: Instant::now() + std::time::Duration::from_secs(15),
                        err: false,
                    })
                }
                update::State::Found(n)
            }
            Ok(None) => update::State::Latest,
            // bez sieci przy starcie nie ma o czym mówić
            Err(e) => {
                if quiet {
                    update::State::Idle
                } else {
                    update::State::Failed(e)
                }
            }
        }
    }
    pub(crate) fn got_installed(&mut self, n: u32, r: Result<(), String>) {
        self.upd = match r {
            Ok(()) => update::State::Ready(n),
            Err(e) => update::State::Failed(e),
        }
    }
}
