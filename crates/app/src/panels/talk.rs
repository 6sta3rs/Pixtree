//! Rozmowa w czacie: wiadomości od najstarszej, przewijane, przyklejone do dołu.
use crate::{commands::*, icons::Ic, widgets::*};
use eframe::egui::{self, pos2, Rect, ScrollArea, Ui, UiBuilder};
use px_agent::{Note, Proposal, Turn};

/// Wysokość propozycji pod wiadomością, razem z odstępem.
fn prop_h(q: &Proposal) -> f32 {
    76.0 + q.items.len().min(3) as f32 * 18.0
}
pub(super) fn talk(ui: &mut Ui, r: Rect, n: &Note, props: &[Proposal], busy: bool) -> Option<Cmd> {
    let first = turn(true, &n.text, "");
    let bw = r.width() - 62.0;
    let font = egui::FontId::monospace(12.0);
    let turns: Vec<_> = std::iter::once(&first)
        .chain(&n.chat)
        .map(|t| {
            let g = ui.painter().layout(t.text.clone(), font.clone(), TX, bw - 20.0);
            (t, props.iter().find(|q| q.id == t.proposal), g)
        })
        .collect();
    let all: f32 = turns.iter().map(|(_, q, g)| g.size().y + 38.0 + q.map_or(0.0, prop_h)).sum();
    let all = all + if busy { 22.0 } else { 0.0 };
    let mut cmd = None;
    let mut ui = ui.new_child(UiBuilder::new().max_rect(r));
    // osobne przewijanie dla każdej uwagi: nowo wybrana zaczyna od najnowszej wiadomości
    ScrollArea::vertical().id_salt(("rozmowa", &n.id)).auto_shrink(false).stick_to_bottom(true).show(&mut ui, |ui| {
        let (_, z) = ui.allocate_space(egui::vec2(r.width(), all.max(r.height())));
        let p = ui.painter().clone();
        let (x, e) = (z.left(), z.right());
        // krótka rozmowa leży na dole, tuż nad polem wiadomości
        let mut y = z.bottom() - all;
        for (t, q, g) in turns {
            let h = g.size().y + 30.0;
            let br = r4(if t.me { x + 60.0 } else { x }, y, bw, h);
            boxed(&p, br, if t.me { h_(0x2A3340) } else { HEAD }, if t.me { h_(0x3A4A5E) } else { LN });
            let who = if t.me { tr!("Ty", "You") } else { &t.model };
            tb(&p, br.left() + 10.0, br.top() + 12.0, who, if t.me { MV } else { TX }, 11.0);
            p.galley(pos2(br.left() + 10.0, br.top() + 22.0), g, TX);
            y += h + 8.0;
            if let Some(q) = q {
                cmd = proposal(ui, r4(x, y, e - x, prop_h(q) - 6.0), q).or(cmd.take());
                y += prop_h(q)
            }
        }
        if busy {
            t(&p, x, y + 8.0, tr!("Agent pisze…", "The agent is writing…"), DIM, 11.0);
        }
    });
    cmd
}
fn turn(me: bool, text: &str, proposal: &str) -> Turn {
    Turn { me, text: text.into(), model: String::new(), proposal: proposal.into() }
}
fn proposal(ui: &Ui, pr: Rect, q: &Proposal) -> Option<Cmd> {
    let p = ui.painter();
    boxed(p, pr, BG, RN);
    let l = trf!("Propozycja: {} zm.", "Proposal: {} changes", q.items.len());
    tb(p, pr.left() + 10.0, pr.top() + 12.0, &l, WH, 12.0);
    for (i, it) in q.items.iter().take(3).enumerate() {
        let to = if it.op.dst.is_empty() { tr!("usuń", "delete") } else { &it.op.dst };
        let s = format!("{} → {to}", it.op.src.rsplit('\\').next().unwrap_or(""));
        let y = pr.top() + 30.0 + i as f32 * 18.0;
        t(p, pr.left() + 10.0, y, &elide(&s, 12.0, pr.width() - 20.0), RN, 12.0);
    }
    let at = |x: f32, w: f32| r4(pr.left() + x, pr.bottom() - 34.0, w, 26.0);
    let add = button(ui, at(10.0, 150.0), tr!("Dodaj do planu", "Add to plan"), Some(Ic::Check), St::Primary);
    let no = button(ui, at(168.0, 90.0), tr!("Odrzuć", "Reject"), None, St::Plain);
    if add {
        Some(Cmd::Accept(q.id.clone(), (0..q.items.len()).collect()))
    } else {
        no.then(|| Cmd::Reject(q.id.clone()))
    }
}
fn h_(x: u32) -> egui::Color32 {
    egui::Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Gdzie w oknie rozmowy leży „Dodaj do planu” po kilku klatkach.
    fn add_button(text: &str) -> egui::Rect {
        let q = Proposal { id: "p".into(), who: String::new(), reason: String::new(), when: 0, items: vec![] };
        let n = Note {
            id: "n".into(),
            path: String::new(),
            text: "pytanie".into(),
            when: 0,
            answer: String::new(),
            chat: vec![turn(false, text, "p")],
        };
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut at = None;
        for _ in 0..4 {
            let out = ctx.run_ui(Default::default(), |ui| {
                talk(ui, VIEW, &n, std::slice::from_ref(&q), false);
            });
            let up = out.platform_output.accesskit_update.clone().unwrap();
            out.drop_without_applying_deltas();
            let l = [Some("Dodaj do planu"), Some("Add to plan")];
            at = up.nodes.iter().find(|x| l.contains(&x.1.label())).and_then(|x| x.1.bounds());
        }
        let b = at.expect("propozycja jest narysowana");
        egui::Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32))
    }
    const VIEW: Rect = Rect { min: pos2(10.0, 50.0), max: pos2(502.0, 350.0) };
    #[test]
    fn newest_message_shows_even_when_taller_than_the_panel() {
        for text in ["krótko".to_string(), "długa odpowiedź\n".repeat(200)] {
            let b = add_button(&text);
            assert!(VIEW.contains_rect(b), "{b:?}");
        }
    }
}
