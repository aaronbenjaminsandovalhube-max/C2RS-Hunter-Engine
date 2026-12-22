//! The home screen's actions (owner, 2026-11-05): Play, Build (a platform
//! picked first), and an instance's Options: Edit, Clone, Fix missing and
//! Delete. Names and confirmations are asked in the window itself (no file
//! dialogs: they are awkward on a Steam Deck in game mode).
use super::*;
use crate::apk_repair::addons::Need;
use crate::apk_repair::{Files, Item};
use crate::instances::{copy_recipe, Ask, CopyMode, Destination};
use crate::recipe_page::BaseProblem;

mod fix_report;

/// A question on top of the home screen.
pub(super) enum Dialog {
    /// A name for a new instance.
    New(String),
    /// A name for a copy of the instance.
    Clone(PathBuf, String),
    Delete(PathBuf),
    /// The phone's More menu of the instance.
    More(PathBuf),
    /// An imported recipe's advanced sections, to keep or take out.
    Review(PathBuf),
    /// The DHC OS terminal recommended before the instance's first Play
    /// (`dhc_hint.rs`); the game starts after the answer.
    Dhc(PathBuf),
    /// The one-time warning for a high "Animals per hunt" before Play
    /// (`animals.rs`); the game starts after OK.
    Animals,
    /// The picture behind its box (`picture.rs`).
    Picture(PathBuf),
    /// Adding or editing another game (`other_games.rs`).
    Other(Box<super::other_games::Form>),
    /// Taking another game off the launcher, by id.
    DeleteOther(String),
    /// Fix missing's question about files extracted from an APK
    /// (`apk_repair.rs`).
    ApkRepair(crate::apk_repair::Question),
    /// The same about imported add-ons (`addon_repair.rs`).
    AddonRepair(crate::apk_repair::addons::Question),
    /// Whether an APK chosen by hand is for every instance (`apk_choice.rs`).
    ApkUse(super::apk_choice::Chosen),
    /// The folder an APK build would go into has files (`apk_target.rs`).
    ApkFolder(super::apk_target::ApkBuild),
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
        if self.ui.mode == Mode::Phone {
            self.phone_game_ui(ui, busy);
        }
        let ask = self.ui.instances.ui(ui, &self.cfg, self.ui.mode, busy);
        self.handle_ask(ask);
    }

    fn handle_ask(&mut self, ask: Ask) {
        match ask {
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
            Ask::More(p) => self.ui.dialog = Some(Dialog::More(p)),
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
    /// search folders (and what was made from the player's APKs) looked
    /// through for its base game and the downloads still missing; what is found is kept for the instance.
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
            p.scan(self.cfg.fix_dirs());
            p.dispatch(&mut self.job);
            self.ui.fixing = Some(Fixing::Searching);
            return;
        }
        let overlay = p.menu_overlay_problem();
        let mut missing: Vec<String> = p.missing().iter().map(|r| r.entry.id.clone()).collect();
        // Imported animals and weapons: what is known of them is said, and
        // those with a record can be made again.
        let mut from_apk = Vec::new();
        let mut needs = Vec::new();
        // An import follows from the base game and its overlays.
        let overlays_found = !p.missing().iter().any(|r| r.kind == "overlay");
        for row in p.missing().iter().filter(|r| r.kind == "mod") {
            let folder = row.folder.as_deref();
            if let Some(from) = folder.and_then(|dir| self.cfg.imported(dir)) {
                missing.retain(|id| *id != row.entry.id);
                let d = row.difference.as_ref();
                from_apk.push(crate::source_text::fix_addon(&row.entry.id, from, d));
            }
            if let Some((dir, origin)) =
                folder.and_then(|dir| Some((dir, self.cfg.import_origin(dir)?)))
            {
                needs.push(Need {
                    entry: row.entry.clone(),
                    folder: dir.to_path_buf(),
                    origin: origin.clone(),
                });
            }
        }
        // It has no download page: it is made from the player's APK.
        if let Some((entry, files)) = &overlay {
            missing.retain(|id| *id != entry.id);
            from_apk.push(match files {
                Files::Differ => crate::source_text::fix_overlay_differs(&entry.id),
                _ => crate::source_text::fix_overlay_gone(&entry.id),
            });
        }
        let base = p.base_problems();
        // A removed APK game is not asked for.
        let apk = p.apk_hash().filter(|_| !p.base_removed());
        let apk = apk.map(str::to_string);
        let base_id = p.recipe.recipe.base.clone();
        if !needs.is_empty() && !(base.is_empty() && overlays_found) {
            needs.clear();
            from_apk.push(crate::source_text::ADDONS_AFTER_BASE.into());
        }
        let recipe = p.recipe.clone();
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
        self.ui.note = Some(fix_report::report(&missing, from_apk, &base, apk.is_some()));
        let gone = base.iter().any(|b| matches!(b, BaseProblem::NoGame(_)));
        let files = crate::apk_repair::base_files(gone, u.game.as_deref());
        // One question at a time: what stops the instance first, a base from
        // an older converter last. A game that
        // is not the base (`BaseProblem::Differs`) is not judged.
        match (apk, overlay) {
            (Some(apk), _) if gone => {
                self.check_assigned_apk(u.path, base_id, Item::Game { apk }, files);
            }
            (_, Some((entry, files))) => {
                let item = Item::Overlay(Box::new(entry));
                self.check_assigned_apk(u.path, String::new(), item, files);
            }
            (apk, None) => {
                let older = apk
                    .filter(|_| base.is_empty() && files == Files::Older)
                    .map(|apk| (base_id, apk));
                if !needs.is_empty() {
                    let bases = self.recipe_game_with_overlays(&u);
                    let bases = crate::recipe_edit::play_bases(&recipe, &bases, &u.folders);
                    self.check_addon_apks(u.path, needs, bases, older);
                } else if let Some((base_id, apk)) = older {
                    self.check_assigned_apk(u.path, base_id, Item::Game { apk }, files);
                }
            }
        }
    }

    /// The name and confirmation dialogs.
    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.ui.dialog.take() else {
            return;
        };
        let mut done = false;
        if let Dialog::More(p) = &d {
            let item = self.ui.instances.items.iter().find(|i| &i.path == p);
            let mut ask = Ask::Nothing;
            let mut close = false;
            egui::Modal::new(egui::Id::unique("more-dialog")).show(ctx, |ui| {
                ui.set_width(420.0);
                match item {
                    Some(it) => {
                        ui.label(
                            RichText::new(crate::instances::display_name(&it.recipe))
                                .color(theme::sand())
                                .strong(),
                        );
                        crate::instances::more_menu(ui, it, &mut ask);
                    }
                    None => close = true,
                }
                let cancel = egui::Button::new("Close")
                    .min_size(egui::vec2(ui.available_width(), crate::touch::TOUCH));
                close |= ui.add(cancel).clicked();
            });
            if matches!(ask, Ask::Nothing) && !close {
                self.ui.dialog = Some(d);
            } else {
                self.handle_ask(ask);
            }
            return;
        }
        if let Dialog::ApkRepair(question) = &d {
            if !self.apk_repair_dialog(ctx, question) {
                self.ui.dialog = Some(d);
            }
            return;
        }
        if let Dialog::AddonRepair(question) = &d {
            if !self.addon_repair_dialog(ctx, question) {
                self.ui.dialog = Some(d);
            }
            return;
        }
        if let Dialog::ApkUse(chosen) = &d {
            if !self.apk_use_dialog(ctx, chosen) {
                self.ui.dialog = Some(d);
            }
            return;
        }
        if let Dialog::ApkFolder(build) = &d {
            if !self.apk_folder_dialog(ctx, build) {
                self.ui.dialog = Some(d);
            }
            return;
        }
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
                Dialog::Review(_)
                | Dialog::Picture(_)
                | Dialog::Other(_)
                | Dialog::More(_)
                | Dialog::ApkRepair(_)
                | Dialog::AddonRepair(_)
                | Dialog::ApkUse(_)
                | Dialog::ApkFolder(_) => done = true,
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
                Dialog::Animals => done = Self::animals_warning_ui(ui),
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
            Dialog::Dhc(_) => self.play(),
            Dialog::Animals => self.animals_warning_ok(),
            Dialog::DeleteOther(id) if !id.is_empty() => self.delete_other(&id),
            Dialog::Delete(_)
            | Dialog::Review(_)
            | Dialog::Picture(_)
            | Dialog::Other(_)
            | Dialog::More(_)
            | Dialog::DeleteOther(_)
            | Dialog::ApkRepair(_)
            | Dialog::AddonRepair(_)
            | Dialog::ApkUse(_)
            | Dialog::ApkFolder(_) => {}
        }
    }

    /// Import recipe: asks for a recipe file (answered by `import_recipe_from`).
    fn import_recipe(&mut self) {
        crate::pick::ask(
            crate::pick::Intent::ImportRecipe,
            crate::pick::Spec::new(crate::pick::Want::File).filter("Recipe", &["toml"]),
        );
    }

    /// A shared recipe copied into the recipes folder (under a free name),
    /// with its patches and base game hash list.
    pub(super) fn import_recipe_from(&mut self, from: &Path) {
        let dir = crate::config::recipes_dir();
        let to = free_recipe_name(&dir, from);
        self.ui.note = Some(match copy_recipe(from, &to, CopyMode::New) {
            Ok(()) => {
                self.ui.instances.refresh(&self.cfg);
                // A weapon hands file shared with it: previewed.
                self.offer_hands(from, &to);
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
            Err(e) => (
                format!("Not imported ({}): {e}", from.display()),
                theme::red(),
            ),
        });
    }

    /// Export: the recipe written where the player picks, to share. The
    /// phone has no save dialog: it writes into its export folder.
    fn export_recipe(&mut self, from: &Path) {
        let name = from.file_name().map(|n| n.to_string_lossy().into_owned());
        #[cfg(target_os = "android")]
        let to = {
            let dir = crate::chooser::files_dir().join("c2rs/export");
            let _ = std::fs::create_dir_all(&dir);
            free_recipe_name(&dir, from)
        };
        #[cfg(not(target_os = "android"))]
        let to = {
            let mut d = crate::pick::FileDialog::new().add_filter("Recipe", &["toml"]);
            if let Some(n) = name {
                d = d.set_file_name(n);
            }
            let Some(to) = d.save_file() else {
                return;
            };
            to
        };
        #[cfg(target_os = "android")]
        let _ = name;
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
        self.cfg.instance_apks.remove(path);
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

/// `dir/<stem>.toml`, or `<stem>-2.toml` and on when that is taken.
pub(super) fn free_recipe_name(dir: &Path, from: &Path) -> PathBuf {
    let stem = from
        .file_stem()
        .map_or("recipe".into(), |s| s.to_string_lossy().into_owned());
    (1..)
        .map(|n| match n {
            1 => dir.join(format!("{stem}.toml")),
            n => dir.join(format!("{stem}-{n}.toml")),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join("imported.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_take_a_free_name() {
        let d = std::env::temp_dir().join(format!("c2-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let from = Path::new("/somewhere/shared.toml");
        assert_eq!(free_recipe_name(&d, from), d.join("shared.toml"));
        std::fs::write(d.join("shared.toml"), "x").unwrap();
        assert_eq!(free_recipe_name(&d, from), d.join("shared-2.toml"));
        std::fs::write(d.join("shared-2.toml"), "x").unwrap();
        assert_eq!(free_recipe_name(&d, from), d.join("shared-3.toml"));
        // A recipe that isn't one is refused with a reason, and nothing is written.
        let bad = d.join("bad.toml");
        std::fs::write(&bad, "this is [not toml").unwrap();
        let to = d.join("out.toml");
        assert!(copy_recipe(&bad, &to, CopyMode::New).is_err());
        assert!(!to.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
