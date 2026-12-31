//! Menu wiersza drzewa i pytanie o rodzaj skanu.
use super::items::*;
use super::*;
use crate::icons::Ic;
use crate::menu::Menu;
use eframe::egui::{pos2, Pos2};
use px_core::{fmt_size, ROOT};
use px_plan::Kind;

pub fn scan_menu(ds: &[u8]) -> Menu {
    let mut v = vec![Item::Head(tr!("Jak skanować?", "How to scan?").into())];
    let d = ds.first().copied().unwrap_or(0);
    if ds.len() == 1 {
        v.push(note(
            act(Ic::Lock, tr!("Szybko", "Fast"), "", Cmd::Scan(d, Some(true))),
            tr!("zgoda administratora", "needs administrator"),
        ));
        v.push(note(
            act(Ic::Scan, tr!("Zwyczajnie", "Normal"), "", Cmd::Scan(d, Some(false))),
            tr!("bez zgody, wolniej", "no permission, slower"),
        ))
    } else {
        v.push(note(
            act(Ic::Lock, tr!("Szybko", "Fast"), "", Cmd::ScanShown(Some(true))),
            tr!("zgoda administratora", "needs administrator"),
        ));
        v.push(note(
            act(Ic::Scan, tr!("Zwyczajnie", "Normal"), "", Cmd::ScanShown(Some(false))),
            tr!("bez zgody, wolniej", "no permission, slower"),
        ))
    }
    v.push(Item::Sep);
    v.push(Item::Info(
        tr!("Wybór na stałe: Ustawienia, Skanowanie", "Always use one: Settings, Scanning").into(),
        String::new(),
        DIM,
    ));
    Menu::new(pos2(190.0, 62.0), v)
}
/// Foldery, do których warto przenieść: cele z planu, potem główne foldery innych dysków.
pub(crate) fn targets(a: &App, kind: Kind) -> Vec<Item> {
    let mut v: Vec<Item> = vec![];
    let mut seen: Vec<String> = vec![];
    for o in a.plan.ops.iter().rev() {
        if let Some((p, _)) = o.dst.rsplit_once('\\') {
            let p = if p.len() == 2 { format!("{p}\\") } else { p.to_string() };
            if o.kind == Kind::Rename || seen.contains(&p) || seen.len() >= 8 {
                continue;
            }
            v.push(note(act(Ic::Folder, &tail(&p, 34), "", Cmd::PlanTo(kind, p.clone())), tr!("w planie", "in plan")));
            seen.push(p);
        }
    }
    let cur = a.cur();
    for (i, d) in a.disks.iter().enumerate() {
        if i as u8 == cur || d.gone || seen.contains(&d.d.root) {
            continue;
        }
        v.push(note(
            act(Ic::Drive, &d.title(), "", Cmd::PlanTo(kind, d.d.root.clone())),
            &trf!("wolne {}", "{} free", fmt_size(d.d.free)),
        ));
    }
    if !v.is_empty() {
        v.push(Item::Sep)
    }
    v.push(act(
        Ic::Open,
        tr!("Wybierz folder…", "Choose folder…"),
        "",
        Cmd::PickDialog(if kind == Kind::Move { Pick::Move } else { Pick::Copy }),
    ));
    v
}
/// Menu wiersza w drzewie. `map`: otwarte na treemapie.
pub fn row_menu(a: &App, k: Key, at: Pos2, map: bool) -> Menu {
    use Cmd::*;
    if k.1 == RKey::Real(ROOT) {
        return disk_menu(a, k.0, at);
    }
    let n = a.targets().len();
    let cx = a.cx();
    let real = cx.real(k);
    let virt = matches!(k.1, RKey::Virt(_));
    let here = matches!(k.1, RKey::Real(_));
    let plan =
        real.is_some_and(|(d, i)| a.ov.op_of(cx.tree(d), d, i).is_some() || a.ov.part.contains_key(&(d, i))) || virt;
    let mut v = vec![];
    if map {
        if let Some((d, i)) = real {
            v.push(note(
                act(Ic::Search, tr!("Powiększ", "Zoom in"), "", MapZoom(d, i)),
                tr!("Dwuklik", "Double-click"),
            ));
            v.push(act(Ic::Open, tr!("Pokaż w drzewie", "Show in tree"), "", Reveal(k)))
        }
    }
    if n > 1 {
        v.push(Item::Head(format!(
            "{n} {} · {}",
            trn!(n as u64, "zaznaczony", "zaznaczone", "zaznaczonych"; "selected", "selected"),
            fmt_size(a.target_sum().0)
        )));
    } else if let Some((d, i)) = real {
        if !map {
            v.push(act(if cx.tree(d).get(i).is_dir() { Ic::Open } else { Ic::File }, tr!("Otwórz", "Open"), "", Open))
        }
        if virt {
            v.push(act(
                Ic::MoveL,
                tr!("Pokaż, skąd przyjdzie", "Show where it comes from"),
                "",
                Reveal((d, RKey::Real(i))),
            ))
        } else if let Some(h) = a.ov.place.get(&(d, i)) {
            v.push(act(
                Ic::Move,
                tr!("Pokaż, dokąd trafi", "Show where it goes"),
                "",
                Reveal((a.ov.virt[h].disk, RKey::Virt(*h))),
            ))
        }
        if !map && cx.has_kids(k) {
            v.push(act(
                Ic::TriD,
                tr!("Rozwiń wszystko", "Expand all"),
                tr!("Shift+w prawo", "Shift+Right"),
                ExpandAll(k, true),
            ));
            v.push(act(
                Ic::TriR,
                tr!("Zwiń wszystko", "Collapse all"),
                tr!("Shift+w lewo", "Shift+Left"),
                ExpandAll(k, false),
            ))
        }
        v.push(act(Ic::Folder, tr!("Pokaż w Eksploratorze", "Show in Explorer"), "Ctrl+E", Explorer));
        if !map {
            v.push(act(Ic::Term, tr!("Otwórz terminal tutaj", "Open terminal here"), "Ctrl+T", Terminal))
        }
    }
    v.push(act(
        Ic::Copy,
        if n > 1 { tr!("Kopiuj ścieżki", "Copy paths") } else { tr!("Kopiuj ścieżkę", "Copy path") },
        "Ctrl+Shift+C",
        CopyPath,
    ));
    if let (false, Some((d, i)), 1) = (map, real, n) {
        v.push(act(Ic::Treemap, tr!("Pokaż w treemapie", "Show in treemap"), "M", MapZoom(d, i)))
    }
    let mine = real.is_some_and(|(d, i)| {
        let p = cx.tree(d).path(i);
        a.s.protect.iter().any(|q| px_core::norm(q) == px_core::norm(&p))
    });
    if real.is_some() && here {
        v.push(act(
            Ic::Lock,
            if mine {
                tr!("Zdejmij ochronę", "Remove protection")
            } else {
                tr!("Chroń przed usunięciem", "Protect from deletion")
            },
            "",
            Protect,
        ))
    }
    if here && n == 1 && cx.is_dir(k) {
        v.push(act(
            Ic::Agent,
            tr!("Zapytaj AI o ten folder…", "Ask AI about this folder…"),
            "Ctrl+J",
            Ai(crate::commands::AiCmd::Chat(Some(cx.path(k)))),
        ))
    }
    v.push(Item::Sep);
    v.push(Item::Head(if virt { "Plan" } else { tr!("Dodaj do planu", "Add to plan") }.into()));
    v.push(with(act(Ic::Move, tr!("Przenieś do", "Move to"), "F6", PickDialog(Pick::Move)), targets(a, Kind::Move)));
    if !virt {
        v.push(with(act(Ic::Copy, tr!("Kopiuj do", "Copy to"), "", PickDialog(Pick::Copy)), targets(a, Kind::Copy)))
    }
    if n == 1 {
        v.push(act(Ic::Edit, tr!("Zmień nazwę", "Rename"), "F2", Rename))
    }
    if cx.is_dir(k) && n == 1 {
        v.push(act(Ic::Plus, tr!("Nowy folder w środku", "New folder inside"), "Ctrl+N", NewDir(Some(k))))
    }
    if here {
        v.push(act(Ic::Cross, tr!("Usuń w planie", "Delete in plan"), "P", PlanDel))
    }
    if here && n == 1 {
        v.push(act(Ic::Flag, tr!("Uwaga dla agenta…", "Note for the agent…"), "", NoteEdit))
    }
    if plan {
        v.push(act(Ic::Undo, tr!("Wycofaj z planu", "Remove from plan"), "", PlanRemove))
    }
    if here && real.is_some() {
        v.push(Item::Sep);
        v.push(Item::Head(tr!("Od razu", "Right away").into()));
        let pxt = real.is_some_and(|(d, i)| !cx.is_dir(k) && cx.tree(d).name(i).to_lowercase().ends_with(px_plan::EXT));
        v.push(if n == 1 && pxt {
            act(Ic::Archive, tr!("Wypakuj tutaj", "Extract here"), "", Archive(true))
        } else {
            act(Ic::Archive, tr!("Kompresuj", "Compress"), "", Archive(false))
        });
        v.push(act(Ic::Trash, tr!("Do Kosza", "Move to Recycle Bin"), "Del", Recycle));
        v.push(forever());
        if n == 1 {
            v.push(Item::Sep);
            v.push(act(Ic::File, tr!("Właściwości", "Properties"), "Alt+Enter", Props))
        }
    }
    Menu::new(at, v)
}
