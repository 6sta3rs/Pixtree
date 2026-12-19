//! Polecenia skanowania.
use crate::commands::*;
use std::sync::atomic::Ordering::Relaxed;

impl App {
    pub(crate) fn rescan(&mut self, d: u8) {
        if !self.working() {
            self.refresh(d, false)
        }
    }
    pub(crate) fn rescan_current(&mut self) {
        if !self.working() && !self.shown().is_empty() {
            self.refresh(self.cur(), false)
        }
    }
    pub(crate) fn scan_shown(&mut self, f: Option<bool>) {
        let v = if self.page == Page::Start { self.start_list() } else { vec![self.cur()] };
        if !v.is_empty() {
            self.scan_cmd(v, f)
        }
    }
    pub(crate) fn stop_scan(&mut self, d: u8) {
        if let Some(j) = &self.disks[d as usize].job {
            j.p.cancel.store(true, Relaxed)
        }
    }
    pub(crate) fn open_snapshot(&mut self, d: u8) {
        self.show(d);
        self.page = Page::Tree;
        self.load_snap(d)
    }
}
