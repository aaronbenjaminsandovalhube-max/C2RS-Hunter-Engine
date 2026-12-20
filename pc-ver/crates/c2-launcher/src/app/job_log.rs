//! The current job's log: one line in the main window, with the whole log
//! behind Show log or popped out into its own window.

use eframe::egui::{self, RichText};

use crate::jobs::Job;
use crate::theme;

/// The current job as one line (what it is, how it went and its newest
/// line), with its whole log behind Show log. A failed job opens its log.
/// Popped out, the log is in its own window and only the line stays here.
pub(super) fn log_panel(ui: &mut egui::Ui, job: &Job, pop_out: &mut bool) {
    let failed = job.result() == Some(false);
    let id = ui.make_persistent_id(("job-log-open", job.serial));
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(failed);
    let lines = job.lines();
    ui.horizontal(|ui| {
        match job.result() {
            None => {
                ui.spinner();
            }
            Some(true) => {
                ui.label(RichText::new("Done").color(theme::text()));
            }
            Some(false) => {
                ui.label(RichText::new("Failed").color(theme::red()));
            }
        }
        ui.label(RichText::new(&job.title).color(theme::sand()).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button(if *pop_out {
                    "Dock"
                } else {
                    crate::touch::LOG_WINDOW.get()
                })
                .clicked()
            {
                *pop_out = !*pop_out;
            }
            if !lines.is_empty() && !*pop_out {
                let label = if open { "Hide log" } else { "Show log" };
                if ui.small_button(label).clicked() {
                    open = !open;
                    // Only the player's choice is kept: until then the log
                    // follows the result, which arrives while it shows.
                    ui.data_mut(|d| d.insert_temp(id, open));
                }
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                if let Some(last) = lines.last().filter(|_| !open || *pop_out) {
                    ui.add(egui::Label::new(RichText::new(last).color(theme::dim())).truncate());
                }
            });
        });
    });
    if open && !*pop_out {
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .max_height(160.0)
            .show(ui, |ui| {
                for l in lines {
                    ui.label(RichText::new(l).monospace().size(12.0));
                }
            });
    }
}

fn job_status(job: &Job) -> (&'static str, egui::Color32) {
    match job.result() {
        None => ("working...", theme::gold()),
        Some(true) => ("done", theme::text()),
        Some(false) => ("failed", theme::red()),
    }
}

fn export_log(job: &Job) -> Result<(), String> {
    let Some(path) = crate::pick::FileDialog::new()
        .add_filter("Log file", &["log", "txt"])
        .set_file_name("c2rs-launcher.log")
        .save_file()
    else {
        return Ok(());
    };
    let text = job.lines().join("\n");
    std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

pub(super) fn log_popout_window(
    ctx: &egui::Context,
    job: &Job,
    open: &mut bool,
    note: &mut Option<(String, egui::Color32)>,
) {
    if !*open {
        return;
    }
    let id = egui::ViewportId::from_hash_of("launcher-log-popout");
    let builder = egui::ViewportBuilder::default()
        .with_title("Launcher Log")
        .with_inner_size([780.0, 500.0]);
    ctx.show_viewport_immediate(id, builder, |ui, _class| {
        if ui.ctx().input(|i| i.viewport().close_requested()) {
            *open = false;
            return;
        }
        egui::CentralPanel::default().show(ui, |ui| {
            let (status, col) = job_status(job);
            ui.horizontal(|ui| {
                ui.label(RichText::new(&job.title).color(theme::sand()).strong());
                ui.label(RichText::new(status).color(col));
                if job.result().is_none() {
                    ui.spinner();
                }
                ui.separator();
                if ui.button("Export log...").clicked() {
                    if let Err(e) = export_log(job) {
                        *note = Some((e, theme::red()));
                    }
                }
                if ui.button("Copy all").clicked() {
                    ui.ctx().copy_text(job.lines().join("\n"));
                }
                if ui.button("Dock").clicked() {
                    *open = false;
                }
            });
            ui.separator();
            let mut text = job.lines().join("\n");
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut text)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                });
        });
    });
}
