//! Lista dysków i to, który panel pokazuje który dysk.
use crate::{map::MapState, panes::Lay};
use crate::{model::*, state::*};
use px_core::{inside, ROOT};
use px_scan::Drive;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

impl App {
    pub fn roots(&self) -> Vec<String> {
        self.disks.iter().map(|d| d.d.root.clone()).collect()
    }
    pub fn disk(&self, root: &str) -> Option<u8> {
        self.disks.iter().position(|d| px_core::norm(&d.d.root) == px_core::norm(root)).map(|i| i as u8)
    }
    pub(crate) fn push_disk(&mut self, d: Drive) -> u8 {
        let snap = px_core::store::snapshot_path(&d.root).exists();
        self.disks.push(Disk { d, job: None, err: None, map: MapState::default(), stale: false, gone: false, snap });
        self.trees.push(None);
        self.dirty = true;
        self.disks.len() as u8 - 1
    }
    pub(crate) fn set_drives(&mut self, v: Vec<Drive>, first: bool) {
        for d in &mut self.disks {
            if d.d.root.len() <= 3 {
                d.gone = !v.iter().any(|x| x.root == d.d.root)
            }
        }
        for d in v {
            let key = format!("{}{}", d.root, d.label);
            if !self.s.known.contains(&key) {
                self.s.known.push(key);
                if !first && !d.network {
                    let l = d.root.trim_end_matches('\\').to_string();
                    self.toast = Some(Toast {
                        title: trf!("Nowy dysk {l} {}", "New drive {l} {}", d.label),
                        text: tr!("Zmierzyć jego prędkość?", "Measure its speed?").into(),
                        btn: Some((tr!("Testuj", "Test").into(), Cmd::Bench(vec![d.root.clone()], true))),
                        until: Instant::now() + std::time::Duration::from_secs(15),
                        err: false,
                    });
                }
            }
            match self.disk(&d.root) {
                Some(i) => {
                    let x = &mut self.disks[i as usize];
                    if !first && (x.d.serial, &x.d.fs) != (d.serial, &d.fs) && x.d.total > 0 && d.total > 0 {
                        let root = d.root.clone();
                        x.d = d;
                        let v: Vec<u8> = (0..self.disks.len() as u8)
                            .filter(|&i| inside(&self.disks[i as usize].d.root, &root))
                            .collect();
                        for i in v {
                            if let Some(j) = self.disks[i as usize].job.take() {
                                j.p.cancel.store(true, Relaxed)
                            }
                            self.swapped(i);
                            self.trees[i as usize] = None;
                            self.disks[i as usize].snap = false
                        }
                    } else {
                        x.d = d
                    }
                }
                None => {
                    self.push_disk(d);
                }
            }
        }
        // dodane foldery biorą wolne miejsce ze swojego dysku
        for i in 0..self.disks.len() {
            if self.disks[i].d.root.len() > 3 {
                if let Some(p) = self
                    .disks
                    .iter()
                    .find(|x| x.d.root.len() == 3 && inside(&self.disks[i].d.root, &x.d.root))
                    .map(|x| (x.d.total, x.d.free))
                {
                    (self.disks[i].d.total, self.disks[i].d.free) = p
                }
            }
        }
    }
    pub fn add_folder(&mut self, p: &str) -> u8 {
        let p = p.trim_end_matches('\\').to_string();
        let p = if p.len() == 2 { p + "\\" } else { p };
        if p.len() > 3 && !self.s.folders.contains(&p) {
            self.s.folders.push(p.clone())
        }
        if let Some(d) = self.disk(&p) {
            return d;
        }
        let base = self
            .disks
            .iter()
            .find(|x| x.d.root.len() == 3 && inside(&p, &x.d.root))
            .map(|x| x.d.clone())
            .unwrap_or_default();
        self.push_disk(Drive { root: p, label: String::new(), ..base })
    }
    pub fn shown(&self) -> Vec<u8> {
        self.lay.as_ref().map(|l| l.leaves()).unwrap_or_default()
    }
    pub fn show(&mut self, d: u8) {
        if self.solo.is_some_and(|s| s != d) {
            self.solo = None
        }
        if self.shown().contains(&d) {
            self.focus = d;
            return;
        }
        self.lay = Some(match self.lay.take() {
            None => Lay::Leaf(d),
            Some(l) => l.add(d, self.s.new_disk == 1),
        });
        self.focus = d;
        self.solo = None;
        self.view(d).open.insert((d, RKey::Real(ROOT)));
    }
    pub fn hide(&mut self, d: u8) {
        if self.shown().len() < 2 {
            return;
        }
        self.lay = self.lay.take().and_then(|l| l.remove(d));
        self.solo = None;
        if self.focus == d {
            self.focus = self.shown()[0]
        }
    }
    pub fn view(&mut self, v: u8) -> &mut View {
        self.views.entry(v).or_default()
    }
    /// Dysk z aktywnego panelu.
    pub fn cur(&self) -> u8 {
        if self.focus < ST_L {
            return self.focus.min(self.disks.len().max(1) as u8 - 1);
        }
        self.views
            .get(&self.focus)
            .and_then(|v| v.active)
            .map(|k| k.0)
            .unwrap_or(self.shown().first().copied().unwrap_or(0))
    }
    /// Zmienia się tylko wtedy, gdy zmieniło się drzewo albo plan (nie samo rozwinięcie folderów).
    pub fn trev(&self) -> u64 {
        self.trev
    }
    pub fn cx(&self) -> Cx<'_> {
        Cx { trees: &self.trees, ov: &self.ov, plan: &self.plan }
    }
    pub fn start_list(&self) -> Vec<u8> {
        (0..self.disks.len() as u8)
            .filter(|&d| self.start_sel.contains(&self.disks[d as usize].d.root) && !self.disks[d as usize].gone)
            .collect()
    }
    /// Panel bez drzewa: wczytaj ostatni skan, jeśli jest.
    pub(crate) fn need(&mut self, d: u8) {
        if self.trees[d as usize].is_none() && self.disks[d as usize].snap {
            self.load_snap(d)
        }
    }
    pub fn refresh_drives(&mut self) {
        if self.drives_busy {
            return;
        }
        (self.drives_busy, self.drives_at) = (true, Instant::now());
        self.bg(|| Msg::Drives(px_scan::drives()));
    }
}
