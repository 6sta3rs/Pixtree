//! Skanowanie: pełne, z dziennika zmian i z zapisanego pliku.
use crate::{state::*, work::*};
use px_scan::{Mode, Progress};
use std::sync::{atomic::Ordering::Relaxed, Arc};
use std::time::Instant;

impl App {
    pub fn start_scan(&mut self, d: u8, fast: bool) {
        let mode = if fast && self.disks[d as usize].d.root.len() <= 3 { Mode::Fast } else { Mode::Normal };
        let x = &mut self.disks[d as usize];
        if x.job.is_some() {
            return;
        }
        let p = Arc::new(Progress::default());
        (x.job, x.err) = (Some(Job { p: p.clone(), mode, start: Instant::now(), load: false, gone: vec![] }), None);
        let (root, tx, ctx) = (x.d.root.clone(), self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = px_scan::scan(&root, mode, &p).or_else(|e| {
                if mode == Mode::Fast && !p.cancel.load(Relaxed) {
                    let _ = tx.send(Msg::Note(
                        trf!(
                            "Szybki skan się nie udał, robię zwykły. {e}",
                            "Fast scan failed, doing a normal one. {e}"
                        ),
                        true,
                    ));
                    px_scan::scan(&root, Mode::Normal, &p)
                } else {
                    Err(e)
                }
            });
            let r = r.map(Arc::new);
            let keep = r.as_ref().ok().cloned();
            let _ = tx.send(Msg::Scan(root.clone(), true, r));
            ctx.request_repaint();
            if let Some(t) = keep {
                if let Err(e) = t.save(&px_core::store::snapshot_path(&root)) {
                    let _ = tx.send(Msg::Note(trf!("Nie zapisałem skanu: {e}", "Could not save the scan: {e}"), true));
                }
            }
        });
    }
    /// Tylko zmiany z dziennika NTFS (poniżej sekundy). Gdy się nie da: pełny skan, a w trybie `auto` sam znacznik "nieaktualny".
    pub fn refresh(&mut self, d: u8, auto: bool) {
        if self.disks[d as usize].job.is_some() {
            return;
        } // trwający skan i tak przyniesie świeże dane
        let root = self.disks[d as usize].d.root.clone();
        if self.trees[d as usize].is_none() && self.disks[d as usize].snap {
            return self.load_snap(d);
        } // po wczytaniu samo się odświeży
        let Some(t) = self.trees[d as usize].clone().filter(|t| t.journal.0 != 0) else {
            let _ = self.tx.send(Msg::NeedFull(root, auto));
            return;
        };
        let x = &mut self.disks[d as usize];
        if x.job.is_some() {
            return;
        }
        let p = Arc::new(Progress::default());
        (x.job, x.err) =
            (Some(Job { p: p.clone(), mode: Mode::Normal, start: Instant::now(), load: true, gone: vec![] }), None);
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let r = px_scan::update(&t, &p);
            drop(t);
            let Some(r) = r else {
                let _ = tx.send(Msg::NeedFull(root, auto));
                ctx.request_repaint();
                return;
            };
            let r = r.map(Arc::new);
            let keep = r.as_ref().ok().cloned();
            let _ = tx.send(Msg::Scan(root.clone(), true, r));
            ctx.request_repaint();
            // dziennik i tak odtworzy zmiany, więc duży plik zapisujemy najwyżej co pół godziny
            let f = px_core::store::snapshot_path(&root);
            let old = std::fs::metadata(&f)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|m| m.elapsed().ok())
                .is_none_or(|e| e.as_secs() > 1800);
            if let Some(t) = keep.filter(|_| old) {
                let _ = t.save(&f);
            }
        });
    }
    /// Zapis skanu po zmianie zrobionej przez program: bez dziennika nic innego by jej nie dopisało.
    pub(crate) fn save_scan(&self, t: Arc<px_core::Tree>) {
        self.later(tr!("Nie zapisałem skanu", "Could not save the scan"), move || {
            t.save(&px_core::store::snapshot_path(&t.root)).map_err(|e| e.to_string())
        })
    }
    pub fn load_snap(&mut self, d: u8) {
        let x = &mut self.disks[d as usize];
        if x.job.is_some() {
            return;
        }
        x.job = Some(Job { p: Arc::default(), mode: Mode::Normal, start: Instant::now(), load: true, gone: vec![] });
        let root = x.d.root.clone();
        self.bg(move || {
            let r = px_scan::load(&root).map(Arc::new);
            Msg::Scan(root, false, r)
        });
    }
    /// Skan z pytaniem o uprawnienia: szybki bez administratora uruchamia program ponownie przez UAC.
    pub(crate) fn scan_cmd(&mut self, ds: Vec<u8>, fast: Option<bool>) {
        if self.working() {
            return;
        }
        let ntfs =
            ds.iter().any(|&d| self.disks[d as usize].d.fs == "NTFS" && self.disks[d as usize].d.root.len() <= 3);
        let fast = match fast.or(match self.s.scan {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        }) {
            Some(f) => f && ntfs,
            None if self.admin || !ntfs => ntfs,
            None => {
                self.menu = Some(crate::menu::scan_menu(&ds));
                return;
            }
        };
        if fast && !self.admin {
            let mut a = vec!["--fast".to_string()];
            for &d in &ds {
                a.extend(["--scan".into(), self.disks[d as usize].d.root.clone()])
            }
            for d in self.shown() {
                if !ds.contains(&d) {
                    a.extend(["--show".into(), self.disks[d as usize].d.root.clone()])
                }
            }
            self.s.shown = self.shown().iter().map(|&d| self.disks[d as usize].d.root.clone()).collect();
            self.s.save();
            self.bg(move || Msg::Admin(px_scan::relaunch_as_admin(&a)));
            return;
        }
        self.page = Page::Tree;
        for d in ds {
            self.show(d);
            self.start_scan(d, fast)
        }
    }
}
