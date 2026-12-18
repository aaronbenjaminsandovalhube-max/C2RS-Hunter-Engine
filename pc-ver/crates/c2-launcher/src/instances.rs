//! Instances (owner, 2026-11-01): every recipe under the recipes folder,
//! any folder deep (`recipes/instances/testing/` is gitignored for the
//! owner's own), each a whole game: its downloads, the base it expects and
//! its `[settings]`. The launcher's home screen (owner, 2026-11-05): a box
//! per instance with Play, Build (then the platform) and Options (Edit,
//! Clone, Fix missing, Delete; a right click opens them too). Play and the
//! builds go through the recipe page, which finds the downloads in the
//! search folders and checks the base game against the recipe's hashes.

use std::path::{Path, PathBuf};

use c2_mods::recipe::{self, Base, Recipe};
use eframe::egui::{self, RichText};

use crate::app::help;
use crate::config::Config;
use crate::theme;

pub mod art;
mod copy;
mod grid;

pub use copy::{copy_recipe, CopyMode};
pub(crate) use grid::more_menu;

pub struct Item {
    pub path: PathBuf,
    /// The path under the recipes folder, for the list.
    pub shown: String,
    pub recipe: Recipe,
    /// The base game's name: its profile id, else the game folder's name.
    pub base: String,
    /// The game and downloads with no folder, or a folder that is gone
    /// (not hash-checked: Play does that).
    pub missing: usize,
    /// Seconds played from the launcher.
    pub played: u64,
    /// The folders its box's picture may come from, best first: the last
    /// loaded add-on first, then standalones, overlays and the base game.
    pub art_folders: Vec<(String, PathBuf)>,
}

impl Item {
    fn new(path: PathBuf, dir: &Path, recipe: Recipe, cfg: &Config) -> Self {
        let used = cfg.remembered(&path);
        let game = used.and_then(|u| u.game.clone());
        let base = if !recipe.recipe.base.is_empty() {
            recipe.recipe.base.clone()
        } else {
            game.as_deref()
                .and_then(Path::file_name)
                .map_or("no base game".into(), |n| n.to_string_lossy().into_owned())
        };
        let gone = |p: Option<&PathBuf>| !p.is_some_and(|p| p.is_dir());
        let missing = usize::from(gone(game.as_ref()))
            + recipe::entries(&recipe)
                .filter(|(_, m, _)| gone(used.and_then(|u| u.folders.get(&m.id))))
                .count();
        let mut art_folders = Vec::new();
        if let Some(u) = used {
            let named = |m: &recipe::RecipeMod| {
                u.folders.get(&m.id).map(|d| {
                    let n = if m.folder.is_empty() {
                        &m.id
                    } else {
                        &m.folder
                    };
                    (n.clone(), d.clone())
                })
            };
            art_folders.extend(recipe.mods.iter().rev().filter_map(named));
            art_folders.extend(recipe.standalones.iter().filter_map(named));
            art_folders.extend(recipe.overlays.iter().filter_map(named));
            for o in u.overlays.iter().flatten() {
                let n = o
                    .file_name()
                    .map_or(String::new(), |n| n.to_string_lossy().into_owned());
                art_folders.push((n, o.clone()));
            }
        }
        if let Some(g) = game.as_ref().or(cfg.base.as_ref()) {
            art_folders.push(("Base game".into(), g.clone()));
        }
        Item {
            art_folders,
            shown: path
                .strip_prefix(dir)
                .unwrap_or(&path)
                .display()
                .to_string(),
            played: cfg.playtime.get(&path).copied().unwrap_or(0),
            path,
            recipe,
            base,
            missing,
        }
    }
}

/// Where to go once a saved instance's downloads have been checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    Play,
    /// Play Vanilla: the game without the instance's enhanced rules.
    PlayVanilla,
    /// The same game in a headset (`c2-vr`, a first draft).
    PlayVr,
    Windows,
    Android,
    ThreeDs,
    WiiU,
}

impl Destination {
    /// The platforms this launcher builds for, as offered after "Build".
    pub fn builds(mode: crate::Mode) -> &'static [(Self, &'static str)] {
        match mode {
            crate::Mode::Full => &[
                (Self::Windows, "Windows"),
                (Self::Android, "Android"),
                (Self::ThreeDs, "3DS"),
                (Self::WiiU, "Wii U"),
            ],
            crate::Mode::ThreeDs => &[(Self::ThreeDs, "3DS")],
            crate::Mode::WiiU => &[(Self::WiiU, "Wii U")],
            crate::Mode::Phone => &[],
        }
    }
}

/// What the home screen asks of the launcher.
pub enum Ask {
    Nothing,
    Play(PathBuf),
    PlayVanilla(PathBuf),
    PlayVr(PathBuf),
    WeaponHands(PathBuf),
    Build(PathBuf),
    Edit(PathBuf),
    /// The phone's More menu for the instance.
    More(PathBuf),
    Clone(PathBuf),
    /// Choose the picture behind its box.
    Picture(PathBuf),
    Delete(PathBuf),
    FixMissing(PathBuf),
    Export(PathBuf),
    New,
    Import,
    /// Make an instance from the old Game and Add-ons tabs' setup.
    FromOldSetup,
    /// Other games (`crate::other_games`), by id: add one, Play, Edit and
    /// Delete.
    AddOther,
    PlayOther(String),
    EditOther(String),
    DeleteOther(String),
}

/// A recipe file that does not load: left off the home screen, and named
/// there with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unloadable {
    /// The path under the recipes folder, as [`Item::shown`].
    pub shown: String,
    pub reason: String,
}

#[derive(Default)]
pub struct List {
    pub dir: PathBuf,
    pub items: Vec<Item>,
    /// The recipes under the folder that failed to load.
    pub unloadable: Vec<Unloadable>,
    looked: bool,
    /// The boxes' pictures (`art.rs`).
    pub art: art::Pictures,
}

/// The reason a recipe did not load, without the file's own path (the
/// list names it).
fn reason(e: &c2_mods::ModError) -> String {
    match e {
        c2_mods::ModError::Manifest { message, .. } => message.clone(),
        other => other.to_string(),
    }
}

impl List {
    pub fn refresh(&mut self, cfg: &Config) {
        self.scan(crate::config::recipes_dir(), cfg);
    }

    /// Reads every recipe under `dir`.
    fn scan(&mut self, dir: PathBuf, cfg: &Config) {
        self.dir = dir;
        self.items.clear();
        self.art.clear_found();
        self.unloadable.clear();
        for path in recipe::find_recipes(&self.dir) {
            match Recipe::load(&path) {
                Ok(r) => self.items.push(Item::new(path, &self.dir, r, cfg)),
                Err(e) => self.unloadable.push(Unloadable {
                    shown: path
                        .strip_prefix(&self.dir)
                        .unwrap_or(&path)
                        .display()
                        .to_string(),
                    reason: reason(&e),
                }),
            }
        }
        self.looked = true;
    }

    /// The home screen: a box per instance (Play, Build, Options; a right
    /// click opens Options too) and one to make a new instance, in a grid
    /// as wide as the window.
    pub fn ui(&mut self, ui: &mut egui::Ui, cfg: &Config, mode: crate::Mode, busy: bool) -> Ask {
        if !self.looked {
            self.refresh(cfg);
        }
        let mut ask = Ask::Nothing;
        // The clean desktop look has no intro line; the phone has no right click to explain.
        if crate::touch::phone() {
            help(ui, crate::touch::INSTANCES_HELP.get());
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !busy,
                    egui::Button::new(RichText::new("+ New instance").color(theme::bg()).strong())
                        .fill(theme::yellow()),
                )
                .on_hover_text(
                    "Each instance is a whole game: a base game, its add-ons and its choices.",
                )
                .clicked()
            {
                ask = Ask::New;
            }
            grid::add_other(ui, mode, busy, &mut ask);
            if ui
                .add_enabled(!busy, egui::Button::new("Import recipe..."))
                .on_hover_text("A recipe someone shared (.toml): copied in as a new instance.")
                .clicked()
            {
                ask = Ask::Import;
            }
            ui.menu_button("More", |ui| {
                if ui.button("Refresh").clicked() {
                    self.refresh(cfg);
                }
                // A phone has no file manager to show it in.
                if !crate::touch::phone() && ui.button("Open the instances folder").clicked() {
                    let _ = std::fs::create_dir_all(&self.dir);
                    ui.ctx().open_url(egui::OpenUrl::new_tab(format!(
                        "file://{}",
                        self.dir.display()
                    )));
                }
                if cfg.base.is_some()
                    && ui
                        .add_enabled(!busy, egui::Button::new("Instance from the old setup..."))
                        .on_hover_text(
                            "The game, overlays, add-ons and standalone games set up on the old \
                             Game and Add-ons tabs, saved as an instance.",
                        )
                        .clicked()
                {
                    ask = Ask::FromOldSetup;
                }
            })
            .response
            .on_hover_text("Refresh, the instances folder, and more");
        });
        ui.add_space(6.0);
        for u in &self.unloadable {
            ui.label(
                RichText::new(format!(
                    "Not shown: {} does not load. {}",
                    u.shown, u.reason
                ))
                .color(theme::red()),
            );
        }
        if !self.unloadable.is_empty() {
            ui.add_space(6.0);
        }
        let in_use = cfg.recipe.as_ref().map(|r| r.path.clone());
        // Other games only play here: not in a 3DS or Wii U launcher.
        let others: &[crate::other_games::OtherGame] = if mode == crate::Mode::Full {
            &cfg.other_games
        } else {
            &[]
        };
        grid::show(
            ui,
            &self.items,
            others,
            &mut self.art,
            &cfg.card_art,
            in_use.as_deref(),
            mode,
            busy,
            &mut ask,
        );
        ask
    }
}

/// The name shown for a recipe.
pub fn display_name(r: &Recipe) -> String {
    if r.recipe.name.is_empty() {
        r.recipe.id.clone()
    } else {
        r.recipe.name.clone()
    }
}

/// Seconds as "3h 12m" (or "5m").
pub fn played_text(secs: u64) -> String {
    let m = secs / 60;
    match (m / 60, m % 60) {
        (0, m) => format!("{m}m"),
        (h, m) => format!("{h}h {m}m"),
    }
}

/// The id of the base profile (`bases/*.toml` near the recipe) that the
/// game folder matches, if one does.
pub(crate) fn match_base(recipe_path: &Path, game: &Path) -> Option<String> {
    let dir = recipe_path
        .ancestors()
        .skip(1)
        .map(|d| d.join("bases"))
        .find(|d| d.is_dir())?;
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    let bases: Vec<Base> = files
        .iter()
        .filter_map(|p| toml::from_str::<Base>(&std::fs::read_to_string(p).ok()?).ok())
        // A recipe naming any other id would not load.
        .filter(|b| recipe::is_base_id(&b.base.id))
        .collect();
    // A game built from an APK names its APK; others by their files.
    if let Some(b) = bases
        .iter()
        .find(|b| recipe::check_apk(b, game) == Some(true))
    {
        return Some(b.base.id.clone());
    }
    let v = c2_mods::pack::vanilla_files(&[game.to_path_buf()]).ok()?;
    bases
        .iter()
        .filter(|b| b.base.apk.is_empty() && !b.files.is_empty())
        .find(|b| {
            let (missing, bad) = recipe::check_base(b, &v);
            missing.is_empty() && bad.is_empty()
        })
        .map(|b| b.base.id.clone())
}

/// `name` as a recipe id: lower case letters, digits and `-`.
pub fn id_from(name: &str) -> String {
    let mut id = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c.to_ascii_lowercase());
        } else if !id.ends_with('-') && !id.is_empty() {
            id.push('-');
        }
    }
    let id = id.trim_end_matches('-').to_string();
    if id.is_empty() {
        "my-instance".into()
    } else {
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_platform_is_offered_after_build() {
        let all: Vec<_> = Destination::builds(crate::Mode::Full)
            .iter()
            .map(|(d, _)| *d)
            .collect();
        assert_eq!(
            all,
            [
                Destination::Windows,
                Destination::Android,
                Destination::ThreeDs,
                Destination::WiiU
            ]
        );
        assert_eq!(Destination::builds(crate::Mode::ThreeDs).len(), 1);
        assert_eq!(Destination::builds(crate::Mode::WiiU).len(), 1);
    }

    /// The phone plays and builds nothing for other devices.
    #[test]
    fn the_phone_plays_and_builds_nothing() {
        assert!(Destination::builds(crate::Mode::Phone).is_empty());
        assert!(crate::Mode::Phone.plays());
        assert!(!crate::Mode::ThreeDs.plays());
    }

    #[test]
    fn a_recipe_that_fails_to_load_is_listed_with_its_reason() {
        let dir = std::env::temp_dir().join(format!("c2rs-unloadable-{}", std::process::id()));
        let sub = dir.join("mine");
        std::fs::create_dir_all(&sub).expect("dir");
        std::fs::write(dir.join("good.toml"), "[recipe]\nid = \"good\"\n").expect("good");
        std::fs::write(
            sub.join("bad.toml"),
            "[recipe]\nid = \"bad\"\n[[mods]]\nid = \"m\"\n",
        )
        .expect("bad");
        let mut list = List::default();
        list.scan(dir.clone(), &Config::default());
        std::fs::remove_dir_all(&dir).expect("clean");
        assert_eq!(list.items.len(), 1);
        assert_eq!(list.unloadable.len(), 1);
        let u = &list.unloadable[0];
        assert!(u.shown.ends_with("bad.toml") && !u.shown.contains("c2rs-unloadable"));
        assert!(u.reason.contains("lists no files"), "{}", u.reason);
    }

    #[test]
    fn ids_from_file_names() {
        assert_eq!(id_from("My Test Game 2"), "my-test-game-2");
        assert_eq!(id_from("  --  "), "my-instance");
        assert_eq!(id_from("c2_everything"), "c2-everything");
    }
}
