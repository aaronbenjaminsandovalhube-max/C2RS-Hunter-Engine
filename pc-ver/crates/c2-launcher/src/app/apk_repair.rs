//! Fix missing's question about an APK-built base whose extracted files are
//! gone or from an older converter: rebuild them from the assigned APK,
//! choose a folder, or go to Settings. Nothing is built before the player
//! says so.

use super::*;
use crate::apk_repair::{assigned_paths, decide, inspect, Decision, Files, Question};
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
    /// Looks at the APK assigned for the base `base_id` (off the UI thread),
    /// then asks.
    pub(super) fn check_assigned_apk(
        &mut self,
        recipe: PathBuf,
        base_id: String,
        want: String,
        files: Files,
    ) {
        let paths = assigned_paths(&base_id, &self.cfg.sources);
        if let Err(e) = self.job.start_task("Checking your APK", move |_| {
            let assigned = inspect(paths)?;
            let decision = decide(files, &want, &assigned);
            Ok(crate::jobs::Completion::ApkRepair(Box::new(Question {
                recipe,
                want,
                files,
                decision,
            })))
        }) {
            self.ui.note = Some((e, theme::red()));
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
                text::APK_REPAIR_NEEDED.to_string(),
                (Answer::Rebuild, text::APK_REBUILD),
            ),
            Decision::NoApk => (
                text::APK_REPAIR_NONE.to_string(),
                (Answer::Settings, text::APK_OPEN_SETTINGS),
            ),
            Decision::ApkGone { apk } => (
                text::apk_repair_gone(apk),
                (Answer::Settings, text::APK_OPEN_SETTINGS),
            ),
            Decision::ApkDifferent { .. } => (
                text::APK_REPAIR_DIFFERENT.to_string(),
                (Answer::Settings, text::APK_OPEN_SETTINGS),
            ),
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
                    let want = question.want.clone();
                    self.rebuild_from_apk(apk.clone(), recipe.to_path_buf(), want);
                }
            }
            Some(Answer::ChooseFolder) => crate::pick::ask(
                Intent::RepairFolder(recipe.to_path_buf()),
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
        let mut u =
            self.cfg
                .remembered(&recipe)
                .cloned()
                .unwrap_or_else(|| crate::config::RecipeUse {
                    path: recipe.clone(),
                    ..Default::default()
                });
        u.game = Some(game);
        u.base_removed = false;
        u.on = false;
        if let Some(cur) = self.cfg.recipe.as_mut().filter(|r| r.path == recipe) {
            cur.game = u.game.clone();
        }
        self.cfg.remember(&u);
        self.save();
        self.fix_missing(recipe);
    }
}
