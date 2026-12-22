//! The instance editor (owner, 2026-11-02: "an edit option in the gui and
//! also a clone option so people can easily tweak a recipe"; reworked
//! 2026-11-05 into pages): Base game (`base_tab`: the instance's name, its
//! game folder checked against the recipe's base hashes and pinned
//! overlays), Add-ons (`entries`: standalone games and add-ons, each with
//! its folder, load order and parts), Balance (`instance`) and, when
//! Settings shows it, Advanced (the base game's parts and a panel for each
//! advanced recipe section). The recipe (shareable: credits, links, hashes) is written
//! over its file on save; the folders (`Draft`) are kept by the launcher.

mod area_rules;
mod base_tab;
mod dhc;
mod dhc_preview;
mod dhc_theme;
mod ecosystem;
mod map_groups;
pub use base_tab::BaseAsk;
pub use reuse::{Key as ReuseKey, Other, Verdict as ReuseVerdict};
mod behavior;
mod creature;
mod entries;
mod flee;
#[cfg(feature = "hands-editor")]
mod hands;
#[cfg(feature = "hands-editor")]
pub(crate) mod hands_import;
#[cfg(feature = "hands-editor")]
mod hands_read;
#[cfg(feature = "hands-editor")]
mod hands_session;
#[cfg(feature = "hands-editor")]
mod hands_view;
mod hunt;
mod instance;
pub(crate) use instance::bases as play_bases;
mod mission_map;
mod mission_rules;
mod missions;
mod missions_touch;
mod pick;
mod predation;
mod reuse;
mod reuse_ui;
mod rules;
mod weapons;
mod world;
mod world_edit;
mod world_map;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use c2_mods::recipe::{self, Recipe, RecipeMod};
use eframe::egui::{self, Color32, RichText};

use crate::theme;

/// Which list an entry is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Overlay,
    Standalone,
    AddOn,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::Overlay => "Overlays",
            Kind::Standalone => "Standalone games",
            Kind::AddOn => "Add-ons",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Kind::Overlay => "copied over the base game first",
            Kind::Standalone => "combined beside the base game",
            Kind::AddOn => "in load order: later ones win",
        }
    }

    fn empty(self) -> &'static str {
        match self {
            Kind::Overlay => "No overlays.",
            Kind::Standalone => "No standalone games.",
            Kind::AddOn => "No add-ons yet. Drop their folders on the window, or use Add folders.",
        }
    }
}

/// The instance's own folders, kept by the launcher (not in the recipe,
/// which is shareable): its game, any unpinned overlays over it, and each
/// entry's folder.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Draft {
    pub game: Option<PathBuf>,
    pub overlays: Vec<PathBuf>,
    pub folders: BTreeMap<String, PathBuf>,
    /// `RecipeUse::base_removed`.
    pub base_removed: bool,
}

impl Draft {
    /// The game and its overlays, in order.
    pub fn game_dirs(&self) -> Vec<PathBuf> {
        self.game.iter().chain(&self.overlays).cloned().collect()
    }
}

/// Which base profile the instance's game folder is (read off the UI
/// thread from the hashes in `bases/*.toml`).
#[derive(Debug, Clone, PartialEq)]
enum BaseMatch {
    Unchecked,
    Checking(PathBuf),
    Done(PathBuf, Option<String>),
}

pub struct Editor {
    pub path: PathBuf,
    pub recipe: Recipe,
    saved: Recipe,
    /// The file + New or Clone made, until it is first saved: Cancel
    /// removes it while it still holds these bytes.
    pub unsaved_file: Option<Vec<u8>>,
    pub draft: Draft,
    saved_draft: Draft,
    /// Base profile ids found beside the recipe (`bases/*.toml`).
    bases: Vec<String>,
    base_match: BaseMatch,
    /// The base id last looked up, and whether it is built from an APK.
    apk_base: Option<(String, bool)>,
    /// "Remove from instance" is asking to be confirmed.
    confirm_remove: bool,
    /// A game folder was just picked: its base profile becomes the
    /// recipe's once read.
    take_base: bool,
    adding: bool,
    /// Folders still to pin, one job at a time.
    queue: Vec<(Kind, PathBuf)>,
    note: Option<(String, Color32)>,
    extras: instance::Extras,
    /// The player's other instances, for Choose from list.
    others: Vec<reuse::Other>,
    reuse: Option<reuse_ui::Reuse>,
    checks: reuse_ui::Checks,
    /// Entries being pinned again after Choose from list, by folder.
    pin_meta: BTreeMap<PathBuf, RecipeMod>,
}

/// The ids of the base profiles in the first `bases/` folder beside or
/// above `recipe_path`.
fn base_ids(recipe_path: &Path) -> Vec<String> {
    let Some(dir) = recipe_path
        .ancestors()
        .skip(1)
        .map(|d| d.join("bases"))
        .find(|d| d.is_dir())
    else {
        return Vec::new();
    };
    let mut ids: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let t = std::fs::read_to_string(e.path()).ok()?;
            Some(toml::from_str::<recipe::Base>(&t).ok()?.base.id)
        })
        // A recipe naming any other id would not load.
        .filter(|id| recipe::is_base_id(id))
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// The recipe with entry `id` taken out of every list, the load order and
/// the resolutions it wins.
pub fn remove_entry(r: &mut Recipe, id: &str) {
    for list in [&mut r.overlays, &mut r.standalones, &mut r.mods] {
        list.retain(|m| m.id != id);
    }
    r.load_order.order.retain(|o| o != id);
    r.resolve.retain(|x| x.winner != id);
    if r.standalones.is_empty() {
        r.combine = None;
    }
}

/// The add-ons' ids in load order (the recipe's `load_order`, else as listed).
pub fn add_on_order(r: &Recipe) -> Vec<String> {
    if r.load_order.order.is_empty() {
        r.mods.iter().map(|m| m.id.clone()).collect()
    } else {
        r.load_order.order.clone()
    }
}

/// Add-on `id` moved `by` places in the load order (the list kept in the
/// same order, so the file reads as it loads).
pub fn move_add_on(r: &mut Recipe, id: &str, by: isize) {
    let mut order = add_on_order(r);
    let Some(i) = order.iter().position(|o| o == id) else {
        return;
    };
    let j = i as isize + by;
    if j < 0 || j as usize >= order.len() {
        return;
    }
    order.swap(i, j as usize);
    r.mods
        .sort_by_key(|m| order.iter().position(|o| *o == m.id).unwrap_or(usize::MAX));
    r.load_order.order = order;
}

/// Puts a pinned entry in its list (an add-on last in the load order).
/// Refused if the recipe has an entry by that id already.
pub fn add_entry(r: &mut Recipe, kind: Kind, m: RecipeMod) -> Result<(), String> {
    if recipe::entries(r).any(|(_, e, _)| e.id == m.id) {
        return Err(format!("the recipe has '{}' already", m.id));
    }
    match kind {
        Kind::Overlay => r.overlays.push(m),
        Kind::Standalone => {
            r.standalones.push(m);
            r.combine.get_or_insert_with(|| recipe::Combine {
                ambients: "tied".into(),
            });
        }
        Kind::AddOn => {
            if !r.load_order.order.is_empty() {
                r.load_order.order.push(m.id.clone());
            }
            r.mods.push(m);
        }
    }
    Ok(())
}

/// A recipe saved at a new path: its id and name from the file name.
pub fn renamed_for(r: &Recipe, to: &Path) -> Recipe {
    let stem = to
        .file_stem()
        .map_or(String::new(), |s| s.to_string_lossy().into_owned());
    let mut r = r.clone();
    r.recipe.id = crate::instances::id_from(&stem);
    r.recipe.name = stem;
    r
}

impl Editor {
    /// The recipe at `path`, with the instance's folders as last kept.
    pub fn open(path: &Path, draft: Draft) -> Result<Self, String> {
        let r = Recipe::load(path).map_err(|e| e.to_string())?;
        Ok(Editor {
            extras: instance::Extras::new(&r),
            path: path.to_path_buf(),
            saved: r.clone(),
            unsaved_file: None,
            recipe: r,
            saved_draft: draft.clone(),
            draft,
            bases: base_ids(path),
            base_match: BaseMatch::Unchecked,
            apk_base: None,
            confirm_remove: false,
            take_base: false,
            adding: false,
            queue: Vec::new(),
            note: None,
            others: Vec::new(),
            reuse: None,
            checks: Default::default(),
            pin_meta: BTreeMap::new(),
        })
    }

    /// The game Play builds on: the game and its overlays, those the recipe
    /// pins included.
    pub(crate) fn play_bases(&self) -> Vec<PathBuf> {
        play_bases(&self.recipe, &self.draft.game_dirs(), &self.draft.folders)
    }

    /// The settings as the launcher writes them, taken as the saved ones
    /// (so opening an instance is not a change).
    pub fn settle_settings(&mut self, s: c2_mods::recipe::Settings) {
        self.recipe.settings = s.clone();
        self.saved.settings = s;
    }

    pub fn changed(&self) -> bool {
        self.recipe != self.saved || self.draft != self.saved_draft
    }

    /// Pinning folders (the editor waits for it).
    pub fn working(&self) -> bool {
        self.adding || !self.queue.is_empty()
    }

    /// Reading the instance's values (the editor stays usable).
    pub fn reading(&self) -> bool {
        self.extras.reading() || matches!(self.base_match, BaseMatch::Checking(_))
    }

    /// The saved recipe's settings (to put the launcher back on discard).
    pub fn saved_settings(&self) -> &c2_mods::recipe::Settings {
        &self.saved.settings
    }

    /// The instance's id as last saved, which the game goes by.
    pub fn saved_id(&self) -> &str {
        &self.saved.recipe.id
    }

    /// The instance as the launcher keeps it.
    pub fn to_use(&self, on: bool) -> crate::config::RecipeUse {
        crate::config::RecipeUse {
            path: self.path.clone(),
            game: self.draft.game.clone(),
            overlays: Some(self.draft.overlays.clone()),
            folders: self.draft.folders.clone(),
            on,
            base_removed: self.draft.base_removed && self.draft.game.is_none(),
        }
    }

    pub(crate) fn values_read(
        &mut self,
        values: c2_mods::balance::Balance,
        game: c2_mods::map_group::BuiltGame,
    ) {
        self.extras.values_read(values, game);
    }

    #[cfg(feature = "hands-editor")]
    pub(crate) fn hands_weapons_read(&mut self, list: Vec<c2_mods::hands_list::HandsWeapon>) {
        self.extras.hands.arrived(list);
    }

    pub(crate) fn catalog_read(&mut self, catalog: c2_mods::variants::Catalog) {
        self.extras.catalog_read(catalog);
    }

    pub(crate) fn overview_read(&mut self, area: String, rgba: Vec<u8>) {
        self.extras.overview_read(area, rgba);
    }

    pub(crate) fn base_matched(&mut self, game: PathBuf, id: Option<String>) {
        if self.base_match != BaseMatch::Checking(game.clone()) {
            return;
        }
        if self.take_base {
            self.take_base = false;
            if let Some(id) = &id {
                self.recipe.recipe.base = id.clone();
            }
        }
        self.base_match = BaseMatch::Done(game, id);
    }

    pub(crate) fn pinned(&mut self, kind: Kind, mut entry: RecipeMod, dir: PathBuf) {
        self.adding = false;
        reuse_ui::pin_meta_apply(&mut self.pin_meta, &dir, &mut entry);
        let id = entry.id.clone();
        self.note = Some(match add_entry(&mut self.recipe, kind, entry) {
            Ok(()) => {
                self.draft.folders.insert(id.clone(), dir);
                (format!("Added '{id}'."), theme::text())
            }
            Err(e) => (format!("Not added: {e}"), theme::red()),
        });
    }

    pub(crate) fn failed(&mut self, error: &str) {
        self.extras.failed(error);
        if let BaseMatch::Checking(g) = &self.base_match {
            self.base_match = BaseMatch::Done(g.clone(), None);
        }
        if self.adding {
            self.note = Some((format!("Not added: {error}"), theme::red()));
        }
        self.adding = false;
    }

    /// The game folder (the game in it, when a download's parent is given).
    pub fn set_game(&mut self, dir: PathBuf) {
        self.draft.game = Some(crate::config::game_root(&dir));
        self.draft.base_removed = false;
        self.base_match = BaseMatch::Unchecked;
        self.take_base = true;
        self.extras.refresh_list();
    }

    /// Takes the instance's game away, to be kept on Save. Nothing on disk
    /// is touched.
    pub(crate) fn remove_game(&mut self) {
        self.draft.game = None;
        self.draft.base_removed = true;
        self.base_match = BaseMatch::Unchecked;
        self.take_base = false;
        self.extras.refresh_list();
    }

    /// Whether the instance has a game that was built from an APK. A
    /// folder that is gone is judged by the base the recipe expects.
    fn has_apk_game(&mut self) -> bool {
        let Some(game) = &self.draft.game else {
            return false;
        };
        if crate::recipe_page::holds_game(game) {
            return crate::config::find_ci(game, c2_mods::mobile_base::SOURCE_APK).is_some()
                || crate::config::is_phone_game(game);
        }
        let id = &self.recipe.recipe.base;
        if self.apk_base.as_ref().is_none_or(|(seen, _)| seen != id) {
            let apk =
                recipe::load_base(&self.path, &self.recipe).is_some_and(|b| !b.base.apk.is_empty());
            self.apk_base = Some((id.clone(), apk));
        }
        self.apk_base.as_ref().is_some_and(|(_, apk)| *apk)
    }

    /// An answer to one of the editor's pick requests.
    pub fn picked(&mut self, intent: crate::pick::Intent, mut paths: Vec<PathBuf>) {
        use crate::pick::Intent;
        match intent {
            Intent::BaseFolder => {
                if let Some(p) = paths.pop() {
                    self.set_game(p);
                }
            }
            Intent::Pins(kind) => self.queue_pins(kind, paths),
            Intent::EntryFolder(id) => {
                if let Some(dir) = paths.pop() {
                    self.draft.folders.insert(id, dir);
                }
            }
            _ => {}
        }
    }

    /// Folders to pin as `kind` entries, one after another.
    pub fn queue_pins(&mut self, kind: Kind, dirs: Vec<PathBuf>) {
        self.queue.extend(dirs.into_iter().map(|d| (kind, d)));
    }

    /// Starts the next waiting job (a pin, or reading the game's base), if
    /// the launcher's worker is free.
    pub fn pump(&mut self, handle: &mut crate::jobs::Handle) {
        if self.adding || handle.busy() {
            return;
        }
        if !self.queue.is_empty() {
            let (kind, dir) = self.queue.remove(0);
            self.add_from(kind, dir, self.draft.game_dirs(), handle);
            return;
        }
        let game = self.draft.game.clone();
        if let (BaseMatch::Unchecked, Some(game)) = (&self.base_match, game) {
            let recipe = self.path.clone();
            let g = game.clone();
            match handle.start_task("Reading the base game", move |_| {
                crate::jobs::recipe_edit::match_base(recipe, g)
            }) {
                Ok(()) => self.base_match = BaseMatch::Checking(game),
                Err(e) => {
                    self.note = Some((e, theme::red()));
                    self.base_match = BaseMatch::Done(game, None);
                }
            }
            return;
        }
        if let Some((key, entry)) = self.checks.next() {
            let task = move |_: &crate::jobs::Job| crate::jobs::recipe_edit::verify(key, entry);
            if let Err(e) = handle.start_task("Checking a mod folder", task) {
                self.note = Some((e, theme::red()));
            }
        }
    }

    /// Pins the folder (hashing its files) off the UI thread. An add-on
    /// is read against `game_dirs` (its `_RES.TXT` changes are what it
    /// pins with).
    fn add_from(
        &mut self,
        kind: Kind,
        dir: PathBuf,
        game_dirs: Vec<PathBuf>,
        handle: &mut crate::jobs::Handle,
    ) {
        if self.adding || handle.busy() {
            return;
        }
        match handle.start_task("Pinning recipe entry", move |_| {
            crate::jobs::recipe_edit::pin(kind, dir, game_dirs)
        }) {
            Ok(()) => {
                self.adding = true;
                self.note = Some(("Pinning its files...".into(), theme::text()));
            }
            Err(e) => self.failed(&e),
        }
    }

    /// Takes an entry out (with its folder).
    pub fn remove(&mut self, id: &str) {
        remove_entry(&mut self.recipe, id);
        self.draft.folders.remove(id);
        self.note = Some((format!("Removed '{id}'."), theme::text()));
    }

    /// Back to the instance as last saved.
    pub fn discard(&mut self) {
        self.recipe = self.saved.clone();
        self.draft = self.saved_draft.clone();
        self.extras = instance::Extras::new(&self.recipe);
        self.base_match = BaseMatch::Unchecked;
        self.take_base = false;
        self.queue.clear();
        self.pin_meta.clear();
        self.note = Some(("Changes discarded.".into(), theme::text()));
    }

    /// Writes the recipe over its file (the comments at its top kept).
    pub fn save(&mut self) -> Result<(), String> {
        if self.working() {
            return Err("wait for the folders being added".into());
        }
        let ids: std::collections::HashSet<String> = recipe::entries(&self.recipe)
            .map(|(_, m, _)| m.id.clone())
            .collect();
        self.draft.folders.retain(|id, _| ids.contains(id));
        self.recipe.save(&self.path).map_err(|e| e.to_string())?;
        self.unsaved_file = None;
        self.saved = self.recipe.clone();
        self.saved_draft = self.draft.clone();
        self.note = Some(("Saved.".into(), theme::text()));
        Ok(())
    }

    /// The editor's last message.
    pub fn note_ui(&self, ui: &mut egui::Ui) {
        if self.working() {
            ui.spinner();
        }
        if let Some((n, c)) = &self.note {
            ui.label(RichText::new(n).color(*c));
        }
    }

    /// The Balance page: starting points, prices and scores.
    pub fn balance_ui(&mut self, ui: &mut egui::Ui, handle: &mut crate::jobs::Handle) {
        let game = self.draft.game_dirs();
        self.extras
            .balance_ui(ui, &mut self.recipe, &game, &self.draft.folders, handle)
    }

    /// The Add-ons page's species manager (`instance::species_ui`).
    pub fn species_ui(
        &mut self,
        ui: &mut egui::Ui,
        handle: &mut crate::jobs::Handle,
        tools: Option<&std::path::Path>,
        accept: &[String],
    ) {
        let game = self.draft.game_dirs();
        self.extras.species_ui(
            ui,
            &mut self.recipe,
            &self.path,
            &game,
            &self.draft.folders,
            accept,
            handle,
            tools,
        )
    }

    /// The Advanced page: the base game's parts, the instance rules
    /// (`rules`), weapon restrictions (`weapons`), weapon hands (`hands`), "Advanced Dinosaur
    /// Behavior and AI" (`predation`, `behavior`), the custom flee limits (`flee`), the
    /// hardcore hunt ruleset (`hunt`), the map editor for world zones
    /// (`world`), the spawn ecosystem (`ecosystem`), the DHC OS terminal's
    /// rules (`dhc`) and the mission editor (`missions`), a panel each. The
    /// phone shows only the panels `advanced_panels` lists for it.
    pub fn advanced_ui(
        &mut self,
        ui: &mut egui::Ui,
        handle: &mut crate::jobs::Handle,
        mode: crate::Mode,
    ) {
        use crate::app::panel;
        let game = self.draft.game_dirs();
        let (r, extras, folders) = (&mut self.recipe, &mut self.extras, &self.draft.folders);
        for (i, p) in advanced_panels(mode).iter().enumerate() {
            if i > 0 {
                ui.add_space(6.0);
            }
            match p {
                AdvancedPanel::BaseParts if game.is_empty() => {
                    ui.label(
                        RichText::new("Choose the base game first (Base game page).")
                            .color(theme::red()),
                    );
                }
                AdvancedPanel::BaseParts => {
                    panel(ui, |ui| extras.base_parts_ui(ui, r, &game, folders));
                }
                AdvancedPanel::MobileLayout => panel(ui, |ui| {
                    ui.checkbox(
                        &mut r.settings.mobile_card_layout,
                        "Mobile card layout: six maps, dinosaurs or weapons per page",
                    );
                    ui.label("perfect for the modded dinosaurs that includes dinosaur summaries in the artwork png's!");
                    ui.small(crate::touch::MOBILE_LAYOUT_NOTE.get());
                }),
                AdvancedPanel::Times => {
                    panel(ui, |ui| rules::times_ui(ui, &mut r.settings.rules));
                }
                AdvancedPanel::Locks => {
                    panel(ui, |ui| rules::locks_ui(ui, &mut r.settings.rules));
                }
                AdvancedPanel::Gear => {
                    panel(ui, |ui| rules::gear_ui(ui, &mut r.settings.rules));
                }
                AdvancedPanel::Spawn => {
                    panel(ui, |ui| extras.spawn_ui(ui, r, &game, folders, handle));
                }
                AdvancedPanel::Weapons => {
                    panel(ui, |ui| extras.weapons_ui(ui, r, &game, folders, handle));
                }
                #[cfg(feature = "hands-editor")]
                AdvancedPanel::Hands => {
                    panel(ui, |ui| extras.hands_ui(ui, r, &game, folders, handle));
                }
                AdvancedPanel::Predation => {
                    panel(ui, |ui| extras.predation_ui(ui, r, &game, folders, handle));
                }
                AdvancedPanel::Behavior => {
                    panel(ui, |ui| extras.behavior_ui(ui, r, &game, folders, handle));
                }
                AdvancedPanel::Flee => {
                    panel(ui, |ui| extras.flee_ui(ui, r, &game, folders, handle));
                }
                AdvancedPanel::Hunt => {
                    panel(ui, |ui| extras.hunt_ui(ui, r, &game, folders, handle));
                }
                AdvancedPanel::World => {
                    panel(ui, |ui| extras.world_ui(ui, r, &game, folders, handle));
                }
                AdvancedPanel::Ecosystem => {
                    panel(ui, |ui| extras.ecosystem_ui(ui, r, &game, folders, handle));
                }
                AdvancedPanel::Dhc => {
                    panel(ui, |ui| extras.dhc_ui(ui, r, &game, folders, handle));
                }
                AdvancedPanel::Missions => {
                    let terminal_on = crate::game_cfg::terminal(&self.saved.recipe.id);
                    panel(ui, |ui| {
                        extras.missions_ui(ui, r, terminal_on, &game, folders, handle)
                    });
                }
            }
        }
    }

    /// Whether the weapon hands editor was asked for (from the Advanced
    /// page or an instance's Options): the launcher shows its page.
    #[cfg(feature = "hands-editor")]
    pub fn hands_requested(&self) -> bool {
        self.extras.hands_wanted.is_some()
    }

    /// Asks for the weapon hands editor, at the first gun.
    #[cfg(feature = "hands-editor")]
    pub fn open_hands(&mut self) {
        self.extras.hands_wanted = Some(None);
    }

    /// The weapon hands editor's page; true when it was closed.
    #[cfg(feature = "hands-editor")]
    pub fn hands_page(&mut self, ui: &mut egui::Ui, handle: &mut crate::jobs::Handle) -> bool {
        let game = self.draft.game_dirs();
        self.extras
            .hands_page(ui, &mut self.recipe, &game, &self.draft.folders, handle)
    }

    /// A rules file dropped on the editor: its preview opens (an error
    /// text when it can't be read, or the editor has changes not saved).
    #[cfg(feature = "hands-editor")]
    pub fn hands_import_file(&mut self, path: PathBuf) -> Result<(), String> {
        if self.hands_unused() {
            return Err("Save the changed guns first, then import.".into());
        }
        let ids = self.extras.hands.cached_ids();
        self.extras.start_import(
            hands::Source::File(path),
            &self.recipe.settings.hands,
            ids.as_ref(),
        );
        match self.extras.hands_note.take() {
            Some(e) if self.extras.hands_import.is_none() => Err(e),
            _ => Ok(()),
        }
    }

    /// Whether the editor holds guns changed and not saved.
    #[cfg(feature = "hands-editor")]
    pub fn hands_unused(&self) -> bool {
        self.extras
            .hands_editor
            .as_ref()
            .is_some_and(|e| !e.session.unused().is_empty())
    }

    /// Reads the instance's areas, animals and weapons again (after its
    /// base game or add-ons changed).
    pub fn refresh_list(&mut self) {
        self.extras.refresh_list();
    }
}

/// A panel of the Advanced page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AdvancedPanel {
    BaseParts,
    MobileLayout,
    Times,
    Locks,
    Gear,
    Spawn,
    Weapons,
    #[cfg(feature = "hands-editor")]
    Hands,
    Predation,
    Behavior,
    Flee,
    Hunt,
    World,
    Ecosystem,
    Dhc,
    Missions,
}

/// The Advanced page's panels in `mode`, in page order. The phone keeps the
/// ones that fit a narrow touch screen; the wide tables and map editors stay
/// on the PC.
pub(crate) fn advanced_panels(mode: crate::Mode) -> Vec<AdvancedPanel> {
    use AdvancedPanel::*;
    if mode == crate::Mode::Phone {
        return vec![
            BaseParts,
            MobileLayout,
            Times,
            Locks,
            Gear,
            Weapons,
            #[cfg(feature = "hands-editor")]
            Hands,
            Missions,
        ];
    }
    vec![
        BaseParts,
        MobileLayout,
        Times,
        Locks,
        Gear,
        Spawn,
        Weapons,
        #[cfg(feature = "hands-editor")]
        Hands,
        Predation,
        Behavior,
        Flee,
        Hunt,
        World,
        Ecosystem,
        Dhc,
        Missions,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phone_advanced_page_lists_only_its_panels() {
        use AdvancedPanel::*;
        let phone = advanced_panels(crate::Mode::Phone);
        assert_eq!(
            phone[..6],
            [BaseParts, MobileLayout, Times, Locks, Gear, Weapons]
        );
        assert_eq!(
            phone.len(),
            if cfg!(feature = "hands-editor") { 8 } else { 7 }
        );
        assert_eq!(phone.last(), Some(&Missions));
    }

    #[test]
    fn the_pc_advanced_page_keeps_every_panel_in_order() {
        let pc = advanced_panels(crate::Mode::Full);
        assert_eq!(
            pc.len(),
            if cfg!(feature = "hands-editor") {
                16
            } else {
                15
            }
        );
        assert_eq!(pc[5], AdvancedPanel::Spawn);
        assert_eq!(pc.last(), Some(&AdvancedPanel::Missions));
    }

    fn entry(id: &str) -> RecipeMod {
        RecipeMod {
            id: id.into(),
            ..Default::default()
        }
    }

    fn sample() -> Recipe {
        Recipe {
            mods: vec![entry("a"), entry("b"), entry("c")],
            load_order: recipe::LoadOrder {
                order: vec!["a".into(), "b".into(), "c".into()],
            },
            standalones: vec![entry("game")],
            combine: Some(recipe::Combine {
                ambients: "tied".into(),
            }),
            resolve: vec![recipe::Resolve {
                path: "HUNTDAT/X.CAR".into(),
                entry: String::new(),
                winner: "b".into(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn removing_an_entry_takes_its_order_and_wins() {
        let mut r = sample();
        remove_entry(&mut r, "b");
        assert_eq!(add_on_order(&r), ["a", "c"]);
        assert!(r.resolve.is_empty());
        remove_entry(&mut r, "game");
        assert!(r.standalones.is_empty() && r.combine.is_none());
    }

    #[test]
    fn add_ons_move_in_the_load_order() {
        let mut r = sample();
        move_add_on(&mut r, "c", -1);
        assert_eq!(add_on_order(&r), ["a", "c", "b"]);
        let ids: Vec<&str> = r.mods.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["a", "c", "b"]);
        // Past either end: nothing.
        move_add_on(&mut r, "a", -1);
        assert_eq!(add_on_order(&r), ["a", "c", "b"]);
    }

    #[test]
    fn an_entry_is_added_once() {
        let mut r = sample();
        add_entry(&mut r, Kind::AddOn, entry("d")).expect("added");
        assert_eq!(add_on_order(&r), ["a", "b", "c", "d"]);
        assert!(add_entry(&mut r, Kind::Overlay, entry("a")).is_err());
        let mut r = Recipe::default();
        add_entry(&mut r, Kind::Standalone, entry("g")).expect("added");
        assert_eq!(r.combine.map(|c| c.ambients).as_deref(), Some("tied"));
    }

    /// Saving keeps the file's comments, at the top and further down
    /// (`Recipe::to_toml_over`).
    #[test]
    fn saving_keeps_the_files_comments() {
        let dir = std::env::temp_dir().join(format!("c2-edit-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("x.toml");
        let old = "# How to get it\n#   c2-pc play ...\n\n[recipe]\n# kept\nid = \"x\"\n\
                   name = \"X\"   # shown\n";
        std::fs::write(&path, old).expect("write");
        let mut ed = Editor::open(&path, Draft::default()).expect("open");
        ed.recipe.recipe.name = "Y".into();
        ed.save().expect("save");
        let text = std::fs::read_to_string(&path).expect("read");
        assert_eq!(
            text,
            "# How to get it\n#   c2-pc play ...\n\n[recipe]\n# kept\nid = \"x\"\n\
             name = \"Y\"   # shown\n"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_copy_takes_its_file_name() {
        let r = sample();
        let c = renamed_for(&r, Path::new("/x/recipes/My Copy.toml"));
        assert_eq!(
            (c.recipe.id.as_str(), c.recipe.name.as_str()),
            ("my-copy", "My Copy")
        );
    }
}

#[cfg(test)]
mod job_tests {
    use super::*;

    #[test]
    fn pinning_cannot_overlap_and_completed_entry_is_applied_once() {
        let temp = crate::publish::tests::Temp::new();
        let path = temp.0.join("recipe.toml");
        std::fs::write(&path, "[recipe]\nid = 'test'\n").unwrap();
        let dir = temp.0.join("overlay");
        std::fs::create_dir_all(dir.join("HUNTDAT")).unwrap();
        std::fs::write(dir.join("HUNTDAT/X.CAR"), b"synthetic").unwrap();
        std::fs::write(dir.join("HUNTDAT/_RES.TXT"), b"synthetic config").unwrap();
        let mut editor = Editor::open(&path, Draft::default()).unwrap();
        let mut handle = crate::jobs::Handle::default();
        editor.queue_pins(Kind::Overlay, vec![dir.clone()]);
        editor.pump(&mut handle);
        editor.add_from(Kind::Standalone, dir.clone(), vec![], &mut handle);
        assert!(handle.start("overlap", vec![]).is_err());
        let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while handle.result().is_none() {
            assert!(std::time::Instant::now() < until);
            std::thread::yield_now();
        }
        assert!(editor.working());
        match handle.poll() {
            Some(Ok(crate::jobs::Completion::Pinned(pinned))) => {
                let (kind, entry, folder) = *pinned;
                editor.pinned(kind, entry, folder);
            }
            _ => panic!("expected pinned entry"),
        }
        assert!(!editor.working());
        assert_eq!(editor.recipe.overlays.len(), 1);
        assert!(editor.recipe.standalones.is_empty());
        assert_eq!(editor.draft.folders.get("overlay"), Some(&dir));
        assert!(handle.poll().is_none());
    }
}

/// Without the weapon hands editor (the Android app): the same calls, doing
/// nothing, so the pages that open it need no second set of branches. The
/// recipe's `[[settings.hands]]` entries stay as they are.
#[cfg(not(feature = "hands-editor"))]
impl Editor {
    pub fn hands_requested(&self) -> bool {
        false
    }

    pub fn open_hands(&mut self) {}

    /// Closed at once.
    pub fn hands_page(&mut self, _ui: &mut egui::Ui, _handle: &mut crate::jobs::Handle) -> bool {
        true
    }

    pub fn hands_import_file(&mut self, _path: PathBuf) -> Result<(), String> {
        Err("This build has no weapon hands editor.".into())
    }

    pub fn hands_unused(&self) -> bool {
        false
    }
}
