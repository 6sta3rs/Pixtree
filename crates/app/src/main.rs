#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Okno programu: pasek tytułu, dyski, ścieżka, panele i stopka.
#[macro_use]
extern crate px_core;
mod cards;
mod commands;
mod icons;
mod map;
mod menu;
mod model;
mod pages;
mod panels;
mod panes;
mod planning;
mod state;
mod system;
mod tree;
mod widgets;
mod window;
mod work;

use eframe::egui::{vec2, ViewportBuilder};
use state::{App, Settings};
use system::script;

fn main() -> eframe::Result {
    let s = Settings::load();
    // przed pierwszym napisem
    px_core::lang::set(s.lang);
    let script = script::Script::load();
    let size = if script.is_some() { (1440.0, 900.0) } else { s.size };
    let o = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("pixtree")
            .with_inner_size(vec2(size.0, size.1))
            .with_min_inner_size(vec2(900.0, 560.0))
            .with_decorations(false)
            .with_icon(window::icon()),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "pixtree",
        o,
        Box::new(|cc| Ok(Box::new(App::new(cc, std::env::args().skip(1).collect(), script)))),
    )
}
