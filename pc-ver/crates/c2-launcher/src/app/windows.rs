//! Windows packaging options.
use super::*;

impl Launcher {
    pub(super) fn windows_tab(&mut self, ui: &mut egui::Ui) {
        heading(ui, "Windows package");
        help(
            ui,
            "Build a saved instance as a portable folder with c2-pc.exe and its game data. Supply \
             the Windows release c2-pc.exe in the tools folder (Settings); on Linux, c2-pc is \
             also needed to merge the instance.",
        );
        ui.label(self.cfg.windows_out.as_ref().map_or_else(
            || "Output folder: not set".into(),
            |p| p.display().to_string(),
        ));
        if ui.button("Choose output folder…").clicked() {
            if let Some(p) = crate::pick::FileDialog::new().pick_folder() {
                self.cfg.windows_out = Some(p);
                self.save();
            }
        }
        let blocker = self.build_blocker(self.cfg.windows_out.is_some());
        let ready = blocker.is_none();
        if ui
            .add_enabled(ready, egui::Button::new("Build Windows package"))
            .clicked()
        {
            self.build_windows();
        }
        if let Some(why) = blocker {
            ui.label(RichText::new(why).color(theme::dim()));
        }
        help(ui, "The output contains a folder named after the instance. Rebuilding replaces that generated folder, so keep personal files elsewhere. Copy the entire folder to Windows and double-click c2-pc.exe. Game data is supplied by you, separately from the engine download.");
    }
}
