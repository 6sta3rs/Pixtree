//! Menu z paska tytułu.
use super::items::*;
use super::*;
use crate::icons::Ic;

pub const TOP: [&str; 6] = ["Plik", "Skan", "Widok", "Plan", "Narzędzia", "Ustawienia"];
pub fn top_items(a: &App, i: usize) -> Vec<Item> {
    use Cmd::*;
    let d = a.cur();
    let has = a.trees.get(d as usize).is_some_and(|t| t.is_some());
    let plan = !a.plan.ops.is_empty();
    let job = a.disks.get(d as usize).is_some_and(|x| x.job.is_some());
    match i {
        0 => vec![
            act(Ic::Folder, "Skanuj folder…", "Ctrl+O", PickDialog(Pick::Scan)),
            on(a.disks.get(d as usize).is_some_and(|x| x.snap), act(Ic::File, "Wczytaj ostatni skan", "", LoadSnap(d))),
            on(has, act(Ic::Data, "Eksportuj do CSV…", "", PickDialog(Pick::Csv))),
            Item::Sep,
            act(Ic::Trash, "Otwórz Kosz Windows", "", RecycleBin),
            Item::Sep,
            act(Ic::Cross, "Zamknij", "Alt+F4", Quit),
        ],
        1 => vec![
            on(!job, act(Ic::Scan, "Skanuj ponownie", "F5", ScanShown(None))),
            on(!job, act(Ic::Lock, "Skan szybki (administrator)", "", ScanShown(Some(true)))),
            on(!job, act(Ic::Refresh, "Skan zwykły", "", ScanShown(Some(false)))),
            on(job, act(Ic::Cross, "Zatrzymaj skan", "Esc", StopScan(d))),
            Item::Sep,
            act(Ic::Drive, "Wybierz dyski…", "", Page(crate::state::Page::Start)),
        ],
        2 => {
            let p = a.page;
            vec![
                chk(
                    p == crate::state::Page::Tree && !a.map_full,
                    "Drzewo folderów",
                    "",
                    Page(crate::state::Page::Tree),
                ),
                chk(a.s.map_open, "Treemapa", "M", Map),
                chk(a.map_full, "Treemapa na całe okno", "F11", MapFull),
                chk(a.shown().len() > 1, "Dyski obok siebie", "Ctrl+2", Columns),
                chk(
                    p == crate::state::Page::Struct,
                    "Struktura: teraz i szkic",
                    "Ctrl+3",
                    Page(crate::state::Page::Struct),
                ),
                chk(p == crate::state::Page::Types, "Typy plików", "Ctrl+4", Page(crate::state::Page::Types)),
                chk(a.s.plan_open, "Panel planu", "", PlanPanel),
                Item::Sep,
                Item::Head("Wiersze".into()),
                chk(a.s.dense == 0, "gęste", "", Dense(0)),
                chk(a.s.dense == 1, "zwykłe", "", Dense(1)),
                chk(a.s.dense == 2, "duże", "", Dense(2)),
                Item::Sep,
                on(a.shown().len() > 1, act(Ic::Columns, "Przywróć układ paneli", "", ResetLay)),
            ]
        }
        3 => vec![
            on(plan, act(Ic::Move, "Przejrzyj plan", "Ctrl+P", Page(crate::state::Page::Review))),
            on(plan, act(Ic::Model, "Rozdziel na dyski…", "", Page(crate::state::Page::Table))),
            on(plan, act(Ic::Check, "Sprawdź plan", "", PlanCheck)),
            on(plan, act(Ic::Trash, "Usuń z przenoszonych node_modules, .next, target", "", Junk)),
            Item::Sep,
            act(Ic::Open, "Wczytaj plan…", "", PickDialog(Pick::PlanLoad)),
            on(plan, act(Ic::File, "Zapisz plan jako…", "", PickDialog(Pick::PlanSave))),
            on(plan, act(Ic::Cross, "Wyczyść plan", "", PlanClear)),
            Item::Sep,
            on(!a.undo.is_empty(), act(Ic::Undo, "Cofnij", "Ctrl+Z", Undo)),
        ],
        4 => vec![
            act(Ic::Gauge, "Testuj wydajność dysków…", "Ctrl+B", Page(crate::state::Page::Bench)),
            on(has, act(Ic::Copy, "Duplikaty", "", Page(crate::state::Page::Dups))),
            on(has, act(Ic::Data, "Największe pliki", "", Page(crate::state::Page::Types))),
            act(Ic::Undo, "Historia zmian", "Ctrl+H", Page(crate::state::Page::History)),
            act(Ic::Agent, "Agenci", "", Agents),
            Item::Sep,
            act(Ic::Refresh, "Sprawdź aktualizacje", "", CheckUpdate),
        ],
        _ => vec![],
    }
}
