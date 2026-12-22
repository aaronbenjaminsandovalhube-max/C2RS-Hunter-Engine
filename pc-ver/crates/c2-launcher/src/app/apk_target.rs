//! Where a game built from an APK goes. A folder that already has files is
//! never built over: the player is told and picks another, or cancels.

use super::*;
use crate::jobs::ApkTarget;
use crate::pick::{Intent, Spec, Want};
use crate::source_text as text;
use crate::sources::Found;

/// What the build is for.
#[derive(Debug, Clone)]
pub(super) enum BuildFor {
    /// "Build from my APK".
    Base(ApkTarget),
    /// The first-run screen's instance of this APK.
    Instance(Box<Found>),
}

/// A build and the folder it would go into.
#[derive(Debug, Clone)]
pub(super) struct ApkBuild {
    pub(super) apk: PathBuf,
    pub(super) out: PathBuf,
    pub(super) purpose: BuildFor,
}

#[derive(Debug, Clone, Copy)]
enum Answer {
    ChooseFolder,
    Cancel,
}

impl Launcher {
    /// Starts `build` if its folder is absent or empty, else warns.
    pub(super) fn build_apk(&mut self, build: ApkBuild) {
        if crate::apk_repair::is_free(&build.out) {
            self.start_apk_build(build, false);
        } else {
            self.ui.dialog = Some(home::Dialog::ApkFolder(build));
        }
    }

    /// Whether the warning is waiting for an answer.
    pub(super) fn apk_folder_asked(&self) -> bool {
        matches!(self.ui.dialog, Some(home::Dialog::ApkFolder(_)))
    }

    fn start_apk_build(&mut self, build: ApkBuild, chosen: bool) {
        let ApkBuild { apk, out, purpose } = build;
        let (target, instance) = match purpose {
            BuildFor::Base(target) => (target, None),
            BuildFor::Instance(found) => (ApkTarget::Game, Some(*found)),
        };
        let started = self
            .job
            .start_task("Building the game from your APK", move |job| {
                if chosen {
                    job.log(text::apk_building_into(&out));
                }
                crate::jobs::apk_base::build(job, apk, out, target)
            });
        match started {
            Ok(()) => self.ui.sources.making = instance,
            Err(e) => self.ui.note = Some((e, theme::red())),
        }
    }

    /// The warning; whether it has been answered. Choosing a folder answers
    /// nothing yet: it stays until one is picked ([`Self::apk_folder_picked`]).
    pub(super) fn apk_folder_dialog(&mut self, ctx: &egui::Context, build: &ApkBuild) -> bool {
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("apk-folder-dialog")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(
                RichText::new(text::APK_FOLDER_TITLE)
                    .color(theme::sand())
                    .strong(),
            );
            ui.label(RichText::new(text::apk_folder_taken(&build.out)).color(theme::text()));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for (a, label) in [
                    (Answer::ChooseFolder, text::APK_CHOOSE_OTHER_FOLDER),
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
            None => false,
            Some(Answer::ChooseFolder) => {
                crate::pick::ask(Intent::ApkBuildFolder, Spec::new(Want::Folder));
                false
            }
            Some(Answer::Cancel) => {
                self.ui.apk_keep = None;
                if matches!(build.purpose, BuildFor::Instance(_)) {
                    // The other APKs of the first-run screen still wait.
                    self.ui.dialog = None;
                    self.next_apk_instance();
                }
                true
            }
        }
    }

    /// The folder chosen for the waiting build: built into if it is absent or
    /// empty, else asked about again.
    pub(super) fn apk_folder_picked(&mut self, dir: PathBuf) {
        let Some(home::Dialog::ApkFolder(mut build)) = self.ui.dialog.take() else {
            return;
        };
        build.out = dir;
        if !crate::apk_repair::is_free(&build.out) || !self.can_start_operation() {
            self.ui.dialog = Some(home::Dialog::ApkFolder(build));
            return;
        }
        self.start_apk_build(build, true);
        if !self.busy() {
            // It did not start.
            self.ui.apk_keep = None;
        }
    }
}
