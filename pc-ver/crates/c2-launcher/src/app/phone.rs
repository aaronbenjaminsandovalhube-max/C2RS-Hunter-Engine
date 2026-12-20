//! The Android home screen's row for getting the game onto the phone.
use super::*;

impl Launcher {
    /// "Get a game from the PC" (the game screen that downloads it over the
    /// local network, `docs/LAN.md`) while no game is in the app's folder.
    /// Once one is there, the row is hidden: instances are how it is played.
    pub(super) fn phone_game_ui(&mut self, ui: &mut egui::Ui, busy: bool) {
        if crate::phone::installed_game() {
            return;
        }
        panel(ui, |ui| {
            ui.label(RichText::new("Game in the app's folder").color(theme::section()));
            help(ui, crate::touch::NO_GAME_YET.get());
            if ui
                .add_enabled(!busy, egui::Button::new("Get a game from the PC"))
                .clicked()
            {
                self.start_on_phone(None);
            }
        });
        ui.add_space(8.0);
    }
}
