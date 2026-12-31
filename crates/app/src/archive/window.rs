//! Małe okno dla menu Windows. Nie wczytuje ani nie zapisuje planu i ustawień, więc działa też obok otwartego programu.
use super::{card::WIDTH, *};
use crate::system::script::Script;
use eframe::egui::{vec2, Context, RawInput, Ui, ViewportBuilder, ViewportCommand};
use std::time::Duration;

struct Small {
    a: Archive,
    script: Option<Script>,
    height: f32,
    closing: bool,
}
/// `--compress ścieżka` albo `--extract ścieżka` z menu Windows; None, gdy to zwykły start programu.
pub(crate) fn from_explorer(args: &[String]) -> Option<eframe::Result> {
    let (extract, path) = match args {
        [f, p] if f == "--compress" => (false, p),
        [f, p] if f == "--extract" => (true, p),
        _ => return None,
    };
    px_agent::set_language();
    let a = Archive::new([(full(path), extract)].into())?;
    let height = a.height();
    let o = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("pixtree")
            .with_inner_size(vec2(WIDTH, height))
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(crate::window::icon()),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    let make = move |cc: &eframe::CreationContext| {
        fonts(&cc.egui_ctx);
        Ok(Box::new(Small { a, script: Script::load(), height, closing: false }) as Box<dyn eframe::App>)
    };
    Some(eframe::run_native("pixtree", o, Box::new(make)))
}
/// Pełna ścieżka zostaje taka, jaką podał Windows: normalizacja zamieniłaby „raport.” na „raport”, czyli na inny plik.
fn full(p: &str) -> String {
    if std::path::Path::new(p).is_absolute() {
        return p.into();
    }
    std::path::absolute(p).map_or(p.into(), |p| p.to_string_lossy().into_owned())
}
impl eframe::App for Small {
    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut RawInput) {
        if let Some(s) = &mut self.script {
            s.busy = self.a.runs();
            s.input(ctx, raw)
        }
    }
    fn ui(&mut self, ui: &mut Ui, _f: &mut eframe::Frame) {
        self.a.poll();
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) && self.a.runs() {
            // niedokończony plik ma zniknąć, zanim zniknie program
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.a.stop();
            self.closing = true
        }
        let h = self.a.height();
        if h != self.height {
            self.height = h;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(WIDTH, h)))
        }
        if self.a.card(ui, ctx.content_rect(), 0).is_some() || self.closing && !self.a.runs() {
            ctx.send_viewport_cmd(ViewportCommand::Close)
        }
        focus_ring(&ctx);
        if self.a.runs() || self.script.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100))
        }
    }
}

#[cfg(test)]
#[test]
fn full_path_is_not_changed() {
    for p in [r"C:\cold-storage\raport.", r"C:\cold-storage\raport ", r"\\?\C:\cold-storage\nul"] {
        assert_eq!(full(p), p)
    }
    assert!(full("raport.txt").ends_with(r"\raport.txt") && full("raport.txt").contains(':'));
}
