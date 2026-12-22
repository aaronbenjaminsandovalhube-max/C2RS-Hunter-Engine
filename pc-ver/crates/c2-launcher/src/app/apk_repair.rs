//! Fix missing's question about files extracted from an APK (the base game
//! or the phone menu overlay) that are gone, different or from an older
//! converter: rebuild them from the assigned APK, choose a folder, or go to
//! Settings. Nothing is built before the player says so.

use super::*;
use crate::apk_repair::{decide, inspect, Decision, Files, Item, Question};
use crate::config::RecipeUse;
use crate::jobs::apk_ui::Rebuilt;
use crate::pick::{Intent, Spec, Want};
use crate::source_text as text;

#[derive(Debug, Clone, Copy)]
enum Answer {
    Rebuild,
    ChooseFolder,
    Settings,
    Cancel,
}

impl Launcher {
    /// Looks at the APK assigned for the base `base_id` (empty: any assigned
    /// APK), off the UI thread, then asks.
    pub(super) fn check_assigned_apk(
        &mut self,
        recipe: PathBuf,
        base_id: String,
        item: Item,
        files: Files,
    ) {
        let paths = self.cfg.apks_for(&recipe, &base_id);
        if let Err(e) = self.job.start_task("Checking your APK", move |_| {
            let assigned = inspect(paths)?;
            let decision = decide(files, &item, &assigned);
            Ok(crate::jobs::Completion::ApkRepair(Box::new(Question {
                recipe,
                item,
                files,
                decision,
            })))
        }) {
            self.ui.note = Some((e, theme::red()));
        }
    }

    /// Why nothing can be built again for the instance `recipe`.
    pub(super) fn why_no_rebuild(&self, recipe: &Path, why: &Decision) -> String {
        match why {
            Decision::ApkGone { apk } if self.cfg.is_instance_apk(recipe, apk) => {
                text::apk_own_gone(apk)
            }
            Decision::ApkGone { apk } => text::apk_repair_gone(apk),
            Decision::ApkDifferent { apk } if self.cfg.is_instance_apk(recipe, apk) => {
                text::APK_OWN_DIFFERENT.into()
            }
            Decision::ApkDifferent { .. } => text::APK_REPAIR_DIFFERENT.into(),
            _ => text::APK_REPAIR_NONE.into(),
        }
    }

    /// The question; whether it has been answered.
    pub(super) fn apk_repair_dialog(&mut self, ctx: &egui::Context, question: &Question) -> bool {
        let recipe = question.recipe.as_path();
        let older = question.files == Files::Older;
        let (message, first) = match &question.decision {
            Decision::Found => return true,
            Decision::Rebuild { .. } if older => (
                text::APK_REPAIR_OLDER.to_string(),
                (Answer::Rebuild, text::APK_REBUILD),
            ),
            _ if older => (
                text::APK_REPAIR_OLDER_NO_APK.to_string(),
                (Answer::Settings, text::APK_OPEN_SETTINGS),
            ),
            Decision::Rebuild { .. } => (
                match question.files {
                    Files::Differ => text::APK_REPAIR_OVERLAY.to_string(),
                    _ => text::APK_REPAIR_NEEDED.to_string(),
                },
                (Answer::Rebuild, text::APK_REBUILD),
            ),
            why => (
                self.why_no_rebuild(recipe, why),
                (Answer::Settings, text::APK_OPEN_SETTINGS),
            ),
        };
        let message = match &question.decision {
            Decision::Rebuild { apk } if self.cfg.is_instance_apk(recipe, apk) => {
                message + &text::apk_own_used(apk)
            }
            _ => message,
        };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("apk-repair-dialog")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new(message).color(theme::text()));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for (a, label) in [
                    first,
                    (Answer::ChooseFolder, text::APK_CHOOSE_FOLDER),
                    (Answer::Cancel, text::APK_CANCEL),
                ] {
                    let size = egui::vec2(130.0, crate::touch::TOUCH);
                    if ui.add(egui::Button::new(label).min_size(size)).clicked() {
                        answer = Some(a);
                    }
                }
            });
        });
        match answer {
            None => return false,
            Some(Answer::Rebuild) => {
                if let Decision::Rebuild { apk } = &question.decision {
                    let (apk, recipe) = (apk.clone(), recipe.to_path_buf());
                    match &question.item {
                        Item::Game { apk: want } => {
                            self.rebuild_from_apk(apk, recipe, want.clone());
                        }
                        Item::Overlay(entry) => self.rebuild_overlay(apk, recipe, entry.clone()),
                    }
                }
            }
            Some(Answer::ChooseFolder) => crate::pick::ask(
                match &question.item {
                    Item::Game { .. } => Intent::RepairFolder(recipe.to_path_buf()),
                    Item::Overlay(e) => Intent::RepairOverlay(recipe.to_path_buf(), e.id.clone()),
                },
                Spec::new(Want::Folder),
            ),
            Some(Answer::Settings) => self.open_source_folders(),
            Some(Answer::Cancel) => {}
        }
        true
    }

    /// The folder chosen for the instance: kept, and Fix missing run again.
    pub(super) fn repair_folder_picked(&mut self, recipe: PathBuf, dir: PathBuf) {
        let game = crate::config::game_root(&dir);
        if !crate::recipe_page::holds_game(&game) {
            self.ui.note = Some((text::not_a_game_folder(&dir), theme::red()));
            return;
        }
        self.use_repaired_game(recipe, game);
    }

    /// `game` is the instance's base game from now on.
    pub(super) fn use_repaired_game(&mut self, recipe: PathBuf, game: PathBuf) {
        self.change_use(&recipe, |u| {
            u.game = Some(game.clone());
            u.base_removed = false;
        });
        self.fix_missing(recipe);
    }

    /// Changes what the launcher keeps for the instance `recipe`, in use or
    /// not, and saves it.
    pub(super) fn change_use(&mut self, recipe: &Path, change: impl Fn(&mut RecipeUse)) {
        let mut u = self
            .cfg
            .remembered(recipe)
            .cloned()
            .unwrap_or_else(|| RecipeUse {
                path: recipe.to_path_buf(),
                ..Default::default()
            });
        u.on = false;
        change(&mut u);
        if let Some(cur) = self.cfg.recipe.as_mut().filter(|r| r.path == recipe) {
            change(cur);
        }
        self.cfg.remember(&u);
        self.save();
    }

    /// Makes the menu overlay `entry` of `recipe` again from `apk`, approved
    /// by the player.
    fn rebuild_overlay(
        &mut self,
        apk: PathBuf,
        recipe: PathBuf,
        entry: Box<c2_mods::recipe::RecipeMod>,
    ) {
        if !self.can_start_operation() {
            return;
        }
        let used = self.cfg.remembered(&recipe);
        let original = used.and_then(|u| u.folders.get(&entry.id).cloned());
        let built = crate::config::data_dir().join("apk-ui");
        let name = setup::apk_folder_name(&apk);
        if let Err(e) =
            self.job
                .start_task("Extracting the phone's menus from your APK", move |job| {
                    crate::jobs::apk_ui::rebuild(job, apk, original, &built, &name, recipe, &entry)
                })
        {
            self.ui.note = Some((e, theme::red()));
        }
    }

    /// The overlay made again is the instance's. One that is not as the
    /// recipe pins it is reported and not asked about again: the same APK
    /// makes the same files.
    pub(super) fn overlay_rebuilt(&mut self, r: Rebuilt) {
        self.change_use(&r.recipe, |u| {
            u.folders.insert(r.id.clone(), r.out.clone());
        });
        match r.differs {
            None => self.fix_missing(r.recipe),
            Some(d) => {
                self.ui.note = Some((text::overlay_still_differs(&r.id, &r.out, &d), theme::red()));
            }
        }
    }

    /// The folder chosen for the menu overlay `id`: kept, and checked by
    /// running Fix missing again.
    pub(super) fn repair_overlay_picked(&mut self, recipe: PathBuf, id: &str, dir: &Path) {
        if !crate::recipe_page::holds_game(dir) {
            self.ui.note = Some((text::not_a_game_folder(dir), theme::red()));
            return;
        }
        self.change_use(&recipe, |u| {
            u.folders.insert(id.to_string(), dir.to_path_buf());
        });
        self.fix_missing(recipe);
    }
}
