#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Okno programu: pasek tytułu, dyski, ścieżka, panele i stopka.
#[macro_use]
extern crate px_core;
mod archive;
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

/// Blokada na czas działania okna; None, gdy inne okno używa tych samych danych.
fn only_window() -> Option<Option<std::fs::File>> {
    let f = px_core::data_dir().join("okno.lock");
    // bez pliku blokady (np. pełny dysk) lepiej działać niż nie wstać
    let Ok(f) = std::fs::File::options().create(true).truncate(false).write(true).open(f) else { return Some(None) };
    // po aktualizacji albo zgodzie administratora poprzednie okno jeszcze się zamyka
    for _ in 0..50 {
        match f.try_lock() {
            Ok(()) => return Some(Some(f)),
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(_) => return Some(None),
        }
    }
    None
}
fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    // z menu Windows: osobne małe okno, więc bez blokady, planu i ustawień
    if let Some(r) = archive::from_explorer(&args) {
        return r;
    }
    let s = Settings::load().0;
    // przed pierwszym napisem
    px_core::lang::set(s.lang);
    let Some(_lock) = only_window() else {
        rfd::MessageDialog::new()
            .set_title("pixtree")
            .set_description(tr!(
                "pixtree jest już otwarty. Dwa okna naraz nadpisywałyby sobie plan i ustawienia.",
                "pixtree is already open. Two windows would overwrite each other's plan and settings."
            ))
            .show();
        return Ok(());
    };
    px_plan::mend_explorer();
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
    eframe::run_native("pixtree", o, Box::new(move |cc| Ok(Box::new(App::new(cc, args, script)))))
}
