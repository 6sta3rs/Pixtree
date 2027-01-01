//! Polecenia: każde kliknięcie i skrót kończy się jednym `Cmd`, który `run` kieruje dalej.
mod agents;
mod ai;
mod archive;
mod delete;
mod editing;
mod files;
mod fix;
mod layout;
mod navigation;
mod plan;
mod plans;
mod scanning;
mod tools;
mod treemap;
mod updates;

#[cfg(test)]
mod drop_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod undo_tests;

use crate::planning::*;
use crate::{model::*, state::*, work::*};
pub use ai::AiCmd;
use eframe::egui;
pub(crate) use fix::taken;
pub use fix::Fix;
pub use plans::PlanCmd;
use px_core::Id;
use px_plan::Kind;

#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Page(Page),
    /// zakładka ustawień
    Settings(u8),
    Back,
    Scan(u8, Option<bool>),
    ScanShown(Option<bool>),
    StopScan(u8),
    PickDialog(Pick),
    LoadSnap(u8),
    Quit,
    Refresh,
    Toggle(u8),
    Only(u8),
    Columns,
    SwapLay(u8, u8, u8),
    ResetLay,
    Open,
    Explorer,
    Terminal,
    CopyPath,
    Props,
    Protect,
    Recycle,
    Forever,
    /// pakuje zaznaczone (false) albo wypakowuje archiwum (true)
    Archive(bool),
    ExplorerPath(String),
    RecycleBin,
    PlanTo(Kind, String),
    PlanDel,
    PlanRemove,
    Rename,
    NoteEdit,
    NewDir(Option<Key>),
    Undo,
    PlanClear,
    PlanCheck,
    Junk,
    Execute,
    /// odwołuje start, który czeka na koniec innej pracy
    NoWait,
    /// naprawy razem, jako jedna zmiana planu
    Fix(Vec<Fix>),
    SkipFailed,
    HistUndo(u64),
    Map,
    MapFull,
    MapZoom(u8, Id),
    MapUp,
    Reveal(Key),
    /// rozwiń (true) albo zwiń (false) folder z całą zawartością
    ExpandAll(Key, bool),
    /// wycofuje z planu operacje na tych ścieżkach
    DropOps(Vec<String>),
    Dense(u8),
    PlanPanel,
    Plans(PlanCmd),
    Ai(AiCmd),
    Agents,
    Bench(Vec<String>, bool),
    BenchStop,
    Search(String),
    SelectHits,
    ClearSel,
    Accept(String, Vec<usize>),
    Reject(String),
    Block(String),
    PauseAgents,
    DupScan,
    DupSelect,
    DragTo(Vec<Key>, Key),
    SetDisk(usize, String),
    Updates,
    CheckUpdate,
    InstallUpdate,
    Restart,
}

impl App {
    pub fn run(&mut self, c: Cmd) {
        self.sure = None;
        match c {
            Cmd::Page(p) => self.go_to(p),
            Cmd::Settings(tab) => {
                self.settings_tab = tab;
                self.go_to(Page::Settings)
            }
            Cmd::Back => self.go_back(),
            Cmd::Scan(d, None) => self.rescan(d),
            Cmd::Scan(d, f) => self.scan_cmd(vec![d], f),
            Cmd::ScanShown(None) if self.page != Page::Start => self.rescan_current(),
            Cmd::ScanShown(f) => self.scan_shown(f),
            Cmd::StopScan(d) => self.stop_scan(d),
            Cmd::PickDialog(k) => self.pick_dialog(k),
            Cmd::LoadSnap(d) => self.open_snapshot(d),
            Cmd::Quit => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::Refresh => self.refresh_drives(),
            Cmd::Updates => self.show_updates(),
            Cmd::CheckUpdate => self.check_update_now(),
            Cmd::InstallUpdate => self.install_update(),
            Cmd::Restart => self.restart(),
            Cmd::Toggle(d) => self.toggle_disk(d),
            Cmd::Only(d) => self.only_disk(d),
            Cmd::Columns => self.toggle_columns(),
            Cmd::SwapLay(a, b, side) => self.swap_panes(a, b, side),
            Cmd::ResetLay => self.reset_layout(),
            Cmd::Open => self.open_targets(),
            Cmd::Explorer => self.explorer(),
            Cmd::ExplorerPath(p) => self.later(tr!("Eksplorator", "Explorer"), move || px_plan::show_in_explorer(&p)),
            Cmd::RecycleBin => self.err(tr!("Kosz", "Recycle Bin"), px_plan::open_recycle_bin()),
            Cmd::Terminal => self.terminal(),
            Cmd::CopyPath => self.copy_paths(),
            Cmd::Props => self.properties(),
            Cmd::Protect => self.toggle_protect(),
            Cmd::Recycle | Cmd::Forever => self.delete_now(c == Cmd::Forever),
            Cmd::Archive(extract) => self.archive(extract),
            Cmd::PlanTo(k, dir) => self.plan_targets(k, dir),
            Cmd::DragTo(keys, to) => self.drag_to(keys, to),
            Cmd::SetDisk(i, root) => self.set_disk(i, root),
            Cmd::PlanDel => self.plan_delete(),
            Cmd::PlanRemove => self.plan_remove(),
            Cmd::NoteEdit => self.start_note(),
            Cmd::Rename => self.start_rename(),
            Cmd::NewDir(at) => self.new_dir(at),
            Cmd::Undo => self.undo_last(),
            Cmd::HistUndo(id) => self.undo_entry(id),
            Cmd::PlanClear => self.plan_clear(),
            Cmd::PlanCheck => self.plan_check(),
            Cmd::Junk => self.junk(),
            Cmd::Execute => {
                if self.may_start() {
                    self.execute()
                }
            }
            Cmd::NoWait => self.waiting = None,
            Cmd::Fix(v) => self.fix(v),
            Cmd::SkipFailed => self.skip_failed(),
            Cmd::Map => self.toggle_map(),
            Cmd::MapFull => self.toggle_full_map(),
            Cmd::MapZoom(d, i) => self.zoom_map(d, i),
            Cmd::MapUp => self.map_up(),
            Cmd::Reveal(k) => self.reveal_key(k),
            Cmd::ExpandAll(k, open) => self.expand_all(k, open),
            Cmd::DropOps(v) => self.drop_ops(v),
            Cmd::Dense(n) => self.set_density(n),
            Cmd::PlanPanel => self.toggle_plan_panel(),
            Cmd::Plans(c) => self.plans(c),
            Cmd::Ai(c) => self.ai_cmd(c),
            Cmd::Agents => self.toggle_agents(),
            Cmd::Bench(r, q) => self.bench_disks(r, q),
            Cmd::BenchStop => self.stop_bench(),
            Cmd::Search(q) => self.search_for(q),
            Cmd::SelectHits => self.select_hits(),
            Cmd::ClearSel => self.clear_selection(),
            Cmd::Accept(id, pick) => self.accept_proposal(id, pick),
            Cmd::Reject(id) => self.reject_proposal(id),
            Cmd::Block(who) => self.block_agent(who),
            Cmd::PauseAgents => self.pause_agents(),
            Cmd::DupScan => self.scan_duplicates(),
            Cmd::DupSelect => self.select_duplicates(),
        }
    }
}
