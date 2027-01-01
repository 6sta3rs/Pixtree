//! Start programu: pusty stan i powrót układu z poprzedniego razu.
use crate::state::*;
use crate::system::update;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;
use std::time::Instant;

impl App {
    pub fn new(cc: &eframe::CreationContext, args: Vec<String>, script: Option<crate::system::script::Script>) -> Self {
        fonts(&cc.egui_ctx);
        let (s, bad_set) = Settings::load();
        let (tx, rx) = mpsc::channel();
        let lib = crate::planning::library::Library::load();
        let (plan, bad_plan) = lib.startup(&plan_file());
        let mut a = App {
            saved_json: serde_json::to_string(&s).unwrap_or_default(),
            arc: None,
            disks: vec![],
            trees: vec![],
            views: HashMap::new(),
            focus: 0,
            lay: None,
            solo: None,
            plan,
            lib,
            plans_open: false,
            plan_name: None,
            import: None,
            ai: None,
            ai_checking: false,
            chat_open: false,
            chat_at: None,
            chat_text: String::new(),
            chat_focus: false,
            chat_typing: false,
            chat_busy: None,
            key_dlg: None,
            ov: Overlay::default(),
            rev: 1,
            trev: 0,
            dirty: true,
            plan_reveal: true,
            issues: vec![],
            checking: false,
            cards: vec![],
            waiting: None,
            sure: None,
            ties: Default::default(),
            spared: vec![],
            sizes: Default::default(),
            refocus: false,
            fixing: None,
            page: Page::Start,
            prev: Page::Tree,
            menu: None,
            cmds: vec![],
            toast: None,
            query: String::new(),
            qold: String::new(),
            qwhen: None,
            qseq: 0,
            qerr: None,
            qmode: 0,
            hits: None,
            qfocus: false,
            qenter: false,
            qdone: 0,
            hit_at: 0,
            drag: None,
            hover: None,
            edit: None,
            undo: vec![],
            undid: false,
            agents_open: false,
            props: vec![],
            notes: px_agent::notes(),
            alog: vec![],
            acfg: px_agent::config(),
            picks: HashMap::new(),
            polled: Instant::now(),
            exec: None,
            bench: None,
            bquick: true,
            dups: None,
            dupjob: None,
            dupsel: HashSet::new(),
            types: None,
            types_job: None,
            start_sel: HashSet::new(),
            start_mode: 0,
            hist: vec![],
            scroll: HashMap::new(),
            table_none: vec![],
            map_full: false,
            settings_tab: 0,
            hold: 0.0,
            tx,
            rx,
            ctx: cc.egui_ctx.clone(),
            drives_at: Instant::now(),
            drives_busy: false,
            admin: px_scan::is_admin(),
            script,
            fs_seen: false,
            upd: Default::default(),
            epoch: 0,
            deleting: false,
            del_now: None,
            del_queue: Default::default(),
            boot: None,
            held: vec![],
            cache: Default::default(),
            s,
        };
        a.boot = Some(args);
        px_plan::set_protected(a.s.protect.clone());
        // plan sprzed listy planów trafia na nią jako „Mój plan”; po przerwanym wykonaniu kopia na liście
        // dostaje to, co zostało w plan.filemap
        let listed = a.lib.current().is_some();
        if (!listed && !a.plan.ops.is_empty()) || (listed && !a.lib.in_sync(&a.plan, &plan_file())) {
            a.save_plan()
        }
        a.lib.refresh();
        if let Some(e) = bad_plan {
            a.note(
                tr!(
                    "Nie wczytałem planu, kopia pliku ma końcówkę .bad",
                    "Could not load the plan, a copy of the file ends with .bad"
                ),
                &e,
                true,
            )
        }
        if let Some(e) = bad_set {
            a.note(
                tr!(
                    "Ustawienia były uszkodzone. Sprawdź miejsca chronione",
                    "Settings were damaged. Check your protected places"
                ),
                &trf!("Kopia pliku: okno.json.bad. {e}", "A copy of the file: okno.json.bad. {e}"),
                true,
            )
        }
        a.start_mode = if a.s.scan == 2 { 1 } else { 0 };
        if a.s.map_start == 0 {
            a.s.map_open = false
        }
        // uśpiony dysk budzi się nawet 10 s, a okno ma być od razu
        a.refresh_drives();
        update::cleanup();
        if a.s.update_check && a.script.is_none() {
            a.check_update(true)
        }
        a
    }
    /// Pierwsza lista dysków: wraca układ z poprzedniego razu albo rusza skan z argumentów.
    pub(crate) fn restore(&mut self, args: Vec<String>) {
        let a = self;
        for f in a.s.folders.clone() {
            a.add_folder(&f);
        }
        let mut it = args.iter();
        let (mut fast, mut scan, mut also) = (false, vec![], vec![]);
        while let Some(x) = it.next() {
            match x.as_str() {
                "--fast" => fast = true,
                "--scan" => scan.extend(it.next().cloned()),
                "--show" => also.extend(it.next().cloned()),
                p if p.to_lowercase().ends_with(".filemap") => a.picked_plan(std::path::Path::new(p)),
                p if std::path::Path::new(p).is_dir() => {
                    scan.extend(std::path::absolute(p).ok().map(|p| p.to_string_lossy().to_string()))
                }
                _ => {}
            }
        }
        let shown: Vec<u8> = a.s.shown.iter().filter_map(|r| a.disk(r)).collect();
        if !scan.is_empty() {
            for r in scan {
                let d = a.disk(&r).unwrap_or_else(|| a.add_folder(&r));
                a.show(d);
                if fast && a.admin {
                    a.start_scan(d, true)
                } else {
                    a.refresh(d, false)
                }
            }
            for r in also {
                if let Some(d) = a.disk(&r) {
                    let f = a.focus;
                    a.show(d);
                    a.need(d);
                    a.focus = f
                }
            }
            a.page = Page::Tree;
        } else if !shown.is_empty() && shown.iter().all(|&d| a.disks[d as usize].snap) {
            // poprzednio oglądane dyski wracają od razu z zapisanego skanu
            for &d in &shown {
                a.show(d);
                a.load_snap(d);
            }
            if let Some(l) = a.s.lay.clone() {
                if {
                    let mut v = l.leaves();
                    v.sort();
                    let mut w = shown.clone();
                    w.sort();
                    v == w
                } {
                    a.lay = Some(l)
                }
            }
            a.focus = shown[0];
            a.page = Page::Tree;
        }
        if let Some(d) = a.disks.first() {
            a.start_sel.insert(d.d.root.clone());
        }
    }
}
