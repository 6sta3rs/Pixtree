//! Karta archiwum: postęp z „Wstrzymaj” i „Zatrzymaj”, a potem wynik.
use super::*;
use crate::{
    icons::Ic,
    pages::wrap,
    state::{tail, App},
    window::seat,
};
use eframe::egui::{self, Rect, Role, Sense, Ui, WidgetInfo};

pub(super) const WIDTH: f32 = 480.0;
const CHARS: usize = ((WIDTH - 28.0) / (12.0 * CW)) as usize;
/// Tyle wyników mieści karta, gdy było ich kilka.
const MOST: usize = 6;

/// Karta w oknie programu; zwraca jej górną krawędź, nad którą staje dymek.
pub(crate) fn draw(a: &mut App, ctx: &egui::Context, r: Rect, plan: Option<Rect>) -> Option<f32> {
    let q = seat(a, r, plan, WIDTH, a.arc.as_ref()?.height());
    let x = a.arc.as_mut()?;
    let left: Vec<String> = x.smaller.iter().filter(|p| a.plan.state(p) == px_plan::State::None).cloned().collect();
    let hit = egui::Area::new(egui::Id::unique("archive"))
        .order(egui::Order::Middle)
        .fixed_pos(q.min)
        .constrain(false)
        .show(ctx, |ui| {
            ui.allocate_space(q.size());
            x.card(ui, q, left.len())
        })
        .inner;
    match hit {
        Some(Hit::Close) => a.arc = None,
        Some(Hit::Plan) => a.plan_originals(left),
        None => {}
    }
    Some(q.top())
}
pub(super) enum Hit {
    Close,
    /// oryginały do usunięcia w planie
    Plan,
}
impl Archive {
    fn title(&self) -> String {
        if !self.runs() {
            if let [d] = &self.done[..] {
                return d.title.clone();
            }
            let bad = self.done.iter().filter(|d| d.err).count();
            return trf!("Gotowe: {}, błędy: {bad}", "Done: {}, errors: {bad}", self.done.len() - bad);
        }
        let n = name(&self.now.0);
        let t = if self.p.stop.load(Relaxed) {
            tr!("Zatrzymuję…", "Stopping…").into()
        } else if self.p.pause.load(Relaxed) {
            trf!("Wstrzymane: {n}", "Paused: {n}")
        } else if self.now.1 {
            trf!("Wypakowuję: {n}", "Extracting: {n}")
        } else {
            trf!("Kompresuję: {n}", "Compressing: {n}")
        };
        match self.queue.len() {
            0 => t,
            q => trf!("{t} · w kolejce {q}", "{t} · {q} queued"),
        }
    }
    /// Wiersze wyniku: cała treść jednej pracy albo po wierszu na każdą, błędy najpierw.
    fn rows(&self) -> Vec<(String, Color32)> {
        if let [d] = &self.done[..] {
            return d.lines.iter().flat_map(|(s, c)| wrap(s, CHARS, 4).into_iter().map(|l| (l, *c))).collect();
        }
        let mut v: Vec<&Done> = self.done.iter().collect();
        v.sort_by_key(|d| !d.err);
        let row = |d: &&Done| (format!("{} · {}", d.title, d.lines[0].0), if d.err { RM } else { TX });
        let mut out: Vec<_> = v.iter().take(MOST).map(row).collect();
        if v.len() > MOST {
            out.push((trf!("i jeszcze {}", "and {} more", v.len() - MOST), DIM))
        }
        out
    }
    pub(super) fn height(&self) -> f32 {
        if self.runs() {
            112.0
        } else {
            82.0 + 18.0 * self.rows().len() as f32
        }
    }
    /// `left`: ile oryginałów można jeszcze dodać do planu; małe okno nie ma planu, więc podaje 0.
    pub(super) fn card(&mut self, ui: &Ui, q: Rect, left: usize) -> Option<Hit> {
        let p = ui.painter();
        let (x, y, max) = (q.left() + 14.0, q.top(), q.width() - 28.0);
        let (title, bad) = (self.title(), !self.runs() && self.done.iter().any(|d| d.err));
        boxed(p, q, CARD, if bad { RM } else { GD });
        let (ico, c) = match (self.runs(), bad) {
            (true, _) => (Ic::Archive, WH),
            (_, true) => (Ic::Warn, RM),
            _ => (Ic::Check, AD),
        };
        ic(p, ico, x + 6.0, y + 19.0, c, 1.0);
        tb(p, x + 22.0, y + 19.0, &elide(&title, 13.0, max - 22.0), WH, 13.0);
        let read = |s: String| {
            let re = ui.interact(q, ui.scope_id().with("status"), Sense::hover());
            re.widget_info(|| WidgetInfo::labeled(Role::Status, true, &s));
        };
        let b = |i: f32, w: f32| r4(q.right() - 14.0 - w - i, q.bottom() - 38.0, w, 26.0);
        if self.runs() {
            let (done, total) = (self.p.done.load(Relaxed), self.p.total.load(Relaxed));
            let f = done.min(total) as f32 / total.max(1) as f32;
            bar(p, x, y + 40.0, f, WH, (max / 5.0) as usize, 10.0);
            let pc = format!("{:.0}%", f * 100.0);
            let cur = self.p.current.lock().unwrap_or_else(|e| e.into_inner()).clone();
            t(p, x, y + 60.0, &format!("{pc:<5}{}", tail(&cur, CHARS - 5)), DIM, 12.0);
            read(format!("{title}, {pc}"));
            let (pause, stop) = (self.p.pause.load(Relaxed), self.p.stop.load(Relaxed));
            let st = if stop { St::Off } else { St::Plain };
            let l = if pause { tr!("Wznów", "Resume") } else { tr!("Wstrzymaj", "Pause") };
            if button(ui, b(118.0, 110.0), l, None, st) {
                self.p.pause.store(!pause, Relaxed)
            }
            if button(ui, b(0.0, 110.0), tr!("Zatrzymaj", "Stop"), None, st) {
                self.stop()
            }
            return None;
        }
        let rows = self.rows();
        for (i, (s, c)) in rows.iter().enumerate() {
            tm(p, x, y + 42.0 + 18.0 * i as f32, s, *c, 12.0, max);
        }
        read(rows.iter().fold(title, |a, r| a + "\n" + &r.0));
        if let Some(f) = self.done.iter().rev().find_map(|d| d.path.clone()) {
            if button(ui, b(88.0, 172.0), tr!("Pokaż w Eksploratorze", "Show in Explorer"), None, St::Plain) {
                // uśpiony dysk nie może zatrzymać okna
                std::thread::spawn(move || px_plan::show_in_explorer(&f));
            }
        }
        let l = if left == 1 {
            tr!("Usuń oryginał w planie", "Delete original in plan")
        } else {
            tr!("Usuń oryginały w planie", "Delete originals in plan")
        };
        if left > 0 && button(ui, b(268.0, 184.0), l, None, St::Plain) {
            return Some(Hit::Plan);
        }
        button(ui, b(0.0, 80.0), tr!("Zamknij", "Close"), None, St::Primary).then_some(Hit::Close)
    }
}
