//! Okno przy imporcie planu: części plików już nie ma, pokazać plan bez nich?
use crate::commands::PlanCmd;
use crate::{commands::*, icons::Ic, state::*, widgets::*};
use eframe::egui::{self, Color32, Id, Order, Sense};
use px_plan::Kind;

/// tyle brakujących pozycji na liście, reszta jako „i jeszcze N”
const ROWS: usize = 6;

pub(crate) fn import_box(a: &mut App, ui: &egui::Ui) {
    let Some(i) = &a.import else { return };
    let ctx = ui.ctx().clone();
    let full = ctx.content_rect();
    let n = i.missing.len().min(ROWS);
    let more = i.missing.len() - n;
    let w = 640.0;
    let h = 168.0 + n as f32 * 40.0 + if more > 0 { 20.0 } else { 0.0 };
    let r = r4(full.center().x - w / 2.0, (full.center().y - h / 2.0 - 60.0).max(80.0), w, h);
    let mut cmd = None;
    egui::Area::new(Id::unique("import_box")).order(Order::Foreground).fixed_pos(full.min).constrain(false).show(
        &ctx,
        |ui| {
            ui.allocate_space(full.size());
            // Tab i mysz nie wychodzą poza okno, Esc obsługuje `window::keys`
            ui.ctx().memory_mut(|m| m.set_modal_layer(ui.layer_id()));
            // tło przyciemnione i zablokowane dla kliknięć
            ui.interact(full, Id::unique("import_dim"), Sense::CLICK);
            let p = ui.painter().clone();
            p.rect_filled(full, 0.0, Color32::from_black_alpha(140));
            p.rect(r, 4.0, CARD, egui::Stroke::new(1.0, WH), egui::StrokeKind::Inside);
            ic(&p, Ic::Warn, r.left() + 22.0, r.top() + 22.0, HIT, 1.0);
            tb(
                &p,
                r.left() + 40.0,
                r.top() + 22.0,
                tr!("Części plików z planu już nie ma", "Some files in the plan are gone"),
                WH,
                14.0,
            );
            let all = i.plan.ops.len();
            let k = i.missing.len() as u64;
            t(
                &p,
                r.left() + 14.0,
                r.top() + 50.0,
                &trf!("„{}”: {} z {} pozycji nie da się wykonać.", "“{}”: {} of {} items cannot run.", i.name, k, all),
                TX,
                12.0,
            );
            line(&p, r.left(), r.top() + 68.0, w);
            let mut y = r.top() + 76.0;
            for &m in i.missing.iter().take(ROWS) {
                let o = &i.plan.ops[m];
                let from = |&j: &usize| {
                    let x = &i.plan.ops[j];
                    !matches!(x.kind, Kind::Delete | Kind::NewDir) && px_core::inside(&x.src, &o.src)
                };
                let what = match o.kind {
                    Kind::Delete if i.missing.iter().any(from) => {
                        tr!(
                            "miało być usunięte dopiero po brakującej pozycji",
                            "was to be deleted only after a missing item"
                        )
                    }
                    Kind::Move => tr!("miało być przeniesione", "was to be moved"),
                    Kind::Copy => tr!("miało być skopiowane", "was to be copied"),
                    Kind::Rename => tr!("miała się zmienić nazwa", "was to be renamed"),
                    Kind::Delete => tr!("miało być usunięte", "was to be deleted"),
                    Kind::NewDir => "",
                };
                ic(&p, Ic::Cross, r.left() + 22.0, y + 10.0, RM, 1.0);
                t(&p, r.left() + 40.0, y + 10.0, &elide(&o.src, 12.0, w - 56.0), WH, 12.0);
                t(&p, r.left() + 40.0, y + 27.0, what, DIM, 11.0);
                y += 40.0
            }
            if more > 0 {
                t(&p, r.left() + 40.0, y + 6.0, &trf!("i jeszcze {}", "and {} more", more), DIM, 11.0);
                y += 20.0
            }
            line(&p, r.left(), y + 4.0, w);
            let ok = all - i.missing.len();
            t(
                &p,
                r.left() + 14.0,
                y + 22.0,
                &trf!("{} pozycji jest bez zmian i można je wykonać.", "{} items are unchanged and can run.", ok),
                TX,
                12.0,
            );
            let by = r.bottom() - 44.0;
            if button(
                ui,
                r4(r.left() + 12.0, by, 250.0, 32.0),
                tr!("Pokaż plan bez brakujących", "Show plan without missing"),
                Some(Ic::Check),
                St::Primary,
            ) {
                cmd = Some(PlanCmd::Import(true))
            }
            if button(
                ui,
                r4(r.left() + 270.0, by, 170.0, 32.0),
                tr!("Wczytaj wszystko", "Load everything"),
                None,
                St::Plain,
            ) {
                cmd = Some(PlanCmd::Import(false))
            }
            if button(ui, r4(r.right() - 112.0, by, 100.0, 32.0), tr!("Anuluj", "Cancel"), None, St::Plain) {
                cmd = Some(PlanCmd::ImportCancel)
            }
        },
    );
    if let Some(c) = cmd {
        a.cmds.push(Cmd::Plans(c))
    }
}
