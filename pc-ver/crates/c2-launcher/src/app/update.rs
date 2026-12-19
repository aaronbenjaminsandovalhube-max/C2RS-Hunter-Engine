//! The update check's dialogs and its Settings switch (`crate::update`).
//! Nothing is downloaded without a Yes. Android has no setting and no check
//! of its own accord: a button runs one check, and a Yes downloads the APK.

use std::sync::mpsc::Receiver;
use std::time::Duration;

use eframe::egui::{self, RichText};

use crate::theme;
use crate::update::{self, Release};

#[derive(Default)]
pub(super) enum Stage {
    #[default]
    Idle,
    Checking(Receiver<Option<Release>>),
    /// A check the user asked for; it reports "up to date" and errors.
    Manual(Receiver<Result<Option<Release>, String>>),
    Offer(Release),
    Working(Release, Receiver<Result<(), String>>),
    UpToDate,
    Done(String),
    Failed(String),
}

impl Stage {
    /// Cleans up after an earlier update and starts the check when it is on.
    pub(super) fn at_start(enabled: bool) -> Self {
        #[cfg(not(target_os = "android"))]
        if let Ok(exe) = std::env::current_exe() {
            update::remove_old_copy(&exe);
        }
        update::spawn_check(enabled).map_or(Stage::Idle, Stage::Checking)
    }
}

impl super::Launcher {
    /// The "Check for updates" switch.
    pub(super) fn updates_ui(&mut self, ui: &mut egui::Ui) {
        if super::panel(ui, |ui| {
            ui.label(RichText::new("Updates").color(theme::section()));
            let mut changed = false;
            if update::auto_check_allowed() {
                changed = ui
                    .checkbox(&mut self.cfg.check_updates, "Check for updates")
                    .changed();
                super::help(
                    ui,
                    "Off by default. On, the launcher asks GitHub for the latest release when \
                     it starts (no personal data is sent) and offers a newer one. Nothing is \
                     downloaded unless you say Yes.",
                );
            }
            let idle = matches!(self.update, Stage::Idle);
            if ui
                .add_enabled(idle, egui::Button::new("Check for updates now"))
                .clicked()
            {
                self.update = Stage::Manual(update::spawn_check_now());
            }
            changed
        }) {
            self.save();
        }
    }

    pub(super) fn update_dialog(&mut self, ctx: &egui::Context) {
        let stage = std::mem::take(&mut self.update);
        self.update = match stage {
            Stage::Checking(rx) => match rx.try_recv() {
                Ok(Some(r)) => Stage::Offer(r),
                Ok(None) | Err(std::sync::mpsc::TryRecvError::Disconnected) => Stage::Idle,
                Err(_) => {
                    ctx.request_repaint_after(Duration::from_millis(500));
                    Stage::Checking(rx)
                }
            },
            Stage::Manual(rx) => match rx.try_recv() {
                Ok(Ok(Some(r))) => Stage::Offer(r),
                Ok(Ok(None)) => Stage::UpToDate,
                Ok(Err(e)) => Stage::Failed(format!("The check failed: {e}")),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Stage::Failed("the check stopped unexpectedly".into())
                }
                Err(_) => {
                    ctx.request_repaint_after(Duration::from_millis(500));
                    Stage::Manual(rx)
                }
            },
            Stage::Working(r, rx) => match rx.try_recv() {
                Ok(Ok(())) => Stage::Done(r.version().to_string()),
                Ok(Err(e)) => Stage::Failed(e),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Stage::Failed("the update stopped unexpectedly".into())
                }
                Err(_) => {
                    ctx.request_repaint_after(Duration::from_millis(500));
                    Stage::Working(r, rx)
                }
            },
            other => other,
        };
        if self.ui.dialog.is_some() {
            return;
        }
        let stage = std::mem::take(&mut self.update);
        self.update = match stage {
            Stage::Offer(r) => self.offer(ctx, r),
            Stage::Working(r, rx) => {
                modal(ctx, "Updating", |ui| {
                    ui.label("Downloading and checking the update...");
                });
                Stage::Working(r, rx)
            }
            Stage::UpToDate => notice(ctx, "C2RS is up to date.", Stage::UpToDate),
            Stage::Done(v) => notice(
                ctx,
                &if cfg!(target_os = "android") {
                    format!(
                        "The C2RS v{v} APK is downloaded and checked. Installing it from the \
                         app is not available yet; get it from the release page."
                    )
                } else {
                    format!("C2RS v{v} is installed. Restart the launcher to use it.")
                },
                Stage::Done(v),
            ),
            Stage::Failed(e) => notice(
                ctx,
                &format!("The update failed; the current launcher is kept.\n{e}"),
                Stage::Failed(e),
            ),
            other => other,
        };
    }

    fn offer(&mut self, ctx: &egui::Context, release: Release) -> Stage {
        let mut answer = None;
        modal(ctx, "Update available", |ui| {
            if cfg!(target_os = "android") {
                ui.label(format!(
                    "C2RS v{} is available. Download the APK now?",
                    release.version()
                ));
                ui.hyperlink_to("Release page", &release.page);
            } else {
                ui.label(format!(
                    "C2RS v{} is available. Download and replace the launcher now?",
                    release.version()
                ));
            }
            ui.horizontal(|ui| {
                if ui.button("Yes").clicked() {
                    answer = Some(true);
                }
                if ui.button("No").clicked() {
                    answer = Some(false);
                }
            });
        });
        match answer {
            Some(true) => self.start_install(release),
            Some(false) => Stage::Idle,
            None => Stage::Offer(release),
        }
    }

    #[cfg(not(target_os = "android"))]
    fn start_install(&mut self, release: Release) -> Stage {
        let Ok(exe) = std::env::current_exe() else {
            return Stage::Failed("the launcher's own path is unknown".into());
        };
        let scratch = crate::config::data_dir().join("update-tmp");
        let (tx, rx) = std::sync::mpsc::channel();
        let r = release.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::install(
                &update::Https,
                &r,
                cfg!(windows),
                &scratch,
                &exe,
            ));
        });
        Stage::Working(release, rx)
    }

    #[cfg(target_os = "android")]
    fn start_install(&mut self, release: Release) -> Stage {
        let dir = crate::config::data_dir().join("update-apk");
        let (tx, rx) = std::sync::mpsc::channel();
        let r = release.clone();
        std::thread::spawn(move || {
            let _ = tx.send(update::download_apk(&update::Https, &r, &dir).map(|_| ()));
        });
        Stage::Working(release, rx)
    }
}

fn modal(ctx: &egui::Context, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Modal::new(egui::Id::unique("update-dialog")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.label(RichText::new(title).color(theme::gold()).strong());
        ui.add_space(6.0);
        body(ui);
    });
}

/// A message with an OK; `keep` stays until it is pressed.
fn notice(ctx: &egui::Context, text: &str, keep: Stage) -> Stage {
    let mut ok = false;
    modal(ctx, "Update", |ui| {
        ui.label(text);
        ok = ui.button("OK").clicked();
    });
    if ok {
        Stage::Idle
    } else {
        keep
    }
}
