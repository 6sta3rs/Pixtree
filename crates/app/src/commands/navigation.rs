//! Przechodzenie między ekranami, okno wyboru pliku, pokazywanie i zaznaczanie.
use crate::commands::*;
use px_core::ROOT;
use std::collections::HashSet;

impl App {
    pub(crate) fn go_to(&mut self, p: Page) {
        let p =
            if p == Page::Review && self.exec.as_ref().is_some_and(|e| e.report.is_none()) { Page::Exec } else { p };
        if p == Page::History {
            self.hist = px_plan::history()
        }
        if self.page != p && !matches!(self.page, Page::Start) {
            self.prev = self.page
        }
        self.page = p;
        if p == Page::Struct {
            self.setup_struct()
        } else if self.focus >= ST_L {
            self.focus = self.shown().first().copied().unwrap_or(0)
        }
    }
    pub(crate) fn go_back(&mut self) {
        let p = if self.prev == self.page { Page::Tree } else { self.prev };
        self.run(Cmd::Page(if self.shown().is_empty() { Page::Start } else { p }))
    }
    pub(crate) fn pick_dialog(&mut self, k: Pick) {
        if matches!(k, Pick::Move | Pick::Copy) {
            self.held = self.targets().to_vec();
            if self.held.is_empty() {
                return;
            }
        }
        self.pick(k)
    }
    pub(crate) fn pick(&mut self, k: Pick) {
        let d = rfd::FileDialog::new();
        self.bg(move || {
            let r = match k {
                Pick::Scan | Pick::Move | Pick::Copy | Pick::Rule(_) | Pick::Source | Pick::Target => d.pick_folder(),
                Pick::SourceFile => d.pick_file(),
                Pick::PlanLoad => d.add_filter("Plan", &["filemap", "txt"]).pick_file(),
                Pick::PlanSave => d.add_filter("Plan", &["filemap"]).set_file_name("plan.filemap").save_file(),
                Pick::Csv => d.add_filter("CSV", &["csv"]).set_file_name("pixtree.csv").save_file(),
                Pick::Report => {
                    d.add_filter(tr!("Tekst", "Text"), &["txt"]).set_file_name("wydajnosc-dyskow.txt").save_file()
                }
            };
            r.map_or(Msg::Note(String::new(), false), |p| Msg::Picked(k, p))
        });
    }
    pub(crate) fn setup_struct(&mut self) {
        let f = self.shown().first().copied().unwrap_or(0);
        let open = self.views.get(&f).map(|v| v.open.clone()).unwrap_or_default();
        self.view(ST_L).open.extend(open.iter().copied());
        let mut r: HashSet<Key> = open;
        // miejsca docelowe od razu widać
        for (h, v) in &self.ov.virt {
            let mut k = Some((v.disk, RKey::Virt(*h)));
            while let Some(x) = k {
                let p = self.cx().parent(x);
                if let Some(p) = p {
                    r.insert(p);
                }
                k = p
            }
        }
        self.view(ST_R).open.extend(r);
        for d in self.ov.targets.clone() {
            self.need(d);
            self.view(ST_R).open.insert((d, RKey::Real(ROOT)));
        }
        self.focus = ST_R;
    }
    /// Pokazuje dyski z planu i rozwija ich drzewa aż do zmienianych folderów.
    /// Zwraca false, gdy skany dysków z planu nie są jeszcze wczytane.
    pub(crate) fn show_plan(&mut self) -> bool {
        // czekamy na skany wszystkich dysków z planu (przy starcie wczytują się po kolei)
        let roots = self.roots();
        let waiting = self.plan.ops.iter().flat_map(|o| [&o.src, &o.dst]).filter(|p| !p.is_empty()).any(|p| {
            crate::model::disk_of(&roots, &self.trees, p)
                .is_some_and(|d| self.trees[d].is_none() && (self.disks[d].snap || self.disks[d].job.is_some()))
        });
        if waiting {
            return false;
        }
        let cx = self.cx();
        let srcs: Vec<&str> = self.plan.ops.iter().map(|o| o.src.as_str()).filter(|s| !s.is_empty()).collect();
        // to, co leży w środku innej operacji (np. target w przenoszonym projekcie), zostaje zwinięte
        let top = |s: &str| !srcs.iter().any(|o| *o != s && px_core::inside(s, o));
        let mut at: Vec<Key> = srcs.iter().filter(|s| top(s)).filter_map(|s| cx.at(s)).collect();
        at.extend(self.ov.virt.iter().filter(|(_, v)| v.op.is_some()).map(|(h, v)| (v.disk, RKey::Virt(*h))));
        let mut open: Vec<Key> = vec![];
        for &k in &at {
            let mut p = cx.parent(k);
            while let Some(x) = p {
                open.push(x);
                p = cx.parent(x)
            }
        }
        if at.is_empty() {
            return false;
        }
        let mut disks: Vec<u8> = at.iter().map(|k| k.0).collect();
        disks.sort();
        disks.dedup();
        self.leave_search(&disks);
        for &d in &disks {
            self.need(d);
            self.show(d)
        }
        for k in open {
            self.view(k.0).open.insert(k);
        }
        true
    }
    /// Na schowanym dysku nikt nie szukał, a ponowne szukanie zwinęłoby miejsce, które właśnie pokazujemy.
    fn leave_search(&mut self, disks: &[u8]) {
        if !self.query.is_empty() && disks.iter().any(|d| !self.shown().contains(d)) {
            self.end_search()
        }
    }
    pub(crate) fn reveal_key(&mut self, k: Key) {
        self.page = Page::Tree;
        self.map_full = false;
        if self.hits.is_some() && self.qmode != 0 {
            self.qmode = 0
        }
        self.leave_search(&[k.0]);
        if !self.shown().contains(&k.0) {
            self.show(k.0)
        }
        self.open_to(k.0, k);
        self.select(k.0, k)
    }
    /// Przed edycją w wierszu: wiersz musi być na ekranie, bo tylko tam rysuje się pole. Zwraca panel z wierszem.
    pub(crate) fn show_row(&mut self, k: Key) -> u8 {
        let draft = self.page == Page::Struct;
        let v = if draft { self.focus } else { k.0 };
        let there = draft || self.page == Page::Tree && !self.map_full && self.shown().contains(&v);
        if there && self.views.get(&v).is_some_and(|w| w.rows.iter().any(|r| r.key == k && r.more == 0)) {
            self.select(v, k);
            self.view(v).reveal = true
        } else if draft {
            self.open_to(v, k);
            self.select(v, k)
        } else {
            self.reveal_key(k)
        }
        v
    }
    pub(crate) fn set_density(&mut self, n: u8) {
        self.s.dense = n;
        for v in self.views.values_mut() {
            v.reveal = true
        }
    }
    /// Zmiana języka od razu: to, co zapamiętane jako tekst, powstaje na nowo albo znika.
    pub(crate) fn set_lang(&mut self, lang: u8) {
        self.s.lang = lang;
        px_core::lang::set(lang);
        px_plan::mend_explorer();
        self.cache = Default::default(); // powody ochrony
        self.toast = None;
        if matches!(self.upd, crate::system::update::State::Failed(_)) {
            self.upd = Default::default()
        }
        for d in &mut self.disks {
            d.err = None
        }
        if !self.query.is_empty() {
            self.qwhen = Some(std::time::Instant::now()) // trafienia i błąd szukania
        }
        self.dirty = true; // ponowne sprawdzenie planu
        self.ctx.request_repaint()
    }
    pub(crate) fn toggle_plan_panel(&mut self) {
        self.s.plan_open = !self.s.plan_open;
        self.page = Page::Tree
    }
    pub(crate) fn search_for(&mut self, q: String) {
        self.query = q;
        self.page = Page::Tree
    }
    pub(crate) fn select_hits(&mut self) {
        let f = self.cur();
        let Some(h) = &self.hits else { return };
        let v: HashSet<Key> =
            h.list.iter().filter(|x| x.0 == f && !h.prot.contains_key(x)).map(|&(d, i)| (d, RKey::Real(i))).collect();
        let w = self.view(f);
        w.sel = if w.sel == v { HashSet::new() } else { v };
        self.focus = f
    }
    pub(crate) fn clear_selection(&mut self) {
        if let Some(v) = self.views.get_mut(&self.focus) {
            v.sel.clear()
        }
        self.dupsel.clear()
    }
    /// Rozwija albo zwija folder z całą zawartością w aktywnym panelu.
    pub(crate) fn expand_all(&mut self, k: Key, open: bool) {
        let f = self.focus;
        let mut v = std::mem::take(self.view(f));
        let all = if open {
            crate::tree::expand_all(self, &mut v, k, f == ST_R)
        } else {
            crate::tree::collapse_all(self, &mut v, k);
            true
        };
        self.views.insert(f, v);
        self.rev += 1;
        if !all {
            self.note(
                &trf!("Rozwinięto {} folderów", "Expanded {} folders", crate::tree::OPEN_MAX),
                tr!(
                    "Reszta jest za głęboko. Rozwiń niżej położony folder.",
                    "The rest is too deep. Expand a folder further down."
                ),
                false,
            )
        }
    }
}
