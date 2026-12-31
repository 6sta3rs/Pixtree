//! Jedna klatka: kolejność pasów, nakładek i wykonanie zebranych poleceń.
use super::*;
use super::{content::*, footer::*, keys::*, path_bar::*, strip::*, title_bar::*, toast::*};
use crate::{archive, cards};
use crate::{menu, pages, panels};
use eframe::egui::{pos2, Rect, Ui, ViewportCommand};

impl App {
    pub(crate) fn frame(&mut self, ui: &mut Ui) {
        let a = self;
        a.tick();
        let ctx = ui.ctx().clone();
        keys(a, &ctx);
        let r = ctx.content_rect();
        fill(ui.painter(), r, BG);
        a.hover = None;
        title_bar(a, ui, r);
        let full = matches!(a.page, Page::Start | Page::Settings);
        let mut body;
        let mut plan = None;
        if full {
            body = Rect::from_min_max(pos2(r.left(), TITLE + 1.0), r.max);
            pages::draw(a, ui, body)
        } else {
            strip(a, ui, r);
            path_bar(a, ui, r);
            body = Rect::from_min_max(pos2(r.left(), TOP), pos2(r.right(), r.bottom() - FOOT));
            let mut side = body;
            if a.chat_shown() {
                body.max.x -= panels::chat_width(r.width());
                side.min.x = body.max.x
            }
            if a.page == Page::Tree {
                content(a, ui, body)
            } else {
                pages::draw(a, ui, body)
            }
            if a.chat_shown() {
                panels::chat(a, ui, side)
            }
            footer(a, ui, r);
        }
        cards::drag_end(a, &ctx);
        if a.page == Page::Tree && a.s.plan_open && !a.map_full && !panels::pinned(a, body.width()) {
            let mut z = body;
            if a.s.map_open {
                z.max.y -= (body.height() * a.s.map_h).round()
            }
            if a.any_hits() {
                z.max.y -= 48.0
            }
            plan = Some(panels::plan_panel(a, ui, z))
        }
        if a.agents_open && !full {
            panels::agents(a, ui, body)
        }
        panels::import_box(a, ui);
        menu::draw(a, ui);
        if ctx.input(|i| i.viewport().close_requested())
            && (a.deleting || a.archiving() || a.exec.as_ref().is_some_and(|e| e.report.is_none()))
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            a.note(
                tr!("Jeszcze pracuję na plikach", "Still working on files"),
                if a.deleting {
                    tr!(
                        "Zamknij okno, gdy usuwanie albo cofanie się skończy.",
                        "Close the window when deleting or undo finishes."
                    )
                } else if a.archiving() {
                    tr!("Zatrzymaj archiwum albo poczekaj na koniec.", "Stop the archive or wait for it to finish.")
                } else {
                    tr!(
                        "Zatrzymaj wykonywanie planu albo poczekaj na koniec.",
                        "Stop the plan or wait for it to finish."
                    )
                },
                true,
            );
        }
        let mut z = if full { r } else { body };
        if let Some(top) = archive::draw(a, &ctx, z, plan) {
            z.max.y = top
        }
        toast(a, &ctx, z, plan);
        focus_ring(&ctx);
        if !ctx.input(|i| i.viewport().maximized.unwrap_or(false)) {
            edges(ui, r);
            if a.script.is_none() {
                a.s.size = (r.width(), r.height())
            }
        }
        // układ i pokazane dyski zapamiętują się same
        if a.boot.is_none() {
            // dopóki dyski się nie wczytały, układ jest pusty i skasowałby zapamiętany
            a.s.shown = a.shown().iter().map(|&d| a.disks[d as usize].d.root.clone()).collect();
            a.s.lay = a.lay.clone();
        }
        for c in std::mem::take(&mut a.cmds) {
            a.run(c);
            ctx.request_repaint()
        }
    }
}
