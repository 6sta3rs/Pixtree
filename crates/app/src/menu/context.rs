//! Menu wiersza drzewa i pytanie o rodzaj skanu.
use super::items::*;
use super::*;
use crate::icons::Ic;
use crate::menu::Menu;
use eframe::egui::{pos2, Pos2};
use px_core::{fmt_size, plural, ROOT};
use px_plan::Kind;

pub fn scan_menu(ds: &[u8]) -> Menu {
    let mut v = vec![Item::Head("Jak skanować?".into())];
    let d = ds.first().copied().unwrap_or(0);
    if ds.len() == 1 {
        v.push(note(act(Ic::Lock, "Szybko", "", Cmd::Scan(d, Some(true))), "zgoda administratora"));
        v.push(note(act(Ic::Scan, "Zwyczajnie", "", Cmd::Scan(d, Some(false))), "bez zgody, wolniej"))
    } else {
        v.push(note(act(Ic::Lock, "Szybko", "", Cmd::ScanShown(Some(true))), "zgoda administratora"));
        v.push(note(act(Ic::Scan, "Zwyczajnie", "", Cmd::ScanShown(Some(false))), "bez zgody, wolniej"))
    }
    v.push(Item::Sep);
    v.push(Item::Info("Wybór na stałe: Ustawienia, Skanowanie".into(), String::new(), DIM));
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
            v.push(note(act(Ic::Folder, &tail(&p, 34), "", Cmd::PlanTo(kind, p.clone())), "w planie"));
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
            &format!("wolne {}", fmt_size(d.d.free)),
        ));
    }
    if !v.is_empty() {
        v.push(Item::Sep)
    }
    v.push(act(
        Ic::Open,
        "Wybierz folder…",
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
            v.push(note(act(Ic::Search, "Powiększ", "", MapZoom(d, i)), "Dwuklik"));
            v.push(act(Ic::Open, "Pokaż w drzewie", "", Reveal(k)))
        }
    }
    if n > 1 {
        v.push(Item::Head(format!(
            "{n} {} · {}",
            plural(n as u64, "zaznaczony", "zaznaczone", "zaznaczonych"),
            fmt_size(a.target_sum().0)
        )));
    } else if let Some((d, i)) = real {
        if !map {
            v.push(act(if cx.tree(d).get(i).is_dir() { Ic::Open } else { Ic::File }, "Otwórz", "", Open))
        }
        if virt {
            v.push(act(Ic::MoveL, "Pokaż, skąd przyjdzie", "", Reveal((d, RKey::Real(i)))))
        } else if let Some(h) = a.ov.place.get(&(d, i)) {
            v.push(act(Ic::Move, "Pokaż, dokąd trafi", "", Reveal((a.ov.virt[h].disk, RKey::Virt(*h)))))
        }
        v.push(act(Ic::Folder, "Pokaż w Eksploratorze", "Ctrl+E", Explorer));
        if !map {
            v.push(act(Ic::Term, "Otwórz terminal tutaj", "Ctrl+T", Terminal))
        }
    }
    v.push(act(Ic::Copy, if n > 1 { "Kopiuj ścieżki" } else { "Kopiuj ścieżkę" }, "Ctrl+Shift+C", CopyPath));
    if let (false, Some((d, i)), 1) = (map, real, n) {
        v.push(act(Ic::Treemap, "Pokaż w treemapie", "M", MapZoom(d, i)))
    }
    let mine = real.is_some_and(|(d, i)| {
        let p = cx.tree(d).path(i);
        a.s.protect.iter().any(|q| px_core::norm(q) == px_core::norm(&p))
    });
    if real.is_some() && here {
        v.push(act(Ic::Lock, if mine { "Zdejmij ochronę" } else { "Chroń przed usunięciem" }, "", Protect))
    }
    v.push(Item::Sep);
    v.push(Item::Head(if virt { "Plan" } else { "Dodaj do planu" }.into()));
    v.push(with(act(Ic::Move, "Przenieś do", "F6", PickDialog(Pick::Move)), targets(a, Kind::Move)));
    if !virt {
        v.push(with(act(Ic::Copy, "Kopiuj do", "", PickDialog(Pick::Copy)), targets(a, Kind::Copy)))
    }
    if n == 1 {
        v.push(act(Ic::Edit, "Zmień nazwę", "F2", Rename))
    }
    if cx.is_dir(k) && n == 1 {
        v.push(act(Ic::Plus, "Nowy folder w środku", "Ctrl+N", NewDir(Some(k))))
    }
    if here {
        v.push(act(Ic::Cross, "Usuń w planie", "P", PlanDel))
    }
    if plan {
        v.push(act(Ic::Undo, "Wycofaj z planu", "", PlanRemove))
    }
    if here && real.is_some() {
        v.push(Item::Sep);
        v.push(Item::Head("Od razu".into()));
        v.push(act(Ic::Trash, "Do Kosza", "Del", Recycle));
        v.push(forever());
        if n == 1 {
            v.push(Item::Sep);
            v.push(act(Ic::File, "Właściwości", "Alt+Enter", Props))
        }
    }
    Menu::new(at, v)
}
