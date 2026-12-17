//! The home screen's actions (owner, 2026-11-05): Play, Build (a platform
//! picked first), and an instance's Options: Edit, Clone, Fix missing and
//! Delete. Names and confirmations are asked in the window itself (no file
//! dialogs: they are awkward on a Steam Deck in game mode).
use super::*;
use crate::instances::{copy_recipe, Ask, CopyMode, Destination};

mod fix_report;

/// A question on top of the home screen.
pub(super) enum Dialog {
    /// A name for a new instance.
    New(String),
    /// A name for a copy of the instance.
    Clone(PathBuf, String),
    Delete(PathBuf),
    /// An imported recipe's advanced sections, to keep or take out.
    Review(PathBuf),
    /// The DHC OS terminal recommended before the instance's first Play
    /// (`dhc_hint.rs`); the game starts after the answer.
    Dhc(PathBuf),
    /// The picture behind its box (`picture.rs`).
    Picture(PathBuf),
    /// Adding or editing another game (`other_games.rs`).
    Other(Box<super::other_games::Form>),
    /// Taking another game off the launcher, by id.
    DeleteOther(String),
}

/// Where Fix missing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fixing {
    /// The folders it was last given being checked.
    Checking,
    /// The search folders being looked through for the rest.
    Searching,
}

impl Launcher {
    pub(super) fn instances_tab(&mut self, ui: &mut egui::Ui) {
        heading(ui, "Instances");
        if self.ui.recipe_page.is_some() {
            self.recipe_ui(ui);
            return;
        }
        let busy = self.busy();
        match self.ui.instances.ui(ui, &self.cfg, self.ui.mode, busy) {
            Ask::Nothing => {}
            Ask::Play(p) => self.start(p, Destination::Play),
            Ask::PlayVr(p) => self.start(p, Destination::PlayVr),
            Ask::WeaponHands(p) => {
                // The editor opens inside the instance's own pages.
                self.edit_recipe(&p);
                if let Some(e) = &mut self.ui.recipe_edit {
                    e.open_hands();
                    self.ui.tab = Tab::Hands;
                }
            }
            Ask::PlayVanilla(p) => self.start(p, Destination::PlayVanilla),
            Ask::Build(p) => {
                // One platform: straight to it.
                match Destination::builds(self.ui.mode) {
                    [(only, _)] => self.start(p, *only),
                    _ => {
                        self.ui.build_for = Some(p);
                        self.ui.tab = Tab::Build;
                    }
                }
            }
            Ask::Edit(p) => self.edit_recipe(&p),
            Ask::Clone(p) => {
                let name = Recipe::load(&p)
                    .map(|r| format!("{} copy", crate::instances::display_name(&r)))
                    .unwrap_or_default();
                self.ui.dialog = Some(Dialog::Clone(p, name));
            }
            Ask::Picture(p) => self.ui.dialog = Some(Dialog::Picture(p)),
            Ask::Delete(p) => self.ui.dialog = Some(Dialog::Delete(p)),
            Ask::FixMissing(p) => self.fix_missing(p),
            Ask::New => self.ui.dialog = Some(Dialog::New(String::new())),
            Ask::Import => self.import_recipe(),
            Ask::Export(p) => self.export_recipe(&p),
            Ask::FromOldSetup => self.save_instance(),
            Ask::AddOther => self.add_other(),
            Ask::PlayOther(id) => self.play_other(&id),
            Ask::EditOther(id) => self.edit_other(&id),
            Ask::DeleteOther(id) => self.ui.dialog = Some(Dialog::DeleteOther(id)),
        }
    }

    /// Checks the instance's downloads and base game, then goes on to
    /// `to` once everything is found and matches.
    pub(super) fn start(&mut self, path: PathBuf, to: Destination) {
        self.open_recipe(path);
        if let Some(page) = &mut self.ui.recipe_page {
            page.next = Some(to);
        }
    }

    /// "What platform are you building this for?"
    pub(super) fn build_pick_tab(&mut self, ui: &mut egui::Ui) {
        if self.ui.recipe_page.is_some() {
            heading(ui, "Build");
            self.recipe_ui(ui);
            return;
        }
        let Some(path) = self.ui.build_for.clone() else {
            self.go_home();
            return;
        };
        let name = Recipe::load(&path)
            .map(|r| crate::instances::display_name(&r))
            .unwrap_or_default();
        heading(ui, &format!("Build {name}"));
        ui.label(RichText::new("What platform are you building this for?").size(18.0));
        ui.add_space(10.0);
        let mut pick = None;
        // Android needs a base game: a PC game or one built from an APK.
        let android_problem = self
            .cfg
            .remembered(&path)
            .and_then(|r| self.android_base_problem(r));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12.0, 12.0);
            for &(d, label) in Destination::builds(self.ui.mode) {
                let warn = d == Destination::Android && android_problem.is_some();
                let text = if warn {
                    let needs =
                        if android_problem.as_deref() == Some(crate::android::UI_OVERLAY_PROBLEM) {
                            "add your APK as an overlay"
                        } else {
                            "needs a base game"
                        };
                    format!("{label}\n({needs})")
                } else {
                    label.to_string()
                };
                let b =
                    egui::Button::new(RichText::new(text).size(22.0).color(theme::gold()).strong())
                        .fill(theme::green())
                        .min_size(egui::vec2(200.0, 120.0));
                let mut resp = ui.add_enabled(!self.busy(), b);
                if let Some(p) = android_problem.as_ref().filter(|_| warn) {
                    resp = resp.on_hover_text(p);
                }
                if resp.clicked() {
                    pick = Some(d);
                }
            }
        });
        if let Some(p) = &android_problem {
            if Destination::builds(self.ui.mode)
                .iter()
                .any(|(d, _)| *d == Destination::Android)
            {
                ui.add_space(6.0);
                help(ui, &format!("Android: {p}"));
            }
        }
        if let Some(d) = pick {
            self.start(path, d);
        }
    }

    /// Back to the instances.
    pub(super) fn go_home(&mut self) {
        self.ui.recipe_page = None;
        self.ui.fixing = None;
        self.ui.build_for = None;
        self.ui.tab = Tab::Instances;
    }

    /// Fix missing: the folders the instance was given checked, then the
    /// search folders looked through for its base game and the downloads
    /// still missing; what is found is kept for the instance.
    pub(super) fn fix_missing(&mut self, path: PathBuf) {
        self.open_recipe(path);
        if self.ui.recipe_page.is_some() {
            self.ui.fixing = Some(Fixing::Checking);
        }
    }

    /// Moves Fix missing on once the page's checks finish.
    pub(super) fn fix_step(&mut self) {
        let Some(stage) = self.ui.fixing else {
            return;
        };
        let busy = self.busy();
        let Some(p) = &mut self.ui.recipe_page else {
            self.ui.fixing = None;
            return;
        };
        if p.working() || busy {
            return;
        }
        if stage == Fixing::Checking && !p.missing().is_empty() {
            p.scan(self.cfg.search_dirs());
            p.dispatch(&mut self.job);
            self.ui.fixing = Some(Fixing::Searching);
            return;
        }
        let missing: Vec<String> = p.missing().iter().map(|r| r.entry.id.clone()).collect();
        let base = p.base_problems();
        let mut u = p.to_use();
        u.on = false;
        if let Some(cur) = self.cfg.remembered(&u.path) {
            u.overlays = cur.overlays.clone();
        }
        if let Some(cur) = self.cfg.recipe.as_mut().filter(|r| r.path == u.path) {
            cur.game = u.game.clone();
            cur.folders = u.folders.clone();
        }
        self.cfg.remember(&u);
        self.save();
        self.ui.instances.refresh(&self.cfg);
        self.ui.fixing = None;
        self.ui.recipe_page = None;
        self.ui.note = Some(fix_report::report(&missing, &base));
    }

    /// The name and confirmation dialogs.
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.ui.dialog.take() else {
            return;
        };
        let mut done = false;
        if let Dialog::Review(p) = &d {
            let p = p.clone();
            let mut done = false;
            egui::Modal::new(egui::Id::unique("review-dialog")).show(ctx, |ui| {
                ui.set_width(460.0);
                done = self.review_ui(ui, &p);
            });
            if !done {
                self.ui.dialog = Some(d);
            }
            return;
        }
        if let Dialog::Picture(p) = &d {
            let p = p.clone();
            let mut done = false;
            egui::Modal::new(egui::Id::unique("picture-dialog")).show(ctx, |ui| {
                ui.set_width(560.0);
                done = self.picture_ui(ui, &p);
            });
            if !done {
                self.ui.dialog = Some(d);
            }
            return;
        }
        if let Dialog::Other(form) = &mut d {
            let mut done = false;
            egui::Modal::new(egui::Id::unique("other-game-dialog")).show(ctx, |ui| {
                ui.set_width(480.0);
                done = self.other_form_ui(ui, form);
            });
            if !done {
                self.ui.dialog = Some(d);
            }
            return;
        }
        egui::Modal::new(egui::Id::unique("instance-dialog")).show(ctx, |ui| {
            ui.set_width(420.0);
            match &mut d {
                Dialog::Review(_) | Dialog::Picture(_) | Dialog::Other(_) => done = true,
                Dialog::DeleteOther(id) => {
                    let name = self
                        .cfg
                        .other_games
                        .iter()
                        .find(|g| &g.id == id)
                        .map_or_else(|| id.clone(), |g| g.name.clone());
                    ui.label(
                        RichText::new(format!("Remove '{name}' from the launcher?"))
                            .color(theme::sand())
                            .strong(),
                    );
                    help(ui, "Its game files are not touched.");
                    ui.horizontal(|ui| {
                        if ui
                            .button(RichText::new("Remove").color(theme::red()))
                            .clicked()
                        {
                            done = true;
                        }
                        if ui.button("Cancel").clicked() {
                            id.clear();
                            done = true;
                        }
                    });
                }
                Dialog::Dhc(p) => {
                    if let Some(on) = Self::dhc_hint_ui(ui, "Turn on and play", "Play as it is") {
                        let p = p.clone();
                        // A failed settings write keeps its message: the
                        // game is not started over it.
                        if !self.dhc_hint_answer(&p, on) {
                            d = Dialog::Review(p);
                        }
                        done = true;
                    }
                }
                Dialog::New(name) | Dialog::Clone(_, name) => {
                    ui.label(RichText::new("Instance name").color(theme::sand()).strong());
                    let r = ui.text_edit_singleline(name);
                    r.request_focus();
                    let id = crate::instances::id_from(name);
                    let to = match &d {
                        Dialog::Clone(from, _) => from.with_file_name(format!("{id}.toml")),
                        _ => crate::config::recipes_dir().join(format!("{id}.toml")),
                    };
                    let taken = to.exists();
                    if taken {
                        ui.label(
                            RichText::new(format!("{} exists already.", to.display()))
                                .color(theme::red()),
                        );
                    } else {
                        help(ui, &format!("Saved as {}", to.display()));
                    }
                    ui.horizontal(|ui| {
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let ok = ui
                            .add_enabled(
                                !taken,
                                egui::Button::new(RichText::new("OK").color(theme::gold()))
                                    .fill(theme::green()),
                            )
                            .clicked();
                        if (ok || enter) && !taken {
                            done = true;
                        }
                        if ui.button("Cancel").clicked() {
                            d = Dialog::Delete(PathBuf::new());
                            done = true;
                        }
                    });
                }
                Dialog::Delete(p) => {
                    let name = Recipe::load(p.as_path())
                        .map(|r| crate::instances::display_name(&r))
                        .unwrap_or_else(|_| p.display().to_string());
                    ui.label(
                        RichText::new(format!("Delete '{name}'?"))
                            .color(theme::sand())
                            .strong(),
                    );
                    help(
                        ui,
                        &format!(
                            "Its recipe file ({}) is deleted. Your game and mod folders are not \
                             touched.",
                            p.display()
                        ),
                    );
                    ui.horizontal(|ui| {
                        if ui
                            .button(RichText::new("Delete").color(theme::red()))
                            .clicked()
                        {
                            done = true;
                        }
                        if ui.button("Cancel").clicked() {
                            *p = PathBuf::new();
                            done = true;
                        }
                    });
                }
            }
        });
        if !done {
            self.ui.dialog = Some(d);
            return;
        }
        match d {
            Dialog::New(name) => self.new_instance(&name),
            Dialog::Clone(from, name) => self.clone_recipe(&from, &name),
            Dialog::Delete(p) if !p.as_os_str().is_empty() => self.delete_instance(&p),
            Dialog::Dhc(_) => self.launch_game(false),
            Dialog::DeleteOther(id) if !id.is_empty() => self.delete_other(&id),
            Dialog::Delete(_)
            | Dialog::Review(_)
            | Dialog::Picture(_)
            | Dialog::Other(_)
            | Dialog::DeleteOther(_) => {}
        }
    }

    /// Import recipe: a shared recipe copied into the recipes folder (under
    /// a free name), with its patches and base game hash list.
    fn import_recipe(&mut self) {
        let Some(from) = rfd::FileDialog::new()
            .add_filter("Recipe", &["toml"])
            .pick_file()
        else {
            return;
        };
        let dir = crate::config::recipes_dir();
        let stem = from
            .file_stem()
            .map_or("recipe".into(), |s| s.to_string_lossy().into_owned());
        let to = (1..)
            .map(|n| match n {
                1 => dir.join(format!("{stem}.toml")),
                n => dir.join(format!("{stem}-{n}.toml")),
            })
            .find(|p| !p.exists())
            .unwrap_or_else(|| dir.join("imported.toml"));
        self.ui.note = Some(match copy_recipe(&from, &to, CopyMode::New) {
            Ok(()) => {
                self.ui.instances.refresh(&self.cfg);
                // A weapon hands file shared with it: previewed.
                self.offer_hands(&from, &to);
                // Advanced rules in it: shown, to keep or take out.
                if Recipe::load(&to)
                    .is_ok_and(|r| !c2_mods::classic::advanced_summary(&r).is_empty())
                {
                    self.ui.dialog = Some(Dialog::Review(to.clone()));
                }
                (
                    format!(
                        "Imported as {}: Fix missing (Options) finds its downloads.",
                        to.display()
                    ),
                    theme::text(),
                )
            }
            Err(e) => (format!("Not imported: {e}"), theme::red()),
        });
    }

    /// Export: the recipe written where the player picks, to share.
    fn export_recipe(&mut self, from: &Path) {
        let name = from.file_name().map(|n| n.to_string_lossy().into_owned());
        let mut d = rfd::FileDialog::new().add_filter("Recipe", &["toml"]);
        if let Some(n) = name {
            d = d.set_file_name(n);
        }
        let Some(to) = d.save_file() else {
            return;
        };
        if to == from {
            return;
        }
        self.ui.note = Some(match copy_recipe(from, &to, CopyMode::Replace) {
            Ok(()) => (format!("Exported to {}", to.display()), theme::text()),
            Err(e) => (format!("Not exported: {e}"), theme::red()),
        });
    }

    /// The instance deleted, and the player told.
    fn delete_instance(&mut self, path: &Path) {
        self.ui.note = Some(match self.remove_instance(path) {
            Ok(()) => (format!("Deleted {}", path.display()), theme::text()),
            Err(e) => (format!("Not deleted: {e}"), theme::red()),
        });
    }

    /// The recipe file deleted, and what the launcher kept for it.
    pub(super) fn remove_instance(&mut self, path: &Path) -> std::io::Result<()> {
        std::fs::remove_file(path)?;
        self.cfg.remembered.retain(|u| u.path != path);
        self.cfg.accepted_bases.remove(path);
        self.cfg.accepted_overlays.remove(path);
        self.cfg.instance_builds.remove(path);
        self.cfg.playtime.remove(path);
        self.cfg.card_art.remove(path);
        if self.cfg.recipe.as_ref().is_some_and(|u| u.path == path) {
            self.cfg.recipe = None;
        }
        self.save();
        self.ui.instances.refresh(&self.cfg);
        Ok(())
    }
}

use c2_mods::recipe::Recipe;
