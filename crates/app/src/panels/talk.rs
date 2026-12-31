//! Rozmowa w czacie: wiadomości od najstarszej, przewijane, przyklejone do dołu.
use super::{leaf, look, more};
use crate::{commands::*, icons::Ic, state::tail, widgets::*};
use eframe::egui::{self, pos2, Id, Rect, ScrollArea, Sense, Ui, UiBuilder};
use px_agent::{Item, Note, Proposal, Turn};
use px_core::fmt_size;
use px_plan::Kind;

/// Tyle pozycji propozycji widać od razu; resztę odsłania klik w wiersz „i N więcej”.
const SHOWN: usize = 50;
const ROW: f32 = 34.0;

/// Co pokazuje karta propozycji.
struct Card {
    /// numery pozycji: najpierw usunięcia, potem reszta w kolejności modelu
    rows: Vec<usize>,
    /// ukryte pozycje i ile z nich to usunięcia
    more: (usize, usize),
    /// wszystkie usunięcia: liczba i rozmiar
    del: (usize, u64),
}
impl Card {
    fn new(q: &Proposal, all: bool) -> Card {
        let gone = |i: &usize| q.items[*i].op.kind == Kind::Delete;
        let mut rows: Vec<usize> = (0..q.items.len()).collect();
        rows.sort_by_key(|i| !gone(i));
        let rest = if all { vec![] } else { rows.split_off(SHOWN.min(rows.len())) };
        let del = q.items.iter().filter(|i| i.op.kind == Kind::Delete);
        Card {
            rows,
            more: (rest.len(), rest.iter().filter(|i| gone(i)).count()),
            del: del.fold((0, 0), |x, i| (x.0 + 1, x.1 + i.size)),
        }
    }
    fn height(&self) -> f32 {
        let line = |on: bool| if on { 22.0 } else { 0.0 };
        68.0 + self.rows.len() as f32 * ROW + line(self.more.0 > 0) + line(self.del.0 > 0)
    }
}
pub(super) fn talk(ui: &mut Ui, r: Rect, n: &Note, props: &[Proposal], busy: bool) -> Option<Cmd> {
    let first = turn(true, &n.text, "");
    let bw = r.width() - 62.0;
    let font = egui::FontId::monospace(12.0);
    let turns: Vec<_> = std::iter::once(&first)
        .chain(&n.chat)
        .map(|t| {
            let g = ui.painter().layout(t.text.clone(), font.clone(), TX, bw - 20.0);
            let q = props.iter().find(|q| q.id == t.proposal);
            (t, q.map(|q| (q, Card::new(q, ui.data(|d| d.get_temp(all_id(q))).unwrap_or(false)))), g)
        })
        .collect();
    let all: f32 =
        turns.iter().map(|(_, q, g)| g.size().y + 38.0 + q.as_ref().map_or(0.0, |q| q.1.height() + 8.0)).sum();
    let all = all + if busy { 22.0 } else { 0.0 };
    let mut cmd = None;
    let mut ui = ui.new_child(UiBuilder::new().max_rect(r));
    // osobne przewijanie dla każdej uwagi: nowo wybrana zaczyna od najnowszej wiadomości
    ScrollArea::vertical().id_salt(("rozmowa", &n.id)).auto_shrink(false).stick_to_bottom(true).show(&mut ui, |ui| {
        let (_, z) = ui.allocate_space(egui::vec2(r.width(), all.max(r.height())));
        let p = ui.painter().clone();
        let (x, e) = (z.left(), z.right());
        let mut y = z.top();
        for (t, q, g) in turns {
            let h = g.size().y + 30.0;
            let br = r4(if t.me { x + 60.0 } else { x }, y, bw, h);
            boxed(&p, br, if t.me { h_(0x2A3340) } else { HEAD }, if t.me { h_(0x3A4A5E) } else { LN });
            let who = if t.me { tr!("Ty", "You") } else { &t.model };
            tb(&p, br.left() + 10.0, br.top() + 12.0, who, if t.me { MV } else { TX }, 11.0);
            p.galley(pos2(br.left() + 10.0, br.top() + 22.0), g, TX);
            y += h + 8.0;
            if let Some((q, c)) = q {
                cmd = proposal(ui, r4(x, y, e - x, c.height()), q, &c).or(cmd.take());
                y += c.height() + 8.0
            }
        }
        if busy {
            t(&p, x, y + 8.0, tr!("AI pisze…", "AI is writing…"), DIM, 11.0);
        }
    });
    cmd
}
fn turn(me: bool, text: &str, proposal: &str) -> Turn {
    Turn { me, text: text.into(), model: String::new(), proposal: proposal.into() }
}
/// Czy użytkownik odsłonił całą listę tej propozycji.
fn all_id(q: &Proposal) -> Id {
    Id::unique(("cała propozycja", &q.id))
}
fn proposal(ui: &Ui, pr: Rect, q: &Proposal, c: &Card) -> Option<Cmd> {
    let p = ui.painter().with_clip_rect(pr.intersect(ui.clip_rect()));
    boxed(&p, pr, BG, RN);
    let (x, e) = (pr.left() + 10.0, pr.right() - 10.0);
    let n = q.items.len() as u64;
    let what = trn!(n, "zmiana", "zmiany", "zmian"; "change", "changes");
    tb(&p, x, pr.top() + 15.0, &trf!("Propozycja: {n} {what}", "Proposal: {n} {what}"), WH, 12.0);
    trb(&p, e, pr.top() + 15.0, &fmt_size(q.items.iter().map(|i| i.size).sum()), WH, 12.0);
    let mut y = pr.top() + 28.0;
    for &i in &c.rows {
        item(ui, &p, r4(x, y, e - x, ROW), (&q.id, i), &q.items[i]);
        y += ROW
    }
    if c.more.0 > 0 {
        let l = more(c.more.0, c.more.1) + tr!(" · pokaż", " · show");
        let b = r4(x, y, e - x, 20.0);
        let re = ui.interact(b, ui.scope_id().with(("more", &q.id)), Sense::click());
        re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &l));
        let col = if c.more.1 > 0 { RM } else { TX };
        t(&p, x, b.center().y, &l, if re.hovered() { WH } else { col }, 12.0);
        if re.clicked() {
            ui.data_mut(|d| d.insert_temp(all_id(q), true));
        }
        y += 22.0
    }
    // tuż nad przyciskiem, bo początek długiej listy bywa wtedy przewinięty poza ekran
    if c.del.0 > 0 {
        let l = trf!("Do usunięcia: {} · {}", "To delete: {} · {}", c.del.0, fmt_size(c.del.1));
        tb(&p, x, y + 9.0, &l, RM, 12.0);
    }
    let at = |dx: f32, w: f32| r4(x + dx, pr.bottom() - 34.0, w, 26.0);
    let add = button(ui, at(0.0, 150.0), tr!("Dodaj do planu", "Add to plan"), Some(Ic::Check), St::Primary);
    let no = button(ui, at(158.0, 80.0), tr!("Odrzuć", "Reject"), None, St::Plain);
    if add {
        Some(Cmd::Accept(q.id.clone(), (0..q.items.len()).collect()))
    } else {
        no.then(|| Cmd::Reject(q.id.clone()))
    }
}
/// Jedna zmiana: nazwa i rozmiar, a pod nimi cel albo miejsce, z którego coś znika.
fn item(ui: &Ui, p: &egui::Painter, r: Rect, id: (&str, usize), it: &Item) {
    let (icon, col) = look(it.op.kind);
    let dir = |s: &str| s.trim_end_matches('\\').rsplit_once('\\').map_or(String::new(), |x| x.0.to_string());
    let room = ((r.width() - 22.0) / (11.0 * CW)) as usize;
    let cut = |s: &str, l: &str| format!("{l}{}", tail(s, room.saturating_sub(l.chars().count())));
    let (src, dst) = (&it.op.src, &it.op.dst);
    let sub = match it.op.kind {
        Kind::Delete => cut(&dir(src), tr!("usuń z ", "delete from ")),
        Kind::NewDir => cut(&dir(src), tr!("nowy folder w ", "new folder in ")),
        Kind::Rename => trf!("nowa nazwa: {}", "new name: {}", leaf(dst)),
        // pod nową nazwą widać cały cel, inaczej sam folder docelowy
        k => {
            let to = if leaf(src) == leaf(dst) { dir(dst) } else { dst.clone() };
            cut(&to, if k == Kind::Copy { tr!("kopia → ", "copy → ") } else { "→ " })
        }
    };
    let size = if it.size > 0 { fmt_size(it.size) } else { String::new() };
    let re = ui.interact(r, ui.scope_id().with(("item", id)), Sense::hover());
    let what = match it.op.kind {
        Kind::Delete => tr!("Usuń", "Delete"),
        Kind::Rename => tr!("Zmień nazwę", "Rename"),
        Kind::NewDir => tr!("Nowy folder", "New folder"),
        Kind::Copy => tr!("Kopiuj", "Copy"),
        Kind::Move => tr!("Przenieś", "Move"),
    };
    let full = if dst.is_empty() { format!("{what}: {src}") } else { format!("{what}: {src} → {dst}") };
    re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{full} {size}")));
    ic(p, icon, r.left() + 6.0, r.top() + 9.0, col, 1.0);
    let end = r.right() - w(&size, 12.0) - 10.0;
    t(p, r.left() + 22.0, r.top() + 9.0, &elide(leaf(src), 12.0, end - r.left() - 22.0), col, 12.0);
    tr(p, r.right(), r.top() + 9.0, &size, WH, 12.0);
    t(p, r.left() + 22.0, r.top() + 24.0, &sub, DIM, 11.0);
    re.on_hover_text(full);
}
fn h_(x: u32) -> egui::Color32 {
    egui::Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use px_plan::Op;
    const VIEW: Rect = Rect { min: pos2(10.0, 50.0), max: pos2(342.0, 350.0) };

    fn prop(n: usize, del: &[usize]) -> Proposal {
        let item = |i| {
            let kind = if del.contains(&i) { Kind::Delete } else { Kind::Move };
            let dst = if kind == Kind::Delete { String::new() } else { format!("E:\\cold-storage\\f{i}") };
            let op = Op { kind, src: format!("D:\\HALL-A\\f{i}"), dst, task: String::new() };
            Item { op, size: 1 << 30, why: String::new() }
        };
        Proposal {
            id: format!("p{n}"),
            who: String::new(),
            reason: String::new(),
            when: 0,
            items: (0..n).map(item).collect(),
        }
    }
    /// Podpisy i miejsca wszystkiego, co w oknie rozmowy widzi czytnik ekranu.
    fn labels(ctx: &egui::Context, text: &str, q: &Proposal) -> Vec<(String, egui::Rect)> {
        let n = Note {
            id: "n".into(),
            path: String::new(),
            text: "pytanie".into(),
            when: 0,
            answer: String::new(),
            chat: vec![turn(false, text, &q.id)],
        };
        ctx.enable_accesskit();
        let mut v = vec![];
        for _ in 0..4 {
            let out = ctx.run_ui(Default::default(), |ui| {
                talk(ui, VIEW, &n, std::slice::from_ref(q), false);
            });
            let up = out.platform_output.accesskit_update.clone().unwrap();
            out.drop_without_applying_deltas();
            let at = |b: egui::accesskit::Rect| {
                Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32))
            };
            let node =
                |x: &(_, egui::accesskit::Node)| Some((x.1.label().or(x.1.value())?.to_string(), at(x.1.bounds()?)));
            v = up.nodes.iter().filter_map(node).collect();
        }
        v
    }
    #[test]
    fn newest_message_shows_even_when_taller_than_the_panel() {
        for text in ["krótko".to_string(), "długa odpowiedź\n".repeat(200)] {
            let v = labels(&Default::default(), &text, &prop(3, &[]));
            let b = v.iter().find(|x| x.0 == "Dodaj do planu").expect("propozycja jest narysowana").1;
            assert!(VIEW.contains_rect(b), "{b:?}");
        }
    }
    #[test]
    fn every_change_of_a_proposal_is_on_the_list() {
        let v = labels(&Default::default(), "", &prop(12, &[11]));
        let rows = |s: &str| v.iter().filter(|x| x.0.starts_with(s)).count();
        assert_eq!((rows("Przenieś: "), rows("Usuń: D:\\HALL-A\\f11 ")), (11, 1), "{v:?}");
    }
    /// Usunięcia są na początku, a gdy się nie mieszczą, mówi o nich wiersz pod listą.
    #[test]
    fn hidden_deletions_are_never_silent() {
        let c = Card::new(&prop(80, &[70, 79]), false);
        assert_eq!((c.rows.len(), &c.rows[..2], c.more, c.del.0), (50, &[70, 79][..], (30, 0), 2));
        let del: Vec<usize> = (0..60).collect();
        let c = Card::new(&prop(80, &del), false);
        assert_eq!((c.rows.len(), c.more, c.del), (50, (30, 10), (60, 60 << 30)));
        assert_eq!(more(c.more.0, c.more.1), "i 30 więcej, w tym 10 usunięć");
        assert_eq!((Card::new(&prop(80, &del), true).rows.len(), more(3, 0).as_str()), (80, "i 3 więcej"));
    }
}
