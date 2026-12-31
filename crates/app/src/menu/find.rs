//! Funkcje programu w polu szukania: te same, co w menu i na zakładkach ustawień.
use super::*;
use crate::pages::tabs;
use crate::state::Page;

/// Najwięcej tyle funkcji mieści pasek trafień.
const MAX: usize = 3;

/// Małe litery bez polskich znaków, żeby „usun” znajdowało „Usuń”.
fn fold(s: &str) -> String {
    let plain = |c| match c {
        'ą' => 'a',
        'ć' => 'c',
        'ę' => 'e',
        'ł' => 'l',
        'ń' => 'n',
        'ó' => 'o',
        'ś' => 's',
        'ź' | 'ż' => 'z',
        c => c,
    };
    s.to_lowercase().chars().map(plain).collect()
}
/// Słowa, których nie ma w nazwie funkcji, a których ktoś może szukać.
fn also(c: &Cmd) -> &'static str {
    match c {
        Cmd::Page(Page::Dups) => " kopie copies",
        Cmd::Page(Page::Bench) => " predkosc szybkosc speed",
        Cmd::Page(Page::History) => " cofnij undo",
        Cmd::Settings(4) => " usun delete",
        _ => "",
    }
}
/// Funkcje, w których każde wpisane słowo zaczyna jakieś słowo nazwy.
pub(crate) fn find(a: &App, q: &str) -> Vec<Act> {
    let q = fold(q.trim());
    // wzorce plików (*.mkv, node_modules) nie są pytaniem o funkcję
    if q.chars().count() < 2 || !q.chars().all(|c| c.is_alphanumeric() || c == ' ') {
        return vec![];
    }
    let menus = (0..=4).flat_map(|i| top_items(a, i));
    let tabs = tabs()
        .into_iter()
        .enumerate()
        .map(|(i, (ic, n))| act(ic, &trf!("Ustawienia: {n}", "Settings: {n}"), "", Cmd::Settings(i as u8)));
    let fits = |x: &Act| {
        let name = fold(&x.label) + also(&x.cmd);
        let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).collect();
        q.split_whitespace().all(|q| words.iter().any(|w| w.starts_with(q)))
    };
    let all = menus.chain(tabs).filter_map(|i| match i {
        // „Usuń z przenoszonych node_modules…” nie mieści się w pasku, zostaje w menu
        Item::Act(x) if !x.off && x.cmd != Cmd::Junk => Some(x),
        _ => None,
    });
    all.filter(fits).take(MAX).collect()
}
/// Co wolno zacząć Enterem: tylko to, co coś pokazuje. Reszta (czyszczenie planu, cofanie, zamykanie) czeka na klik.
pub(crate) fn by_enter(c: &Cmd) -> bool {
    use Cmd::*;
    matches!(
        c,
        Page(_)
            | Settings(_)
            | PickDialog(_)
            | Map
            | MapFull
            | Columns
            | PlanPanel
            | PlanCheck
            | Dense(_)
            | Agents
            | ResetLay
            | CheckUpdate
            | ScanShown(_)
            | LoadSnap(_)
            | RecycleBin
    )
}
