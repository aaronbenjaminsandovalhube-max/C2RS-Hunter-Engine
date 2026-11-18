//! Settings: how much disk the launcher's folders use, and removing the
//! leftovers of failed or interrupted installs (`storage.rs`). Scanning runs
//! on a thread; removal asks first and touches only known leftover names.
use super::*;
use crate::storage::{self, Entry};
use std::sync::mpsc;

/// One scan's result.
pub(super) struct Report {
    data: Vec<Entry>,
    builds: Vec<Entry>,
    leftovers: Vec<Entry>,
}

#[derive(Default)]
pub(super) struct Storage {
    scanning: Option<mpsc::Receiver<Report>>,
    report: Option<Report>,
    confirm: bool,
    note: Option<String>,
}

/// The folders a leftover can sit in: the data folder, its generated-output
/// folders and every configured build output folder.
fn roots(cfg: &Config) -> (PathBuf, Vec<PathBuf>) {
    let data = crate::config::data_dir();
    let mut outs: Vec<PathBuf> = Vec::new();
    let mut add = |p: &Option<PathBuf>| {
        if let Some(p) = p {
            if !outs.contains(p) {
                outs.push(p.clone());
            }
        }
    };
    add(&cfg.windows_out);
    add(&cfg.android_out);
    add(&cfg.three_ds.out);
    add(&cfg.wiiu.out);
    for b in cfg.instance_builds.values() {
        add(&b.windows_out);
        add(&b.android_out);
        add(&b.three_ds.out);
        add(&b.wiiu.out);
    }
    (data, outs)
}

fn scan(data: PathBuf, outs: Vec<PathBuf>) -> Report {
    let mut places = vec![
        data.clone(),
        data.join("mobile"),
        data.join("apk-base"),
        data.join("addons"),
    ];
    places.extend(outs.iter().cloned());
    Report {
        data: storage::data_usage(&data),
        builds: outs
            .iter()
            .map(|p| Entry {
                label: p.display().to_string(),
                bytes: storage::dir_size(p),
                path: p.clone(),
            })
            .collect(),
        leftovers: storage::find_leftovers(&places),
    }
}

impl Launcher {
    fn start_scan(&mut self, ctx: &egui::Context) {
        let (data, outs) = roots(&self.cfg);
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(scan(data, outs));
            ctx.request_repaint();
        });
        self.ui.storage.scanning = Some(rx);
    }

    pub(super) fn storage_panel(&mut self, ui: &mut egui::Ui) {
        panel(ui, |ui| {
            ui.label(RichText::new("Storage").color(theme::section()));
            help(
                ui,
                "How much disk the launcher's folders use. Leftovers are the backups and \
                 half-finished output that a failed or interrupted install or build can leave \
                 behind. Cleaning them removes only those folders; your game folders and saves \
                 are never deleted.",
            );
            if let Some(rx) = &self.ui.storage.scanning {
                match rx.try_recv() {
                    Ok(report) => {
                        self.ui.storage.report = Some(report);
                        self.ui.storage.scanning = None;
                        self.ui.storage.confirm = false;
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => self.ui.storage.scanning = None,
                }
            }
            let scanning = self.ui.storage.scanning.is_some();
            let label = if self.ui.storage.report.is_some() {
                "Rescan"
            } else {
                "Show storage use"
            };
            if ui
                .add_enabled(!scanning, egui::Button::new(label))
                .clicked()
            {
                self.ui.storage.note = None;
                self.start_scan(ui.ctx());
            }
            if scanning {
                ui.label("Measuring…");
            }
            if let Some(note) = &self.ui.storage.note {
                ui.label(RichText::new(note).color(theme::sand()));
            }
            let Some(report) = &self.ui.storage.report else {
                return;
            };
            let rows = |ui: &mut egui::Ui, title: &str, list: &[Entry]| {
                if list.is_empty() {
                    return;
                }
                ui.add_space(4.0);
                ui.label(title);
                for e in list {
                    ui.label(
                        RichText::new(format!("{:>10}  {}", storage::human(e.bytes), e.label))
                            .monospace()
                            .color(theme::path()),
                    );
                }
            };
            rows(ui, "Launcher data", &report.data);
            rows(ui, "Build output folders", &report.builds);
            ui.add_space(4.0);
            if report.leftovers.is_empty() {
                ui.label("No leftovers found.");
                return;
            }
            let total: u64 = report.leftovers.iter().map(|e| e.bytes).sum();
            rows(
                ui,
                &format!("Leftovers ({})", storage::human(total)),
                &report.leftovers,
            );
            if !self.ui.storage.confirm {
                if ui
                    .add_enabled(!self.busy(), egui::Button::new("Clean up leftovers…"))
                    .clicked()
                {
                    self.ui.storage.confirm = true;
                }
            } else {
                ui.label(
                    RichText::new(
                        "Remove the folders listed above? Close any other launcher first: one \
                         may be using them.",
                    )
                    .color(theme::red()),
                );
                ui.horizontal(|ui| {
                    if ui.button("Remove them").clicked() {
                        self.clean_leftovers();
                    }
                    if ui.button("Cancel").clicked() {
                        self.ui.storage.confirm = false;
                    }
                });
            }
        });
    }

    fn clean_leftovers(&mut self) {
        let list = self
            .ui
            .storage
            .report
            .take()
            .map(|r| r.leftovers)
            .unwrap_or_default();
        let (mut freed, mut failed) = (0u64, Vec::new());
        for e in &list {
            match storage::remove_leftover(&e.path) {
                Ok(()) => freed += e.bytes,
                Err(err) => failed.push(format!("{}: {err}", e.path.display())),
            }
        }
        self.ui.storage.confirm = false;
        self.ui.storage.note = Some(if failed.is_empty() {
            format!("Removed {} ({}).", list.len(), storage::human(freed))
        } else {
            format!(
                "Freed {}; could not remove {}",
                storage::human(freed),
                failed.join("; ")
            )
        });
    }
}
