//! The phone's file chooser: the browser (`browser.rs`) drawn as a page of
//! touch rows. It stands in for the system dialogs the Android build lacks.
//! It lists only the app's files folder and Download, so it needs no
//! storage permission. Built everywhere so the host compiles it; only the
//! Android launcher opens it.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};

use crate::browser::{self, Browser, Want};
use crate::pick::{Intent, Spec};
use crate::theme;

/// Where the phone keeps downloads.
pub const DOWNLOAD: &str = "/sdcard/Download";

/// The app's files folder: the parent of the launcher's data folder
/// (`files/c2rs`), where the game app keeps its own files.
pub fn files_dir() -> PathBuf {
    let data = crate::config::data_dir();
    data.parent().map_or(data.clone(), Path::to_path_buf)
}

/// What the chooser answers: the picks, or none when it is cancelled.
pub enum Done {
    Picked(Intent, Vec<PathBuf>),
    /// The system file picker, for the same request.
    Storage(Intent, Spec),
    Cancelled,
}

pub struct Chooser {
    intent: Intent,
    spec: Spec,
    title: String,
    browser: Browser,
}

impl Chooser {
    pub fn open(intent: Intent, spec: Spec) -> Self {
        let files = files_dir();
        // The folders a player copies into over USB are made for them.
        for d in ["c2rs/import", "game", "addons"] {
            let _ = std::fs::create_dir_all(files.join(d));
        }
        let roots = browser::roots(&files, Path::new(DOWNLOAD));
        let title = match (spec.want, spec.exts) {
            (Want::File, [e, ..]) => format!("Choose a .{e} file"),
            (Want::File, []) => "Choose a file".into(),
            (Want::Folder, _) => "Choose a folder".into(),
            (Want::Folders, _) => "Choose folders".into(),
        };
        let browser = Browser::new(roots, spec.want, spec.exts, spec.start.as_deref());
        Self {
            intent,
            spec,
            title,
            browser,
        }
    }

    /// Draws the page; the answer, once there is one.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Option<Done> {
        let mut done = None;
        let mut go: Option<PathBuf> = None;
        let mut tick: Option<PathBuf> = None;
        let (mut up, mut refresh) = (false, false);
        let b = &self.browser;
        ui.label(
            RichText::new(&self.title)
                .size(20.0)
                .color(theme::section()),
        );
        // The real path, so a player knows where to copy files to.
        match b.cwd() {
            Some(c) => ui.label(RichText::new(c.display().to_string()).color(theme::path())),
            None => ui.label(RichText::new("Choose where to look.").color(theme::dim())),
        };
        let h = 48.0;
        let w = ui.available_width();
        ui.horizontal(|ui| {
            let b2 = |t: &str| egui::Button::new(t).min_size(egui::vec2(96.0, h));
            if ui.add_enabled(b.cwd().is_some(), b2("Up")).clicked() {
                up = true;
            }
            if ui.add_enabled(b.cwd().is_some(), b2("Refresh")).clicked() {
                refresh = true;
            }
            if ui.add(b2("Cancel")).clicked() {
                done = Some(Done::Cancelled);
            }
        });
        if self.spec.want == Want::File {
            let btn = egui::Button::new("Pick a file from storage...").min_size(egui::vec2(w, h));
            if ui.add(btn).clicked() {
                done = Some(Done::Storage(self.intent.clone(), self.spec.clone()));
            }
        }
        if b.want != Want::File {
            let n = b.selected.len();
            let label = match n {
                0 => "Use this folder".to_string(),
                n => format!("Use {n} selected"),
            };
            let ok = !b.use_folder().is_empty();
            let btn = egui::Button::new(RichText::new(label).strong()).min_size(egui::vec2(w, h));
            if ui.add_enabled(ok, btn).clicked() {
                done = Some(Done::Picked(self.intent.clone(), b.use_folder()));
            }
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                // The rows' width inside the scroll bar, not the page's.
                let w = ui.available_width();
                match b.cwd() {
                    None => {
                        for r in &b.roots {
                            let tag = if r.read_only { " (read only)" } else { "" };
                            let text = format!("{}{tag}\n{}", r.label, r.path.display());
                            // Left-aligned, like the folder rows below.
                            let btn = egui::Button::new(text)
                                .right_text("")
                                .min_size(egui::vec2(w, h))
                                .wrap_mode(egui::TextWrapMode::Wrap);
                            if ui.add(btn).clicked() {
                                go = Some(r.path.clone());
                            }
                            if let Some(why) = &r.unreadable {
                                ui.label(RichText::new(why).color(theme::dim()));
                            }
                        }
                    }
                    Some(_) => {
                        if let Some(e) = &b.error {
                            ui.label(RichText::new(e).color(theme::red()));
                        } else if let Some(hint) = b.empty_hint() {
                            ui.label(RichText::new(hint).color(theme::dim()));
                        } else if b.entries.is_empty() {
                            ui.label(RichText::new("Nothing to pick here.").color(theme::dim()));
                        }
                        for e in &b.entries {
                            ui.horizontal(|ui| {
                                let mut tw = w;
                                if e.is_dir && b.want != Want::File {
                                    let mut on = b.selected.contains(&e.path);
                                    tw -= h;
                                    let c = egui::Checkbox::without_text(&mut on);
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(h, h),
                                        egui::Sense::hover(),
                                    );
                                    if ui.put(rect, c).changed() {
                                        tick = Some(e.path.clone());
                                    }
                                }
                                let name = if e.is_dir {
                                    format!("{}/", e.name)
                                } else {
                                    e.name.clone()
                                };
                                let btn = egui::Button::new(name)
                                    .right_text("")
                                    .min_size(egui::vec2(tw - 8.0, h))
                                    .wrap_mode(egui::TextWrapMode::Truncate);
                                if ui.add(btn).clicked() {
                                    if e.is_dir {
                                        go = Some(e.path.clone());
                                    } else {
                                        done = Some(Done::Picked(
                                            self.intent.clone(),
                                            vec![e.path.clone()],
                                        ));
                                    }
                                }
                            });
                        }
                    }
                }
            });
        if up {
            self.browser.up();
        }
        if refresh {
            self.browser.refresh();
        }
        if let Some(d) = go {
            self.browser.open(&d);
        }
        if let Some(t) = tick {
            self.browser.toggle(&t);
        }
        done
    }
}
