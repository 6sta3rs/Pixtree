//! Menu z paska tytułu.
use super::items::*;
use super::*;
use crate::icons::Ic;

pub fn top_names() -> [&'static str; 6] {
    [
        tr!("Plik", "File"),
        tr!("Skan", "Scan"),
        tr!("Widok", "View"),
        "Plan",
        tr!("Narzędzia", "Tools"),
        tr!("Ustawienia", "Settings"),
    ]
}
pub fn top_items(a: &App, i: usize) -> Vec<Item> {
    use Cmd::*;
    let d = a.cur();
    let has = a.trees.get(d as usize).is_some_and(|t| t.is_some());
    let plan = !a.plan.ops.is_empty();
    let job = a.disks.get(d as usize).is_some_and(|x| x.job.is_some());
    match i {
        0 => vec![
            act(Ic::Folder, tr!("Skanuj folder…", "Scan folder…"), "Ctrl+O", PickDialog(Pick::Scan)),
            on(
                a.disks.get(d as usize).is_some_and(|x| x.snap),
                act(Ic::File, tr!("Wczytaj ostatni skan", "Load last scan"), "", LoadSnap(d)),
            ),
            on(has, act(Ic::Data, tr!("Eksportuj do CSV…", "Export to CSV…"), "", PickDialog(Pick::Csv))),
            Item::Sep,
            act(Ic::Trash, tr!("Otwórz Kosz Windows", "Open Windows Recycle Bin"), "", RecycleBin),
            Item::Sep,
            act(Ic::Cross, tr!("Zamknij", "Exit"), "Alt+F4", Quit),
        ],
        1 => vec![
            on(!job, act(Ic::Scan, tr!("Skanuj ponownie", "Rescan"), "F5", ScanShown(None))),
            on(
                !job,
                act(
                    Ic::Lock,
                    tr!("Skan szybki (administrator)", "Fast scan (administrator)"),
                    "",
                    ScanShown(Some(true)),
                ),
            ),
            on(!job, act(Ic::Refresh, tr!("Skan zwykły", "Normal scan"), "", ScanShown(Some(false)))),
            on(job, act(Ic::Cross, tr!("Zatrzymaj skan", "Stop scan"), "Esc", StopScan(d))),
            Item::Sep,
            act(Ic::Drive, tr!("Wybierz dyski…", "Choose drives…"), "", Page(crate::state::Page::Start)),
        ],
        2 => {
            let p = a.page;
            vec![
                chk(
                    p == crate::state::Page::Tree && !a.map_full,
                    tr!("Drzewo folderów", "Folder tree"),
                    "",
                    Page(crate::state::Page::Tree),
                ),
                chk(a.s.map_open, tr!("Treemapa", "Treemap"), "M", Map),
                chk(a.map_full, tr!("Treemapa na całe okno", "Full-window treemap"), "F11", MapFull),
                chk(a.shown().len() > 1, tr!("Dyski obok siebie", "Drives side by side"), "Ctrl+2", Columns),
                chk(
                    p == crate::state::Page::Struct,
                    tr!("Struktura: teraz i szkic", "Structure: now and draft"),
                    "Ctrl+3",
                    Page(crate::state::Page::Struct),
                ),
                chk(
                    p == crate::state::Page::Types,
                    tr!("Typy plików", "File types"),
                    "Ctrl+4",
                    Page(crate::state::Page::Types),
                ),
                chk(a.s.plan_open, tr!("Panel planu", "Plan panel"), "", PlanPanel),
                Item::Sep,
                Item::Head(tr!("Wiersze", "Rows").into()),
                chk(a.s.dense == 0, tr!("gęste", "compact"), "", Dense(0)),
                chk(a.s.dense == 1, tr!("zwykłe", "normal"), "", Dense(1)),
                chk(a.s.dense == 2, tr!("duże", "large"), "", Dense(2)),
                Item::Sep,
                on(
                    a.shown().len() > 1,
                    act(Ic::Columns, tr!("Przywróć układ paneli", "Reset pane layout"), "", ResetLay),
                ),
            ]
        }
        3 => vec![
            on(plan, act(Ic::Move, tr!("Przejrzyj plan", "Review plan"), "Ctrl+P", Page(crate::state::Page::Review))),
            on(
                plan,
                act(Ic::Model, tr!("Rozdziel na dyski…", "Split across drives…"), "", Page(crate::state::Page::Table)),
            ),
            on(plan, act(Ic::Check, tr!("Sprawdź plan", "Check plan"), "", PlanCheck)),
            on(
                plan,
                act(
                    Ic::Trash,
                    tr!(
                        "Usuń z przenoszonych node_modules, .next, target",
                        "Remove node_modules, .next, target from moves"
                    ),
                    "",
                    Junk,
                ),
            ),
            Item::Sep,
            act(Ic::Open, tr!("Wczytaj plan…", "Load plan…"), "", PickDialog(Pick::PlanLoad)),
            on(plan, act(Ic::File, tr!("Zapisz plan jako…", "Save plan as…"), "", PickDialog(Pick::PlanSave))),
            on(plan, act(Ic::Cross, tr!("Wyczyść plan", "Clear plan"), "", PlanClear)),
            Item::Sep,
            on(!a.undo.is_empty(), act(Ic::Undo, tr!("Cofnij", "Undo"), "Ctrl+Z", Undo)),
        ],
        4 => vec![
            act(
                Ic::Gauge,
                tr!("Testuj wydajność dysków…", "Test drive speed…"),
                "Ctrl+B",
                Page(crate::state::Page::Bench),
            ),
            on(has, act(Ic::Copy, tr!("Duplikaty", "Duplicates"), "", Page(crate::state::Page::Dups))),
            on(has, act(Ic::Data, tr!("Największe pliki", "Largest files"), "", Page(crate::state::Page::Types))),
            act(Ic::Undo, tr!("Historia zmian", "Change history"), "Ctrl+H", Page(crate::state::Page::History)),
            act(Ic::Agent, tr!("Agenci", "Agents"), "", Agents),
            Item::Sep,
            act(Ic::Refresh, tr!("Sprawdź aktualizacje", "Check for updates"), "", CheckUpdate),
        ],
        _ => vec![],
    }
}
