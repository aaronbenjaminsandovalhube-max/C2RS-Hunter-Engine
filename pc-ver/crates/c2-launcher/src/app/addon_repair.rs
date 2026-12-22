//! Fix missing's question about animals and weapons imported from an APK
//! that are gone or not as pinned: make them again from the assigned APK.
//! Nothing is built before the player says so.

use super::*;
use crate::apk_repair::addons::{groups, plan, Need, Question};
use crate::apk_repair::{Files, Item};
use crate::jobs::addon_rebuild::Rebuilt;
use crate::source_text as text;
use crate::sources::Title;

impl Launcher {
    /// Looks at the APKs assigned for the games `needs` came from, off the
    /// UI thread, then asks. `older`: the base game's id and APK, when it is
    /// from an older converter.
    pub(super) fn check_addon_apks(
        &mut self,
        recipe: PathBuf,
        needs: Vec<Need>,
        bases: Vec<PathBuf>,
        older: Option<(String, String)>,
    ) {
        let groups = groups(needs, |origin| {
            Title::from_game_id(&origin.game_id)
                .map(|t| self.cfg.apks_for(&recipe, t.base_id()))
                .unwrap_or_default()
        });
        if let Err(e) = self.job.start_task("Checking your APK", move |_| {
            let (builds, refused) = plan(groups)?;
            Ok(crate::jobs::Completion::AddonRepair(Box::new(Question {
                recipe,
                bases,
                builds,
                refused,
                older,
            })))
        }) {
            self.ui.note = Some((e, theme::red()));
        }
    }

    /// Asks about what can be made; why the rest can't is added to Fix
    /// missing's message.
    pub(super) fn addon_apks_checked(&mut self, question: Question) {
        for why in &question.refused {
            self.add_to_note(&self.why_no_rebuild(&question.recipe, why));
        }
        if !question.builds.is_empty() {
            self.ui.dialog = Some(home::Dialog::AddonRepair(question));
        } else if let Some((base_id, apk)) = question.older {
            let item = Item::Game { apk };
            self.check_assigned_apk(question.recipe, base_id, item, Files::Older);
        }
    }

    fn add_to_note(&mut self, line: &str) {
        let before = self.ui.note.take().map(|(n, _)| n + "\n");
        self.ui.note = Some((before.unwrap_or_default() + line, theme::red()));
    }

    /// The question; whether it has been answered.
    pub(super) fn addon_repair_dialog(&mut self, ctx: &egui::Context, question: &Question) -> bool {
        let ids: Vec<&str> = question
            .builds
            .iter()
            .flat_map(|b| b.needs.iter().map(|n| n.entry.id.as_str()))
            .collect();
        let mut message = text::apk_repair_addons(&ids);
        for build in &question.builds {
            if self.cfg.is_instance_apk(&question.recipe, &build.apk) {
                message += &text::apk_own_used(&build.apk);
            }
        }
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("addon-repair-dialog")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new(message).color(theme::text()));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for (yes, label) in [(true, text::APK_REBUILD), (false, text::APK_CANCEL)] {
                    let size = egui::vec2(130.0, crate::touch::TOUCH);
                    if ui.add(egui::Button::new(label).min_size(size)).clicked() {
                        answer = Some(yes);
                    }
                }
            });
        });
        if answer == Some(true) {
            self.rebuild_addons(question.clone());
        }
        answer.is_some()
    }

    fn rebuild_addons(&mut self, q: Question) {
        if !self.can_start_operation() {
            return;
        }
        let mobile = crate::config::data_dir().join("mobile");
        if let Err(e) = self
            .job
            .start_task("Importing from the mobile game", move |job| {
                crate::jobs::addon_rebuild::rebuild(job, q.recipe, &q.builds, &q.bases, &mobile)
            })
        {
            self.ui.note = Some((e, theme::red()));
        }
    }

    /// The add-ons made again are the instance's. Any that is still not as
    /// pinned is reported and not asked about again: the same APK and game
    /// make the same files.
    pub(super) fn addons_rebuilt(&mut self, r: Rebuilt) {
        for p in &r.placed {
            // The whole import folder as one entry is recorded as it is.
            let whole = p.dir.parent() == Some(&crate::config::data_dir().join("mobile"));
            if whole {
                self.cfg.record_origin(&p.dir, &[], &p.origin);
            } else {
                self.record_origins(std::slice::from_ref(&p.dir), &p.origin);
            }
        }
        self.change_use(&r.recipe, |u| {
            for p in &r.placed {
                u.folders.insert(p.id.clone(), p.dir.clone());
            }
        });
        if r.stuck.is_empty() {
            self.fix_missing(r.recipe);
        } else {
            self.ui.note = Some((r.stuck.join("\n"), theme::red()));
        }
    }
}
