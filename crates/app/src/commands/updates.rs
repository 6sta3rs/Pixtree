//! Polecenia aktualizacji.
use crate::commands::*;
use crate::system::update;
use eframe::egui;

impl App {
    pub(crate) fn check_update(&mut self, quiet: bool) {
        use update::State::*;
        if matches!(self.upd, Checking | Installing(..) | Ready(_)) {
            return;
        }
        self.upd = Checking;
        self.bg(move || Msg::Update(quiet, update::check()));
    }
    pub(crate) fn show_updates(&mut self) {
        self.settings_tab = 6;
        self.run(Cmd::Page(Page::Settings))
    }
    pub(crate) fn check_update_now(&mut self) {
        self.run(Cmd::Updates);
        self.check_update(false)
    }
    pub(crate) fn install_update(&mut self) {
        match std::mem::take(&mut self.upd) {
            update::State::Found(n) => {
                self.upd = update::State::Installing(n.build, n.size());
                self.bg(move || Msg::Installed(n.build, update::dir().and_then(|d| update::install(&n, &d))))
            }
            x => self.upd = x,
        }
    }
    pub(crate) fn restart(&mut self) {
        if self.deleting || self.archiving() || self.exec.as_ref().is_some_and(|e| e.report.is_none()) {
            return self.note(
                tr!("Jeszcze pracuję na plikach", "Still working on files"),
                tr!("Uruchom ponownie, gdy skończę.", "Restart when I'm done."),
                true,
            );
        }
        self.s.save();
        match update::restart() {
            Ok(()) => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => self.note(tr!("Aktualizacja", "Update"), &e, true),
        }
    }
}
