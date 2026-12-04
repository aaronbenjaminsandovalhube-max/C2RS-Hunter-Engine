//! Game modes > Survival mode: the survival switch and, per instance, how
//! survival is set up (`[settings.rules.survival]` and the starting budget,
//! `c2_mods::rules`), and its waves file.

use super::*;
use c2_formats::rules::{SurvivalAnimals, SurvivalWaves};

impl Launcher {
    /// The survival switch: whether the games' menus (the original menus
    /// and the DHC OS terminal) offer survival, and the instance's survival
    /// setup under it. True when something changed.
    pub(super) fn survival_ui(&mut self, ui: &mut egui::Ui) -> bool {
        ui.label(RichText::new("Game modes").color(theme::section()));
        let phone = self.has_phone_base();
        let mut changed = if phone {
            let mut on = true;
            ui.add_enabled(false, egui::Checkbox::new(&mut on, "Survival mode"));
            ui.label(
                RichText::new("Always on for a game built from your APK.").color(theme::sand()),
            );
            false
        } else {
            ui.checkbox(&mut self.cfg.survival, "Survival mode")
                .changed()
        };
        help(
            ui,
            "Off by default; each instance has its own. On, the game's menus offer survival (the main menu and the DHC OS \
             terminal) on PC, Windows and Android packages, the 3DS and the Wii U. Rebuild console packs \
             after changing it. A standalone game without Mount Ravan or the shotgun holds its \
             survival on its last area with its third weapon. A game built from your APK always \
             offers it.",
        );
        let on = self.cfg.survival || phone;
        ui.add_enabled_ui(on, |ui| {
            ui.indent("survival_setup", |ui| changed |= self.survival_setup_ui(ui));
        });
        changed
    }

    /// Wave source, animals, starting budget and Hardcore survival.
    fn survival_setup_ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        let s = &mut self.cfg.survival_setup;
        ui.horizontal_wrapped(|ui| {
            ui.label("Waves:");
            for (w, name) in [
                (SurvivalWaves::Budget, "Random from a starting budget"),
                (SurvivalWaves::Scripted, "Scripted waves"),
            ] {
                changed |= ui.radio_value(&mut s.waves, w, name).changed();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Animals:");
            for (a, name) in [
                (SurvivalAnimals::Vanilla, "Vanilla"),
                (SurvivalAnimals::Modded, "Modded"),
                (SurvivalAnimals::Both, "Both"),
            ] {
                changed |= ui.radio_value(&mut s.animals, a, name).changed();
            }
        });
        let scripted = s.waves == SurvivalWaves::Scripted;
        ui.horizontal(|ui| {
            ui.label("Starting budget:");
            changed |= ui
                .add_enabled(
                    !scripted,
                    egui::DragValue::new(&mut self.cfg.survival_budget)
                        .range(0..=1_000_000)
                        .speed(10),
                )
                .changed();
            if self.cfg.survival_budget == 0 {
                ui.label(RichText::new("automatic").color(theme::dim()));
            }
        });
        changed |= ui
            .checkbox(&mut self.cfg.survival_setup.hardcore, "Hardcore survival")
            .changed();
        let file = self
            .waves_instance()
            .map(|id| crate::config::survival_waves_file(&id));
        ui.horizontal(|ui| {
            let edit = ui
                .add_enabled(
                    scripted && file.is_some(),
                    egui::Button::new("Edit waves..."),
                )
                .on_disabled_hover_text("For scripted waves of a saved instance.");
            if edit.clicked() {
                if let Some(f) = &file {
                    match crate::config::ensure_waves_file(f) {
                        Ok(f) => ui
                            .ctx()
                            .open_url(egui::OpenUrl::new_tab(format!("file://{}", f.display()))),
                        Err(e) => {
                            self.ui.note = Some((format!("{}: {e}", f.display()), theme::red()));
                        }
                    }
                }
            }
        });
        help(
            ui,
            "Classic survival always follows its own 20 scripted waves of stock animals. These \
             settings are for Modded and Hardcore survival. Waves: bought at random from a \
             starting budget that grows 10% a wave, or the instance's waves file (Edit waves: \
             one wave per line, animals by name, \"Allosaurus x2\" for two; the last wave \
             repeats). Animals: the stock ones, installed ones that are not stock, or both; \
             water animals are never sent. Starting budget: points for the first wave (0: twice \
             the cheapest animal's price, or the mod's own). Hardcore survival adds a night-time \
             survival with the radar and the flashlight; players can still turn it off in the \
             game's options. The waves file is read on PC and in Windows packages; Android, the \
             3DS and the Wii U use the built-in waves, and the consoles keep budget waves from \
             every animal.",
        );
        changed
    }

    /// The instance whose waves file Edit waves opens: the one edited, else
    /// the one in use.
    fn waves_instance(&self) -> Option<String> {
        self.ui
            .recipe_edit
            .as_ref()
            .map(|e| e.recipe.recipe.id.clone())
            .filter(|id| !id.is_empty())
            .or_else(|| self.active_recipe().map(|r| r.id()))
    }

    /// `--offer-survival` when survival is offered (the switch, or a game
    /// built from the APK): `c2-pc play`, Windows packages and `c2-cook`.
    pub(super) fn survival_args(&self) -> Vec<String> {
        if self.cfg.survival || self.has_phone_base() {
            vec!["--offer-survival".into()]
        } else {
            Vec::new()
        }
    }

    /// `--survival-waves FILE` for `c2-pc play` and Windows packages (which
    /// copy it in): survival offered with scripted waves and the instance's
    /// waves file written. Without it the game uses the built-in list.
    pub(super) fn survival_waves_args(&self) -> Vec<String> {
        let file = self
            .active_recipe()
            .filter(|_| !self.survival_args().is_empty())
            .filter(|_| self.cfg.survival_setup.waves == SurvivalWaves::Scripted)
            .map(|r| crate::config::survival_waves_file(&r.id()))
            .filter(|f| f.is_file());
        match file {
            Some(f) => vec!["--survival-waves".into(), f.display().to_string()],
            None => Vec::new(),
        }
    }
}
