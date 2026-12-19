//! Budowanie pozycji menu.
use super::*;
use crate::icons::Ic;

pub fn act(ic: Ic, label: &str, key: &'static str, cmd: Cmd) -> Item {
    Item::Act(Act {
        ic: Some(ic),
        label: label.into(),
        key,
        cmd,
        sub: vec![],
        danger: false,
        off: false,
        check: None,
        note: String::new(),
    })
}
pub(crate) fn on(ok: bool, i: Item) -> Item {
    if let Item::Act(a) = i {
        Item::Act(Act { off: !ok, ..a })
    } else {
        i
    }
}
pub(crate) fn chk(c: bool, label: &str, key: &'static str, cmd: Cmd) -> Item {
    Item::Act(Act {
        ic: None,
        label: label.into(),
        key,
        cmd,
        sub: vec![],
        danger: false,
        off: false,
        check: Some(c),
        note: String::new(),
    })
}
pub(crate) fn with(i: Item, sub: Vec<Item>) -> Item {
    if let Item::Act(a) = i {
        Item::Act(Act { sub, ..a })
    } else {
        i
    }
}
pub(crate) fn note(i: Item, n: &str) -> Item {
    if let Item::Act(a) = i {
        Item::Act(Act { note: n.into(), key: "", ..a })
    } else {
        i
    }
}
pub(crate) fn forever() -> Item {
    Item::Act(Act {
        ic: Some(Ic::Trash),
        label: tr!("Usuń na stałe…", "Delete permanently…").into(),
        key: "Shift+Del",
        cmd: Cmd::Forever,
        sub: vec![],
        danger: true,
        off: false,
        check: None,
        note: String::new(),
    })
}
