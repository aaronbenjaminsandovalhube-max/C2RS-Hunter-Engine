//! The update check's dialogs and its Settings switch (`crate::update`).
//! Nothing is downloaded without a Yes. Android has no setting and no check
//! of its own accord: a button runs one check, a Yes downloads and checks the
//! APK, and Install hands it to the system installer, which asks to confirm.

use std::sync::mpsc::Receiver;
use std::time::Duration;

use eframe::egui::{self, RichText};

use crate::theme;
use crate::update::{self, Release};

/// What a finished update leaves: nothing on the PC (the launcher is
/// replaced), the checked APK on Android.
#[cfg(not(target_os = "android"))]
type Finished = ();
#[cfg(target_os = "android")]
type Finished = std::path::PathBuf;

#[derive(Default)]
pub(super) enum Stage {
    #[default]
    Idle,
    Checking(Receiver<Option<Release>>),
    /// A check the user asked for; it reports "up to date" and errors.
    Manual(Receiver<Result<Option<Release>, String>>),
    Offer(Release),
    Working(Release, Receiver<Result<Finished, String>>),
    /// Android: the APK is downloaded and checked, waiting for Install.
    /// `note`: what the player must do before Install works.
    #[cfg(target_os = "android")]
    Ready {
        version: String,
        apk: std::path::PathBuf,
        note: Option<String>,
    },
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
        // An APK left from an earlier update (installed, or not wanted), and
        // the shared-storage folder earlier versions downloaded it to.
        #[cfg(target_os = "android")]
        {
            if let Some(dir) = update::apk_install::apk_dir() {
                let _ = std::fs::remove_dir_all(dir);
            }
            let _ = std::fs::remove_dir_all(crate::config::data_dir().join("update-apk"));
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
                Ok(Ok(f)) => finished(&r, f),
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
            #[cfg(target_os = "android")]
            Stage::Ready { version, apk, note } => ready(ctx, version, apk, note),
            Stage::Done(v) => notice(
                ctx,
                &if cfg!(target_os = "android") {
                    format!(
                        "Android's installer is open on C2RS v{v}. Confirm the update there: \
                         the app closes while it installs, and its saves and instances stay."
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
                    "C2RS v{} is available. Download it and install it over this app? \
                     Android asks you to confirm the install.",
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

    /// Downloads the APK into the app's internal storage and checks it
    /// against `SHA256SUMS` and the installed app (`update::apk_check`).
    #[cfg(target_os = "android")]
    fn start_install(&mut self, release: Release) -> Stage {
        let Some(dir) = update::apk_install::apk_dir() else {
            return Stage::Failed("the app's own folder is unknown".into());
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let r = release.clone();
        std::thread::spawn(move || {
            let checked = update::download_apk(&update::Https, &r, &dir).and_then(|apk| {
                update::apk_install::check(&apk)?;
                Ok(apk)
            });
            if checked.is_err() {
                let _ = std::fs::remove_dir_all(&dir);
            }
            let _ = tx.send(checked);
        });
        Stage::Working(release, rx)
    }
}

#[cfg(not(target_os = "android"))]
fn finished(release: &Release, (): Finished) -> Stage {
    Stage::Done(release.version().to_string())
}

#[cfg(target_os = "android")]
fn finished(release: &Release, apk: Finished) -> Stage {
    Stage::Ready {
        version: release.version().to_string(),
        apk,
        note: None,
    }
}

/// Android: the checked APK's Install, which opens the system installer
/// (`update::apk_install::hand_off`); Not now deletes it.
#[cfg(target_os = "android")]
fn ready(
    ctx: &egui::Context,
    version: String,
    apk: std::path::PathBuf,
    note: Option<String>,
) -> Stage {
    use update::apk_install::HandOff;
    let mut answer = None;
    modal(ctx, "Update ready", |ui| {
        ui.label(format!(
            "C2RS v{version} is downloaded and checked. Install it now? Android asks you to \
             confirm, and the app's saves and instances stay."
        ));
        if let Some(note) = &note {
            ui.add_space(4.0);
            ui.label(RichText::new(note).color(theme::gold()));
        }
        ui.horizontal(|ui| {
            if ui.button("Install").clicked() {
                answer = Some(true);
            }
            if ui.button("Not now").clicked() {
                answer = Some(false);
            }
        });
    });
    match answer {
        Some(true) => match update::apk_install::hand_off(&apk) {
            Ok(HandOff::Opened) => Stage::Done(version),
            Ok(HandOff::NeedsPermission) => Stage::Ready {
                version,
                apk,
                note: Some(
                    "Android needs your permission first. In the settings that opened, turn on \
                     \"Allow from this source\" for C2RS, come back and press Install again."
                        .into(),
                ),
            },
            Err(e) => Stage::Failed(e),
        },
        Some(false) => {
            if let Some(dir) = apk.parent() {
                let _ = std::fs::remove_dir_all(dir);
            }
            Stage::Idle
        }
        None => Stage::Ready { version, apk, note },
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
