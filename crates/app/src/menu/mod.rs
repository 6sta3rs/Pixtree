//! Menu: górne, pod prawym przyciskiem, lista dysków i potwierdzenie usunięcia na stałe w samym menu.
mod context;
mod disk;
mod drives;
mod find;
mod items;
mod list;
mod top;

pub use context::*;
pub use disk::*;
pub(crate) use find::{by_enter, find};
pub use items::act;
pub(crate) use items::note;
pub use top::*;

use crate::{commands::*, icons::Ic, model::*, pages::whole, state::*, widgets::*, work::size_line};
use drives::*;
use eframe::egui::{self, pos2, vec2, Area, Color32, Key as K, Order, Pos2, Rect, Ui};
use list::*;

#[derive(Clone)]
pub struct Act {
    pub ic: Option<Ic>,
    pub label: String,
    pub key: &'static str,
    pub cmd: Cmd,
    pub sub: Vec<Item>,
    pub danger: bool,
    pub off: bool,
    pub check: Option<bool>,
    pub note: String,
}
#[derive(Clone)]
pub enum Item {
    Sep,
    Head(String),
    Act(Act),
    Info(String, String, Color32),
}
pub struct Menu {
    pub at: Pos2,
    pub items: Vec<Item>,
    pub sub: Option<usize>,
    /// rozwinięte "Usunąć na stałe?"
    pub confirm: bool,
    pub top: Option<usize>,
    pub disks: bool,
    pub cur: Option<usize>,
    pub age: u32,
    pub rect: Rect,
}
impl Menu {
    pub fn new(at: Pos2, items: Vec<Item>) -> Self {
        Menu { at, items, sub: None, confirm: false, top: None, disks: false, cur: None, age: 0, rect: Rect::NOTHING }
    }
}
pub fn draw(a: &mut App, ui: &mut Ui) {
    let Some(mut m) = a.menu.take() else { return };
    let ctx = ui.ctx().clone();
    m.age += 1;
    if m.age == 1 {
        a.forget_sizes()
    }
    if m.disks {
        return disks(a, &ctx, m);
    }
    let conf = m.confirm.then(|| confirm_text(a));
    let extra = conf.as_ref().map_or(0.0, |c| conf_height(c) - 22.0);
    let wide = if m.confirm { CONF_W } else { 0.0 };
    // w niskim oknie zostaje samo pytanie, żeby przyciski nie wyszły poza ekran
    let tall = m.items.iter().map(height).sum::<f32>() + extra + 18.0;
    if m.confirm && tall > ctx.content_rect().height() {
        m.items.retain(|i| matches!(i, Item::Act(a) if a.danger))
    }
    let size = vec2(width(&m.items).max(wide), m.items.iter().map(height).sum::<f32>() + 10.0 + extra);
    let at = if m.top.is_some() { m.at } else { place(&ctx, m.at, size) };
    let r = Rect::from_min_size(at, size);
    m.rect = r;
    // klawiatura
    let acts: Vec<usize> =
        m.items.iter().enumerate().filter(|(_, i)| matches!(i, Item::Act(a) if !a.off)).map(|x| x.0).collect();
    let (up, down, enter, esc, right) = ctx.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, K::ArrowUp),
            i.consume_key(egui::Modifiers::NONE, K::ArrowDown),
            // bez pozycji wybranej strzałką Enter należy do przycisku wybranego Tabem
            !m.confirm && m.cur.is_some() && i.consume_key(egui::Modifiers::NONE, K::Enter),
            i.consume_key(egui::Modifiers::NONE, K::Escape),
            i.consume_key(egui::Modifiers::NONE, K::ArrowRight),
        )
    });
    if (up || down) && !acts.is_empty() {
        // od teraz wybór prowadzą strzałki, a nie przycisk, którym otwarto menu
        ctx.memory_mut(|m| m.stop_text_input());
        let at = m.cur.and_then(|c| acts.iter().position(|&x| x == c));
        m.cur = Some(
            acts[match at {
                None => {
                    if down {
                        0
                    } else {
                        acts.len() - 1
                    }
                }
                Some(i) => (i + if down { 1 } else { acts.len() - 1 }) % acts.len(),
            }],
        );
    }
    if right {
        m.sub = m.cur.filter(|&c| matches!(&m.items[c], Item::Act(a) if !a.sub.is_empty()))
    }
    let mut hold = a.hold;
    let (hit, hov, done) = Area::new(egui::Id::unique("menu"))
        .order(Order::Foreground)
        .fixed_pos(r.min)
        .constrain(false)
        .show(&ctx, |ui| {
            ui.allocate_space(size);
            list(ui, r, &m.items, m.cur.or(m.sub), conf.as_ref(), &mut hold)
        })
        .inner;
    a.hold = hold;
    if let Some(h) = hov {
        m.cur = None;
        m.sub = matches!(&m.items[h], Item::Act(x) if !x.sub.is_empty()).then_some(h)
    }
    let mut hit = hit.or(if enter { m.cur } else { None });
    let mut inside = r;
    let mut run = None;
    if let Some(Item::Act(x)) = m.sub.map(|s| m.items[s].clone()) {
        let y = r.top() + 5.0 + m.items[..m.sub.unwrap()].iter().map(height).sum::<f32>() - 5.0;
        let s = vec2(width(&x.sub), x.sub.iter().map(height).sum::<f32>() + 10.0);
        let w = ctx.content_rect();
        let px = if r.right() + s.x > w.right() { r.left() - s.x + 2.0 } else { r.right() - 2.0 };
        let q = Rect::from_min_size(pos2(px, y.min(w.bottom() - s.y - 4.0).max(4.0)), s);
        let (h, _, _) = Area::new(egui::Id::unique("submenu"))
            .order(Order::Foreground)
            .fixed_pos(q.min)
            .constrain(false)
            .show(&ctx, |ui| {
                ui.allocate_space(s);
                list(ui, q, &x.sub, None, None, &mut 0.0)
            })
            .inner;
        if let Some(Item::Act(b)) = h.and_then(|h| x.sub.get(h)) {
            run = Some(b.cmd.clone())
        }
        inside = inside.union(q);
        if hit == m.sub {
            hit = None
        }
    }
    if hit == Some(usize::MAX) {
        m.confirm = false;
        hit = None
    }
    if let Some(Item::Act(x)) = hit.and_then(|h| m.items.get(h)) {
        if x.danger && !done {
            a.forget_sizes();
            m.confirm = true;
            m.sub = None
        } else {
            run = Some(x.cmd.clone())
        }
    }
    let out = m.age > 1
        && ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer.interact_pos().is_some_and(|p| !inside.contains(p) && !(m.top.is_some() && p.y < 30.0))
        });
    match run {
        Some(c) => {
            a.hold = 0.0;
            a.cmds.push(c)
        }
        None if esc || out => a.hold = 0.0,
        None => a.menu = Some(m),
    }
}
/// Pytanie o usunięcie na stałe: co (cała nazwa i folder), rozmiar na dysku, czy da się wrócić. Bez rozmiaru nie da się potwierdzić.
pub(crate) struct Confirm {
    what: Vec<(String, Color32)>,
    size: Option<(u64, u64)>,
    warn: String,
}
fn confirm_text(a: &mut App) -> Confirm {
    let t = a.targets();
    let paths: Vec<String> = t.iter().map(|&k| a.cx().path(k)).collect();
    let size = a.size_now(&paths);
    let what = if let [p] = &paths[..] {
        whole(p, ((CONF_W - 24.0) / (12.0 * CW)) as usize)
    } else {
        let n = t.len();
        let l = trn!(n as u64, "zaznaczony", "zaznaczone", "zaznaczonych"; "selected", "selected");
        vec![(format!("{n} {l}"), WH)]
    };
    let cx = a.cx();
    let back = !t.is_empty()
        && t.iter().all(|&k| matches!(cx.name(k).as_str(), "node_modules" | ".next" | "target" | "__pycache__"));
    let warn = if back {
        tr!("Wrócą po instalacji zależności.", "Reinstalling brings them back.")
    } else {
        tr!("Nie można tego cofnąć.", "This cannot be undone.")
    };
    Confirm { what, size, warn: warn.into() }
}
