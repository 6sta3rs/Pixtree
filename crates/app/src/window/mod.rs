//! Rama okna: co eframe woła w każdej klatce i jak dzielimy okno na pasy.
#[cfg(test)]
mod confirm_tests;
mod content;
mod footer;
mod frame;
mod icon;
mod keys;
mod owner;
mod path_bar;
mod selection_bars;
mod strip;
#[cfg(test)]
mod tests;
mod title_bar;
mod toast;

pub(crate) use icon::icon;
pub(crate) use toast::seat;

use crate::system::update;
use crate::{commands::*, model::*, state::*, widgets::*};
use eframe::egui::{self, Ui};
use std::sync::atomic::Ordering::Relaxed;

pub(crate) const TITLE: f32 = 30.0;
pub(crate) const STRIP: f32 = 92.0;
pub(crate) const TOP: f32 = 123.0;
pub(crate) const FOOT: f32 = 24.0;
impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(mut s) = self.script.take() {
            s.busy = self.boot.is_some()
                || self.deleting
                || self.archiving()
                || self.disks.iter().any(|d| d.job.is_some())
                || self.dupjob.is_some()
                || self.bench.is_some()
                || matches!(self.upd, update::State::Checking | update::State::Installing(..))
                || self.exec.as_ref().is_some_and(|e| e.report.is_none());
            s.input(ctx, raw);
            self.script = Some(s);
        }
    }
    fn ui(&mut self, ui: &mut Ui, _f: &mut eframe::Frame) {
        let t0 = std::time::Instant::now();
        self.frame(ui);
        if let Some(s) = &mut self.script {
            s.frames.push(t0.elapsed().as_secs_f32() * 1e3)
        }
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        for d in &self.disks {
            if let Some(j) = &d.job {
                j.p.cancel.store(true, Relaxed)
            }
        }
        if let Some(b) = &self.bench {
            b.p.cancel.store(true, Relaxed);
            std::thread::sleep(std::time::Duration::from_millis(400))
        }
        self.s.save()
    }
}
