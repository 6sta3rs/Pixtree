//! Polecenia treemapy.
use crate::commands::*;
use px_core::Id;

impl App {
    pub(crate) fn toggle_map(&mut self) {
        self.s.map_open = !self.s.map_open;
        self.map_full = false;
        self.page = Page::Tree
    }
    pub(crate) fn toggle_full_map(&mut self) {
        (self.s.map_open, self.map_full, self.page) = (true, !self.map_full || !self.s.map_open, Page::Tree)
    }
    pub(crate) fn zoom_map(&mut self, d: u8, i: Id) {
        let Some(x) = self.trees.get(d as usize) else { return };
        if x.is_none() {
            self.need(d);
            return self.note(tr!("Najpierw przeskanuj ten dysk", "Scan this drive first"), "", true);
        }
        let i = {
            let t = self.cx().tree(d);
            if t.get(i).is_dir() {
                i
            } else {
                t.get(i).parent
            }
        };
        self.disks[d as usize].map.root = i;
        self.s.map_open = true;
        self.page = Page::Tree
    }
    pub(crate) fn map_up(&mut self) {
        let d = self.cur() as usize;
        if let Some(Some(t)) = self.trees.get(d) {
            let r = self.disks[d].map.root;
            self.disks[d].map.root = t.get(r).parent
        }
    }
}
