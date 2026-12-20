//! Before a 3DS build: which missions the 3DS plan leaves out. `c2-cook` is
//! run for each pack with `--skip-list-only` (the same rule the real build
//! applies, so the two always agree); a list that is not empty is shown with
//! the choice to build without those missions or cancel.
use super::*;
use crate::jobs::Job;
use crate::skip_list::{self, Next, SkippedMission};

/// The check in progress, then the question, holding the build's steps.
pub(super) struct Probe {
    state: State,
    steps: Vec<Step>,
    title: String,
}

enum State {
    Running { job: Job, files: Vec<PathBuf> },
    Asking(Vec<SkippedMission>),
}

impl Launcher {
    /// Runs the check (`probe`: the build's steps up to its last pack, with
    /// the cooker only listing), then starts `steps`.
    pub(super) fn probe_then_build(
        &mut self,
        title: String,
        steps: Vec<Step>,
        probe: Vec<Step>,
        files: Vec<PathBuf>,
    ) {
        if files.is_empty() {
            self.start_job(title, steps);
            return;
        }
        let job = Job::start("Checking the missions for the 3DS", probe);
        self.ui.skip_probe = Some(Probe {
            state: State::Running { job, files },
            steps,
            title,
        });
    }

    /// Waits out the check (tests): the build starts as the question would
    /// have been answered "no skips".
    #[cfg(test)]
    pub(super) fn settle_probe(&mut self) {
        let ctx = egui::Context::default();
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while matches!(
            self.ui.skip_probe.as_ref().map(|p| &p.state),
            Some(State::Running { .. })
        ) {
            assert!(std::time::Instant::now() < until, "the check never ended");
            self.skip_probe_ui(&ctx);
            std::thread::yield_now();
        }
    }

    pub(super) fn skip_probe_ui(&mut self, ctx: &egui::Context) {
        let Some(p) = self.ui.skip_probe.as_mut() else {
            return;
        };
        if let State::Running { job, files } = &p.state {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            let Some(_ok) = job.result() else {
                return;
            };
            // A check that failed leaves its list unread: the build itself
            // reports why.
            let mut all = Vec::new();
            for f in files {
                if let Ok(text) = std::fs::read_to_string(f) {
                    skip_list::merge(&mut all, skip_list::parse(&text));
                }
                let _ = std::fs::remove_file(f);
            }
            match skip_list::next(&all) {
                Next::Build => {
                    if let Some(p) = self.ui.skip_probe.take() {
                        self.start_job(p.title, p.steps);
                    }
                    return;
                }
                Next::Ask => p.state = State::Asking(all),
            }
        }
        let State::Asking(list) = &p.state else {
            return;
        };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("skipped-missions-modal")).show(ctx, |ui| {
            ui.set_width(480.0);
            ui.label(
                RichText::new(format!(
                    "{} mission(s) will not be in the 3DS build",
                    list.len()
                ))
                .color(theme::sand())
                .strong(),
            );
            help(
                ui,
                "The 3DS memory plan cannot hold them. PC and Android keep them; they do not \
                 appear in the 3DS Missions list.",
            );
            egui::ScrollArea::vertical()
                .max_height(260.0)
                .show(ui, |ui| {
                    for m in list {
                        ui.label(
                            RichText::new(format!("{} on {}", m.title, m.area))
                                .color(theme::gold()),
                        );
                        help(ui, &m.reason);
                    }
                });
            ui.horizontal(|ui| {
                if ui.button("Build without them").clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if let Some(go) = answer {
            {
                if let Some(p) = self.ui.skip_probe.take() {
                    if go {
                        self.start_job(p.title, p.steps);
                    }
                }
            }
        }
    }
}
