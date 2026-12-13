//! The Android home screen's own row: the game installed in the app's folder.
use super::*;

impl Launcher {
    /// "Play the installed game" when there is one, else "Get a game from
    /// the PC" (the game screen that downloads it over the local network,
    /// `docs/LAN.md`).
    pub(super) fn phone_game_ui(&mut self, ui: &mut egui::Ui, busy: bool) {
        let installed = crate::phone::installed_game();
        panel(ui, |ui| {
            ui.label(RichText::new("Game in the app's folder").color(theme::section()));
            if installed {
                help(
                    ui,
                    "The game copied or downloaded into the app's folder, played as it is.",
                );
            } else {
                help(
                    ui,
                    "No game there yet. Build your game for Android in the PC launcher, turn on \
                     Share on my network, and get it here; or copy it into the app's folder.",
                );
            }
            let label = if installed {
                "Play the installed game"
            } else {
                "Get a game from the PC"
            };
            if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                self.start_on_phone(None);
            }
        });
        ui.add_space(8.0);
    }
}
