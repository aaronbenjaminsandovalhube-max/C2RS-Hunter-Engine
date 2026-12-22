//! An APK chosen by hand for an instance: whether it becomes the one in
//! Settings, for every instance, or is used for this one only. Asked before
//! anything is made from it; the answer is kept once that has worked.

use super::*;
use crate::source_text as text;
use crate::sources::Title;

/// What an APK was chosen for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Making {
    /// The instance's base game.
    BaseGame,
    /// Its animals and weapons, as add-ons.
    AddOns,
    /// The phone's menus, as an overlay of it.
    MenuOverlay,
}

/// An APK chosen by hand, waiting for the answer.
#[derive(Debug, Clone)]
pub(super) struct Chosen {
    apk: PathBuf,
    recipe: PathBuf,
    making: Making,
}

/// The answer, while the APK is being read.
pub(super) struct Keep {
    pub(super) recipe: PathBuf,
    pub(super) only_here: bool,
}

impl Launcher {
    /// An APK the player chose or dropped for the instance at hand. The one
    /// in Settings already needs no answer.
    pub(super) fn apk_chosen(&mut self, apk: PathBuf, making: Making) {
        if !self.can_start_operation() {
            return;
        }
        let editing = self.ui.recipe_edit.as_ref().map(|e| &e.path);
        let shown = self.ui.recipe_page.as_ref().map(|p| &p.path);
        let recipe = match making {
            Making::MenuOverlay => self.active_recipe().map(|r| &r.path),
            Making::BaseGame | Making::AddOns => editing.or(shown),
        };
        let Some(recipe) = recipe.cloned() else {
            self.ui.note = Some(("Choose a saved instance first.".into(), theme::red()));
            return;
        };
        let chosen = Chosen {
            apk,
            recipe,
            making,
        };
        let mut apks = Title::ALL.into_iter().filter(|t| t.is_apk());
        if apks.any(|t| self.cfg.sources.path(t) == Some(&chosen.apk)) {
            self.make_from(chosen, false);
        } else {
            self.ui.dialog = Some(home::Dialog::ApkUse(chosen));
        }
    }

    /// The question; whether it has been answered.
    pub(super) fn apk_use_dialog(&mut self, ctx: &egui::Context, chosen: &Chosen) -> bool {
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("apk-use-dialog")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(
                RichText::new(text::APK_USE_TITLE)
                    .color(theme::sand())
                    .strong(),
            );
            ui.label(RichText::new(chosen.apk.display().to_string()).color(theme::path()));
            help(ui, text::APK_USE_HELP);
            ui.add_space(8.0);
            for (only_here, label) in [
                (Some(false), text::APK_USE_SETTINGS),
                (Some(true), text::APK_USE_INSTANCE),
                (None, text::APK_CANCEL),
            ] {
                let size = egui::vec2(300.0, crate::touch::TOUCH);
                if ui.add(egui::Button::new(label).min_size(size)).clicked() {
                    answer = Some(only_here);
                }
            }
        });
        if let Some(Some(only_here)) = answer {
            self.make_from(chosen.clone(), only_here);
        }
        answer.is_some()
    }

    fn make_from(&mut self, chosen: Chosen, only_here: bool) {
        self.ui.apk_keep = Some(Keep {
            recipe: chosen.recipe,
            only_here,
        });
        match chosen.making {
            Making::BaseGame => self.base_from_apk(chosen.apk, ApkTarget::Recipe),
            Making::AddOns => self.import_apk(chosen.apk),
            Making::MenuOverlay => self.ui_overlay_from_apk(chosen.apk),
        }
        if !self.busy() && !self.apk_folder_asked() {
            // It did not start.
            self.ui.apk_keep = None;
        }
    }

    /// `apk`, of the game `game_id`, has been read: kept as the player
    /// answered. Nothing is kept when nothing was asked.
    pub(super) fn keep_chosen_apk(&mut self, apk: &Path, game_id: &str) {
        let keep = self.ui.apk_keep.take();
        let Some((keep, title)) = keep.zip(Title::from_game_id(game_id)) else {
            return;
        };
        if keep.only_here {
            self.cfg.keep_instance_apk(&keep.recipe, title, apk);
        } else {
            self.cfg.sources.remember(title, apk);
            self.cfg.forget_instance_apk(&keep.recipe, title);
        }
        self.save();
    }
}
