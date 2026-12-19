//! Lista dysków pod przyciskiem wyboru.
use super::*;
use crate::icons::Ic;
use crate::menu::Menu;
use eframe::egui::{self, pos2, vec2, Area, Color32, Key as K, Order, Rect, Sense};
use px_core::fmt_size;

/// Lista dysków pod przyciskiem wyboru: klik przechodzi, pole pokazuje obok.
pub(crate) fn disks(a: &mut App, ctx: &egui::Context, mut m: Menu) {
    let list: Vec<u8> = (0..a.disks.len() as u8).filter(|&d| !a.disks[d as usize].gone).collect();
    let size = vec2(680.0, 34.0 + list.len() as f32 * 30.0 + 13.0 + 3.0 * 24.0 + 6.0);
    let r = Rect::from_min_size(m.at, size);
    m.rect = r;
    let mut run = None;
    let mut over = None;
    Area::new(egui::Id::unique("dyski")).order(Order::Foreground).fixed_pos(r.min).constrain(false).show(ctx, |ui| {
        ui.allocate_space(size);
        let p = ui.painter().clone();
        p.add(
            egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) }
                .as_shape(r, 3.0),
        );
        boxed(&p, r, CARD, EDGE2);
        let x = r.left();
        t(&p, x + 12.0, r.top() + 17.0, tr!("Pokaż dyski", "Show drives"), DIM, 11.0);
        for (s, at) in [
            (tr!("skan", "scan"), 330.0),
            (tr!("wolne", "free"), 450.0),
            (tr!("odczyt", "read"), 560.0),
            (tr!("zapis", "write"), 668.0),
        ] {
            tr(&p, x + at, r.top() + 17.0, s, DIM, 11.0);
        }
        for (i, &d) in list.iter().enumerate() {
            let k = &a.disks[d as usize];
            let row = r4(x + 1.0, r.top() + 32.0 + i as f32 * 30.0, size.x - 2.0, 30.0);
            let re = ui.interact(row, ui.scope_id().with(("d", d)), Sense::click());
            let cb = ui.interact(r4(x + 6.0, row.top(), 28.0, 30.0), ui.scope_id().with(("c", d)), Sense::click());
            re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, k.title()));
            cb.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::Role::CheckBox,
                    true,
                    a.shown().contains(&d),
                    trf!("Pokaż {}", "Show {}", k.letter()),
                )
            });
            if re.hovered() || cb.hovered() {
                fill(&p, row, EDGE);
                over = Some((d, row))
            }
            let cy = row.center().y;
            check(&p, x + 14.0, cy, a.shown().contains(&d));
            ic(&p, if k.d.root.len() > 3 { Ic::Folder } else { Ic::Drive }, x + 43.0, cy, TX, 1.0);
            tm(&p, x + 58.0, cy, &k.title(), WH, 12.0, 160.0);
            let st = if k.job.is_some() {
                tr!("trwa", "running").to_string()
            } else if let Some(t) = &a.trees[d as usize] {
                when(t.scanned_at)
            } else if k.snap {
                tr!("zapisany", "saved").into()
            } else {
                tr!("brak", "none").into()
            };
            tr(&p, x + 330.0, cy, &st, DIM, 11.0);
            tr(&p, x + 450.0, cy, &fmt_size(k.d.free), WH, 12.0);
            let b = a.s.bench.get(&k.d.root).and_then(|b| b.first());
            tr(&p, x + 560.0, cy, &mbs(b.and_then(|b| b.mbs[0])), if b.is_some() { RD } else { GD }, 12.0);
            tr(&p, x + 668.0, cy, &mbs(b.and_then(|b| b.mbs[1])), if b.is_some() { WR } else { GD }, 12.0);
            if cb.clicked() {
                run = Some((Cmd::Toggle(d), false))
            } else if re.clicked() {
                run = Some((Cmd::Only(d), true))
            }
        }
        let y = r.top() + 32.0 + list.len() as f32 * 30.0 + 6.0;
        line(&p, x + 1.0, y, size.x - 2.0);
        for (i, (c, l, key, cmd)) in [
            (Ic::Gauge, tr!("Testuj wydajność dysków…", "Test drive speed…"), "Ctrl+B", Cmd::Page(Page::Bench)),
            (
                Ic::Folder,
                tr!("Dodaj folder albo dysk sieciowy…", "Add folder or network drive…"),
                "",
                Cmd::PickDialog(Pick::Scan),
            ),
            (Ic::Refresh, tr!("Odśwież listę dysków", "Refresh drive list"), "", Cmd::Refresh),
        ]
        .into_iter()
        .enumerate()
        {
            let row = r4(x + 1.0, y + 5.0 + i as f32 * 24.0, size.x - 2.0, 24.0);
            let re = ui.interact(row, ui.scope_id().with(("a", i)), Sense::click());
            re.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, l));
            if re.hovered() {
                fill(&p, row, EDGE)
            }
            ic(&p, c, x + 20.0, row.center().y, TX, 1.0);
            t(&p, x + 36.0, row.center().y, l, TX, 12.0);
            tr(&p, x + 668.0, row.center().y, key, DIM, 11.0);
            if re.clicked() {
                run = Some((cmd, true))
            }
        }
        if let Some((d, row)) = over {
            disk_card(a, &p.with_clip_rect(ui.ctx().content_rect()), pos2(r.right() + 6.0, row.top()), d)
        }
    });
    let (esc, out) = ctx.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, K::Escape),
            m.age > 1 && i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !r.contains(p)),
        )
    });
    let close = run.as_ref().is_some_and(|r| r.1) || esc || out;
    if let Some((c, _)) = run {
        a.cmds.push(c)
    }
    if !close {
        a.menu = Some(m)
    }
}
