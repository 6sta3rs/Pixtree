//! Które dyski widać i jak leżą panele.
use crate::commands::*;
use crate::panes::Lay;
use px_core::ROOT;

impl App {
    pub(crate) fn toggle_disk(&mut self, d: u8) {
        if self.shown().contains(&d) {
            self.hide(d)
        } else {
            self.show(d);
            self.page = Page::Tree;
            self.need(d)
        }
        self.search_again()
    }
    pub(crate) fn only_disk(&mut self, d: u8) {
        if self.solo.is_some_and(|s| s != d) {
            self.solo = None
        }
        if !self.shown().contains(&d) {
            self.lay = Some(Lay::Leaf(d));
            self.view(d).open.insert((d, RKey::Real(ROOT)));
            self.need(d);
            self.search_again()
        }
        self.focus = d;
        if self.page == Page::Start {
            self.page = Page::Tree
        }
    }
    pub(crate) fn toggle_columns(&mut self) {
        self.page = Page::Tree;
        if self.shown().len() > 1 {
            let f = self.cur();
            self.lay = Some(Lay::Leaf(f));
            self.focus = f
        } else {
            let next = self
                .ov
                .targets
                .iter()
                .copied()
                .chain(
                    (0..self.disks.len() as u8)
                        .filter(|&d| self.trees[d as usize].is_some() || self.disks[d as usize].snap),
                )
                .find(|d| !self.shown().contains(d))
                .or_else(|| {
                    (0..self.disks.len() as u8).find(|d| !self.shown().contains(d) && !self.disks[*d as usize].gone)
                });
            match next {
                Some(d) => {
                    let f = self.focus;
                    self.show(d);
                    self.need(d);
                    self.search_again();
                    self.focus = f
                }
                None => self.note(
                    tr!("Nie ma drugiego dysku", "There is no second drive"),
                    tr!("Dodaj folder przez listę dysków.", "Add a folder from the drive list."),
                    false,
                ),
            }
        }
    }
    pub(crate) fn swap_panes(&mut self, a: u8, b: u8, side: u8) {
        if let Some(l) = self.lay.take() {
            self.lay = Some(l.drop_on(a, b, side))
        }
    }
    pub(crate) fn reset_layout(&mut self) {
        let v = self.shown();
        self.lay = None;
        for d in v {
            self.show(d)
        }
    }
}
