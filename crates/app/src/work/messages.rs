//! Wiadomości z wątków w tle i komu je przekazać.
use crate::planning::problems::Card;
use crate::system::update;
use crate::{state::*, work::*};
use eframe::egui;
use px_core::{Id, Tree};
use px_plan::Plan;
use px_scan::Drive;
use px_tools::{BenchResult, DupProgress, TypeRow};
use std::sync::Arc;

pub enum Msg {
    Drives(Vec<Drive>),
    Scan(String, bool, Result<Arc<Tree>, String>),
    Hits(u64, Result<Hits, String>),
    Types(u64, Vec<TypeRow>, Vec<Id>),
    Dups(Arc<DupProgress>, Vec<Vec<Id>>),
    /// (wersja drzew, węzły, ścieżki, na stałe, wynik)
    Deleted(u64, Vec<(u8, Id)>, Vec<String>, bool, px_plan::Removed),
    NeedFull(String, bool),
    Exec(Plan, px_plan::Report, Vec<(u8, Arc<Tree>)>, Vec<Card>),
    Bench(String, Result<BenchResult, String>),
    Picked(Pick, std::path::PathBuf),
    Note(String, bool),
    Undone(u64, u64, Vec<(u8, Id)>, Result<String, String>),
    Admin(Result<(), String>),
    Issues(u64, Vec<px_plan::Issue>, Vec<Card>, px_plan::Ties),
    /// (numer liczenia, rozmiary i ścieżki)
    Sizes(u64, Vec<((u64, u64), String)>),
    /// (sprawdzenie ciche, przy starcie; wynik)
    Update(bool, Result<Option<update::Release>, String>),
    Installed(u32, Result<(), String>),
    Ai(px_agent::ai::Status),
    /// (uwaga, nazwa modelu, odpowiedź)
    Chat(String, String, Result<String, String>),
    KeyTest(Result<usize, String>),
}

impl App {
    pub(crate) fn on_msg(&mut self, m: Msg) {
        match m {
            Msg::Drives(v) => self.got_drives(v),
            Msg::Ai(s) => {
                self.ai = Some(s);
                self.ai_checking = false
            }
            Msg::Chat(id, model, r) => self.got_chat(id, model, r),
            Msg::KeyTest(r) => {
                if let Some(k) = &mut self.key_dlg {
                    k.test = Some(r);
                    k.busy = false
                }
            }
            Msg::NeedFull(root, auto) => self.got_need_full(root, auto),
            Msg::Scan(root, new, r) => self.got_scan(root, new, r),
            Msg::Hits(seq, r) => self.got_hits(seq, r),
            Msg::Types(rev, t, l) => self.got_types(rev, t, l),
            Msg::Dups(p, v) => self.got_dups(p, v),
            Msg::Deleted(epoch, ids, paths, forever, rm) => self.got_deleted(epoch, ids, paths, forever, rm),
            Msg::Exec(left, rep, trees, cards) => {
                self.got_exec(left, rep, trees);
                if let Some(e) = &mut self.exec {
                    e.cards = cards
                }
            }
            Msg::Bench(root, r) => self.got_bench(root, r),
            Msg::Picked(k, p) => self.got_picked(k, p),
            Msg::Note(t, e) => self.note(&t, "", e),
            Msg::Update(quiet, r) => self.got_update(quiet, r),
            Msg::Installed(n, r) => self.got_installed(n, r),
            Msg::Undone(epoch, id, ids, r) => self.got_undone(epoch, id, ids, r),
            Msg::Issues(rev, v, cards, ties) => {
                if rev == self.trev {
                    (self.issues, self.cards, self.ties, self.checking) = (v, cards, ties, false)
                }
            }
            Msg::Sizes(n, v) => self.got_sizes(n, v),
            Msg::Admin(r) => match r {
                Ok(()) => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Err(e) => self.note(
                    tr!("Szybki skan wymaga zgody administratora", "Fast scan needs administrator permission"),
                    &trf!("{e} Możesz użyć zwykłego skanu.", "{e} You can use a normal scan."),
                    true,
                ),
            },
        }
    }
}
