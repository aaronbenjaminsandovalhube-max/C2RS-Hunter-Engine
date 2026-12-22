//! The first-run screens: the welcome page (four game tiles, a source folder,
//! Other), the confirm page (Yes/No per game found), the repair prompt for a
//! remembered path that went missing, and the one-time what's-new pop-up.
//! Looking at folders and APKs is a background job (`crate::sources`); all
//! text comes from `crate::source_text`. The same screens serve the phone
//! (`Mode::Phone`), where the chooser answers the path requests.

use std::collections::{BTreeMap, VecDeque};

use super::*;
use crate::config::RecipeUse;
use crate::pick::{Intent, Spec, Want};
use crate::source_text as text;
use crate::sources::{self, Ask, Confirm, Found, Problem, Title};

/// The notice ID of the what's-new pop-up (`notices_seen`).
pub(crate) const WHATS_NEW: &str = "whats-new-first-run-sources";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    Welcome,
    Scanning,
    Confirm,
}

/// The first-run screens' state.
#[derive(Default)]
pub(super) struct SourcesUi {
    pub stage: Option<Stage>,
    /// Opened again from Settings: a chosen APK and a cleared tile are
    /// saved at once, and each tile says what is saved.
    from_settings: bool,
    /// The path chosen or dropped for each tile.
    pub(super) tiles: BTreeMap<Title, PathBuf>,
    pub(super) folder: Option<PathBuf>,
    pub(super) confirm: Option<Confirm>,
    /// Where each tile was drawn last frame, to see what a drop landed on.
    rects: Vec<(Title, egui::Rect)>,
    /// Remembered paths that need attention, asked one at a time.
    pub(super) repair: VecDeque<Problem>,
    /// The title whose new path is being looked at.
    repairing: Option<Title>,
    /// APKs still to build into instances; the one being built.
    apk_queue: VecDeque<Found>,
    pub(super) making: Option<Found>,
    /// The what's-new text is open.
    changes_open: bool,
}

impl SourcesUi {
    /// Whether this start shows the welcome page: a new player who has
    /// not been through it. Everyone else has it marked done.
    pub fn at_start(cfg: &mut Config, new_player: bool) -> Self {
        let mut s = SourcesUi::default();
        if new_player && !cfg.sources.setup_done {
            s.stage = Some(Stage::Welcome);
        } else {
            cfg.sources.setup_done = true;
            s.repair = cfg.sources.problems().into();
        }
        s
    }
}

impl SourcesUi {
    /// Leaves the welcome or confirm page (a tab or Back was used); whether
    /// it was showing. The scan in progress is not left.
    pub(super) fn leave(&mut self) -> bool {
        if !matches!(self.stage, Some(Stage::Welcome | Stage::Confirm)) {
            return false;
        }
        self.stage = None;
        self.confirm = None;
        true
    }
}

impl Launcher {
    /// A tab or Back left the first-run page: the same as Skip for now.
    pub(super) fn leave_sources(&mut self) {
        if self.ui.sources.leave() {
            self.cfg.sources.setup_done = true;
            self.save();
        }
    }

    /// A path was chosen (`title`: for a tile) or dropped (`None`).
    pub(super) fn source_picked(&mut self, title: Option<Title>, path: PathBuf) {
        if let (Some(t), None) = (title, self.ui.sources.stage) {
            // Repairing: look at it now.
            self.ui.sources.repairing = Some(t);
            self.look_at(None, vec![Ask { title, path }]);
            return;
        }
        match title {
            Some(t) => {
                if self.ui.sources.from_settings && t.is_apk() && path.is_file() {
                    self.cfg.sources.remember(t, &path);
                    self.ui.sources.repair.retain(|p| p.title != t);
                    self.save();
                }
                self.ui.sources.tiles.insert(t, path);
            }
            None => self.place_dropped(path),
        }
    }

    /// A drop not on a tile: put where its content says (a file by name).
    fn place_dropped(&mut self, path: PathBuf) {
        let slot = if path.is_file() {
            Title::DhcApk
        } else if path.is_dir() {
            Title::C2Pc
        } else {
            return;
        };
        // The scan names the real title; a free tile only holds the path.
        let t = Title::ALL
            .into_iter()
            .filter(|t| t.is_apk() == path.is_file())
            .find(|t| !self.ui.sources.tiles.contains_key(t))
            .unwrap_or(slot);
        self.ui.sources.tiles.insert(t, path);
    }

    pub(super) fn source_folder_picked(&mut self, path: PathBuf) {
        self.ui.sources.folder = Some(path);
    }

    /// Files dropped on the welcome page: onto the tile under the pointer.
    pub(super) fn dropped_on_welcome(&mut self, files: Vec<PathBuf>, at: Option<egui::Pos2>) {
        let tile = at.and_then(|p| {
            self.ui
                .sources
                .rects
                .iter()
                .find(|(_, r)| r.contains(p))
                .map(|(t, _)| *t)
        });
        for f in files {
            self.source_picked(tile.filter(|t| t.is_apk() == f.is_file()), f);
        }
    }

    /// Starts the background look at the tiles and the source folder.
    fn look_at(&mut self, root: Option<PathBuf>, asks: Vec<Ask>) {
        let started = self
            .job
            .start_task(text::SCANNING, move |job| {
                let pins = sources::Pins::load(&crate::config::recipes_dir());
                let report = sources::inspect(root.as_deref(), &asks, &pins, &|l| job.log(l));
                Ok(crate::jobs::Completion::Sources(Box::new(report)))
            })
            .is_ok();
        if started && self.ui.sources.stage.is_some() {
            self.ui.sources.stage = Some(Stage::Scanning);
        }
    }

    fn continue_from_welcome(&mut self) {
        let s = &self.ui.sources;
        let asks: Vec<Ask> = s
            .tiles
            .iter()
            .map(|(t, p)| Ask {
                title: Some(*t),
                path: p.clone(),
            })
            .collect();
        let root = s.folder.clone();
        self.cfg.sources.folder = root.clone();
        self.look_at(root, asks);
    }

    /// The job's report: the confirm page, or a repaired path.
    pub(super) fn sources_report(&mut self, r: sources::Report) {
        if let Some(asked) = self.ui.sources.repairing.take() {
            match r.found.first() {
                Some(f) => {
                    self.cfg.sources.remember(f.title, &f.path);
                    self.save();
                    self.ui.note = Some((format!("{} found.", f.title.label()), theme::text()));
                }
                None => {
                    let why = r.skipped.join(" ");
                    self.ui.note = Some((format!("{}: {why}", asked.label()), theme::red()));
                }
            }
            return;
        }
        let used = |p: &Path| {
            self.cfg
                .remembered
                .iter()
                .any(|u| u.game.as_deref() == Some(p))
        };
        let known = |p: &Path| self.cfg.other_games.iter().any(|g| g.program == p);
        self.ui.sources.confirm = Some(Confirm::from_report(r, &used, &known));
        self.ui.sources.stage = Some(Stage::Confirm);
    }

    /// The job failed.
    pub(super) fn sources_job_failed(&mut self) {
        self.ui.sources.repairing = None;
        self.ui.sources.making = None;
        if self.ui.sources.stage == Some(Stage::Scanning) {
            self.ui.sources.stage = Some(Stage::Welcome);
        }
        self.next_apk_instance();
    }

    /// Open the welcome page again from Settings, with the paths kept.
    pub(super) fn open_source_folders(&mut self) {
        let s = &mut self.ui.sources;
        s.tiles = self
            .cfg
            .sources
            .paths
            .iter()
            .map(|(t, r)| (*t, r.path.clone()))
            .collect();
        s.folder = self.cfg.sources.folder.clone();
        s.from_settings = true;
        s.stage = Some(Stage::Welcome);
    }

    /// Settings > Folders: the way back to the welcome page.
    pub(super) fn source_folders_button(&mut self, ui: &mut egui::Ui) {
        if ui.button(text::SETTINGS_BUTTON).clicked() {
            self.open_source_folders();
        }
    }

    /// Draws the first-run page in place of the current one; whether it did.
    pub(super) fn sources_page(&mut self, ui: &mut egui::Ui) -> bool {
        match self.ui.sources.stage {
            None => false,
            Some(Stage::Welcome) => {
                self.welcome_page(ui);
                true
            }
            Some(Stage::Scanning) => {
                heading(ui, text::WELCOME_TITLE);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    help(ui, text::SCANNING);
                });
                true
            }
            Some(Stage::Confirm) => {
                self.confirm_page(ui);
                true
            }
        }
    }

    fn welcome_page(&mut self, ui: &mut egui::Ui) {
        let settings = self.ui.sources.from_settings;
        let (title, intro, skip) = if settings {
            (text::SOURCES_TITLE, text::SOURCES_INTRO, text::BACK)
        } else {
            (text::WELCOME_TITLE, text::WELCOME_INTRO, text::SKIP)
        };
        heading(ui, title);
        help(ui, intro);
        ui.add_space(8.0);
        self.ui.sources.rects.clear();
        for t in Title::ALL {
            let rect = ui
                .scope(|ui| panel(ui, |ui| self.tile(ui, t)))
                .response
                .rect;
            self.ui.sources.rects.push((t, rect));
            ui.add_space(4.0);
        }
        panel(ui, |ui| {
            ui.label(RichText::new(text::SOURCE_HEADING).color(theme::section()));
            help(ui, text::SOURCE_HELP);
            let shown = self
                .ui
                .sources
                .folder
                .as_ref()
                .map(|p| p.display().to_string());
            ui.label(
                RichText::new(shown.as_deref().unwrap_or(text::TILE_NOT_SET)).color(theme::path()),
            );
            if big_choice(ui, text::SOURCE_CHOOSE) {
                crate::pick::ask(Intent::SourceFolder, Spec::new(Want::Folder));
            }
        });
        ui.add_space(4.0);
        panel(ui, |ui| {
            ui.label(RichText::new(text::OTHER_HEADING).color(theme::section()));
            help(ui, text::OTHER_HELP);
        });
        ui.add_space(8.0);
        let ready = !self.ui.sources.tiles.is_empty() || self.ui.sources.folder.is_some();
        ui.horizontal(|ui| {
            if big_button(ui, text::CONTINUE, ready && !self.busy()) {
                self.continue_from_welcome();
            }
            if ui
                .add(egui::Button::new(skip).min_size(egui::vec2(140.0, 40.0)))
                .clicked()
            {
                self.cfg.sources.setup_done = true;
                self.ui.sources.stage = None;
                self.save();
            }
        });
    }

    fn tile(&mut self, ui: &mut egui::Ui, t: Title) {
        ui.label(RichText::new(t.label()).color(theme::gold()).strong());
        help(
            ui,
            if t.is_apk() {
                crate::touch::TILE_HINT_APK.get()
            } else {
                crate::touch::TILE_HINT.get()
            },
        );
        let shown = self
            .ui
            .sources
            .tiles
            .get(&t)
            .map(|p| p.display().to_string());
        ui.label(
            RichText::new(shown.as_deref().unwrap_or(text::TILE_NOT_SET)).color(theme::path()),
        );
        if self.ui.sources.from_settings {
            self.saved_line(ui, t);
        }
        ui.horizontal(|ui| {
            if big_choice(ui, text::TILE_CHOOSE) {
                let mut spec = Spec::new(if t.is_apk() { Want::File } else { Want::Folder });
                if t.is_apk() {
                    spec = spec.filter("Android app", &["apk"]);
                }
                crate::pick::ask(Intent::Source(t), spec);
            }
            if self.ui.sources.tiles.contains_key(&t) && ui.button(text::TILE_CLEAR).clicked() {
                self.ui.sources.tiles.remove(&t);
                if self.ui.sources.from_settings && self.cfg.sources.path(t).is_some() {
                    self.cfg.sources.forget(t);
                    self.ui.sources.repair.retain(|p| p.title != t);
                    self.save();
                }
            }
        });
    }

    /// What is saved for the tile, and whether it is still on disk.
    fn saved_line(&self, ui: &mut egui::Ui, t: Title) {
        let Some(path) = self.cfg.sources.path(t) else {
            return;
        };
        // The tile shows another path until it is taken: name the saved one.
        if self.ui.sources.tiles.get(&t).map(PathBuf::as_path) != Some(path) {
            help(ui, &text::saved_path(path));
        }
        let there = if t.is_apk() {
            path.is_file()
        } else {
            path.is_dir()
        };
        if there {
            help(ui, text::SAVED);
        } else {
            let gone = if t.is_apk() {
                text::SAVED_FILE_GONE
            } else {
                text::SAVED_FOLDER_GONE
            };
            ui.label(RichText::new(gone).color(theme::red()));
        }
    }

    fn confirm_page(&mut self, ui: &mut egui::Ui) {
        let Some(mut c) = self.ui.sources.confirm.take() else {
            self.ui.sources.stage = None;
            return;
        };
        heading(ui, text::CONFIRM_TITLE);
        help(ui, text::CONFIRM_HELP);
        ui.add_space(6.0);
        if c.is_empty() {
            help(ui, text::CONFIRM_NOTHING);
        }
        for i in 0..c.bases.len() {
            let ch = c.bases[i].clone();
            panel(ui, |ui| {
                ui.horizontal(|ui| {
                    if yes_no(ui, ch.on) {
                        c.toggle_base(i);
                    }
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(ch.found.title.label())
                                .color(theme::gold())
                                .strong(),
                        );
                        ui.label(
                            RichText::new(ch.found.path.display().to_string()).color(theme::path()),
                        );
                        let note = ch
                            .has_instance
                            .then(|| text::HAS_INSTANCE.to_string())
                            .or(ch.found.note.clone());
                        if let Some(n) = note {
                            help(ui, &n);
                        }
                    });
                });
            });
            ui.add_space(4.0);
        }
        if !c.others.is_empty() {
            ui.label(RichText::new(text::CONFIRM_OTHERS).color(theme::section()));
        }
        for i in 0..c.others.len() {
            let o = c.others[i].clone();
            panel(ui, |ui| {
                ui.horizontal(|ui| {
                    if yes_no(ui, o.on) {
                        c.toggle_other(i);
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&o.game.name).color(theme::gold()).strong());
                        ui.label(
                            RichText::new(o.game.program.display().to_string())
                                .color(theme::path()),
                        );
                    });
                });
            });
            ui.add_space(4.0);
        }
        if !c.skipped.is_empty() {
            help(ui, text::SKIPPED_HEADING);
            for s in &c.skipped {
                ui.label(RichText::new(s).color(theme::red()));
            }
        }
        ui.add_space(8.0);
        let count = c.to_create().len();
        let (mut create, mut back) = (false, false);
        ui.horizontal(|ui| {
            create = big_button(
                ui,
                &text::create_button(count),
                !c.is_empty() && !self.busy(),
            );
            back = ui
                .add(egui::Button::new(text::BACK).min_size(egui::vec2(140.0, 40.0)))
                .clicked();
        });
        if create {
            self.create_confirmed(c);
        } else if back {
            self.ui.sources.stage = Some(Stage::Welcome);
        } else {
            self.ui.sources.confirm = Some(c);
        }
    }

    /// Keep what is switched on and make its instances.
    fn create_confirmed(&mut self, c: Confirm) {
        let todo: Vec<Found> = c.to_create().into_iter().cloned().collect();
        c.commit(&mut self.cfg.sources, &mut self.cfg.other_games);
        self.cfg.sources.setup_done = true;
        self.ui.sources.stage = None;
        for f in todo {
            if f.title.is_apk() {
                self.ui.sources.apk_queue.push_back(f);
            } else {
                let dir = f.path.clone();
                self.make_instance(&f, dir);
            }
        }
        self.save();
        self.ui.instances.refresh(&self.cfg);
        self.next_apk_instance();
    }

    /// Writes an instance for `f` that plays the game folder `game`.
    fn make_instance(&mut self, f: &Found, game: PathBuf) {
        let name = sources::instance_name(f);
        let dir = crate::config::recipes_dir();
        let mut id = crate::instances::id_from(&name);
        let base = id.clone();
        let mut n = 2;
        while dir.join(format!("{id}.toml")).exists() {
            id = format!("{base}-{n}");
            n += 1;
        }
        let mut r = c2_mods::recipe::Recipe::default();
        r.recipe.id = id.clone();
        r.recipe.name = name;
        r.recipe.version = "1".into();
        r.recipe.base = f.title.base_id().into();
        r.settings.species.mark_reviewed();
        let path = dir.join(format!("{id}.toml"));
        // The base needs its hash list beside the recipe: a phone's
        // recipes folder starts with none.
        let made = std::fs::create_dir_all(&dir)
            .and_then(|()| sources::bundled::ensure(&dir, f.title))
            .and_then(|_| super::new_instance::create(&path, &r.to_toml()));
        match made {
            Ok(()) => {
                self.cfg.remember(&RecipeUse {
                    path,
                    game: Some(game),
                    overlays: None,
                    folders: Default::default(),
                    on: false,
                    base_removed: false,
                });
            }
            Err(e) => self.ui.note = Some((format!("Not created: {e}"), theme::red())),
        }
    }

    /// Builds the next queued APK's game, then its instance.
    fn next_apk_instance(&mut self) {
        if self.ui.sources.making.is_some() || self.busy() {
            return;
        }
        let Some(f) = self.ui.sources.apk_queue.pop_front() else {
            return;
        };
        let stem = f
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "mobile".into());
        let out = crate::config::data_dir()
            .join("apk-base")
            .join(crate::config::install_name(&stem));
        let apk = f.path.clone();
        match self
            .job
            .start_task("Building the game from your APK", move |job| {
                crate::jobs::apk_base::build(job, apk, out, crate::jobs::ApkTarget::Game)
            }) {
            Ok(()) => self.ui.sources.making = Some(f),
            Err(e) => self.ui.note = Some((e, theme::red())),
        }
    }

    /// An APK build finished: its instance if it was for this screen.
    pub(super) fn sources_apk_built(&mut self, out: &Path) -> bool {
        let Some(f) = self.ui.sources.making.take() else {
            return false;
        };
        self.make_instance(&f, out.to_path_buf());
        self.save();
        self.ui.instances.refresh(&self.cfg);
        self.next_apk_instance();
        true
    }

    /// The repair prompt for the first remembered path that needs it.
    pub(super) fn repair_prompt(&mut self, ctx: &egui::Context) {
        if self.ui.sources.stage.is_some() || self.ui.dialog.is_some() || self.busy() {
            return;
        }
        let Some(p) = self.ui.sources.repair.front().cloned() else {
            return;
        };
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("sources-repair")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(
                RichText::new(text::REPAIR_TITLE)
                    .color(theme::gold())
                    .strong(),
            );
            ui.add_space(6.0);
            ui.label(RichText::new(p.message()).color(theme::text()));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                for (a, label) in [
                    (Repair::Choose, text::REPAIR_CHOOSE),
                    (Repair::Remove, text::REPAIR_REMOVE),
                    (Repair::Later, text::REPAIR_LATER),
                ] {
                    if ui
                        .add(egui::Button::new(label).min_size(egui::vec2(140.0, 40.0)))
                        .clicked()
                    {
                        answer = Some(a);
                    }
                }
            });
        });
        let Some(a) = answer else { return };
        self.ui.sources.repair.pop_front();
        match a {
            Repair::Choose => {
                let spec = if p.title.is_apk() {
                    Spec::new(Want::File).filter("Android app", &["apk"])
                } else {
                    Spec::new(Want::Folder)
                };
                crate::pick::ask(Intent::Source(p.title), spec);
            }
            Repair::Remove => {
                self.cfg.sources.forget(p.title);
                self.save();
            }
            Repair::Later => {}
        }
    }

    /// The one-time "lots of updates" pop-up.
    pub(super) fn whats_new(&mut self, ctx: &egui::Context) {
        if self.ui.sources.stage.is_some()
            || self.ui.dialog.is_some()
            || update_notice::any_pending(&self.cfg.notices_seen)
            || !update_notice::pending(&self.cfg.notices_seen, WHATS_NEW)
        {
            return;
        }
        let mut done = false;
        if self.ui.sources.changes_open {
            egui::Modal::new(egui::Id::unique("whats-new-text")).show(ctx, |ui| {
                ui.set_width(520.0);
                ui.label(
                    RichText::new(text::WHATS_NEW_TITLE)
                        .color(theme::gold())
                        .strong(),
                );
                egui::ScrollArea::vertical()
                    .max_height(360.0)
                    .show(ui, |ui| {
                        ui.label(sources::latest_changes(include_str!(
                            "../../../../../CHANGELOG.md"
                        )));
                    });
                done = ui.button(text::WHATS_NEW_CLOSE).clicked();
            });
        } else {
            egui::Modal::new(egui::Id::unique("whats-new")).show(ctx, |ui| {
                ui.set_width(440.0);
                ui.label(
                    RichText::new(text::WHATS_NEW_TITLE)
                        .color(theme::gold())
                        .strong(),
                );
                ui.add_space(6.0);
                ui.label(RichText::new(text::WHATS_NEW_TEXT).color(theme::text()));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if big_button(ui, text::WHATS_NEW_OPEN, true) {
                        self.ui.sources.changes_open = true;
                    }
                    done = ui.button(text::WHATS_NEW_DISMISS).clicked();
                });
            });
        }
        if done {
            self.ui.sources.changes_open = false;
            self.cfg.notices_seen.insert(WHATS_NEW.to_string());
            self.save();
        }
    }
}

#[derive(Clone, Copy)]
enum Repair {
    Choose,
    Remove,
    Later,
}

/// A large touch target.
fn big_choice(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(egui::Button::new(RichText::new(label).size(16.0)).min_size(egui::vec2(180.0, 44.0)))
        .clicked()
}

/// The Yes/No switch; whether it was pressed.
fn yes_no(ui: &mut egui::Ui, on: bool) -> bool {
    let (label, fill) = if on {
        (text::YES, theme::green())
    } else {
        (text::NO, theme::panel_hi())
    };
    ui.add(
        egui::Button::new(RichText::new(label).size(18.0).strong())
            .fill(fill)
            .min_size(egui::vec2(88.0, 52.0)),
    )
    .clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_or_back_leaves_the_welcome_and_confirm_pages_but_not_a_scan() {
        let mut s = SourcesUi {
            stage: Some(Stage::Welcome),
            ..Default::default()
        };
        assert!(s.leave());
        assert_eq!(s.stage, None);
        s.stage = Some(Stage::Confirm);
        assert!(s.leave());
        assert_eq!(s.stage, None);
        s.stage = Some(Stage::Scanning);
        assert!(!s.leave());
        assert_eq!(s.stage, Some(Stage::Scanning));
        s.stage = None;
        assert!(!s.leave());
    }
}
