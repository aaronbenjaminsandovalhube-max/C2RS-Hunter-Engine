//! The recipe editor's instance settings: a new hunter's points and each
//! area's, animal's and weapon's price and score (the recipe's
//! `[settings.balance]`, edited as on the Balance tab), the areas, animals
//! and weapons of the base game left out (`[recipe.skip]`, so add-ons or
//! standalones can stand in for them), and those of each standalone game
//! (its entry's `skip`, picked as on the Add-ons tab).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use c2_mods::balance::Balance;
use c2_mods::map_group::BuiltGame;
use c2_mods::recipe::{Recipe, RecipeMod};
use c2_mods::standalone::Parts;
use eframe::egui::{self, RichText};

use crate::app::{help, panel};
use crate::jobs::balance::Instance;
use crate::theme;

mod variants;

#[derive(Default)]
pub(super) struct Extras {
    /// Edits the recipe's balance (copied back on each change).
    balance: crate::balance::Editor,
    /// The instance's own values, and the game they were read for.
    values: Option<Balance>,
    /// What the recipe's Worlds are resolved against, read with `values`.
    pub(super) built: BuiltGame,
    read_for: Option<Instance>,
    reading: bool,
    error: Option<String>,
    /// The dinosaurs and maps the Variant manager can pick, and the
    /// instance they were read for.
    catalog: Option<c2_mods::variants::Catalog>,
    catalog_for: Option<Instance>,
    catalog_reading: bool,
    catalog_error: Option<String>,
    variants: variants::Editor,
    /// Each standalone folder's parts (`None`: not a game).
    parts: HashMap<PathBuf, Option<Parts>>,
    /// The base game's parts, and the folders (game, overlays) read.
    base_parts: Option<(Vec<PathBuf>, Option<Parts>)>,
    addon_names: Option<(Instance, Vec<(String, String)>)>,
    /// The weapons the hands editor lists (`super::hands_read`).
    #[cfg(feature = "hands-editor")]
    pub(super) hands: super::hands_read::Weapons,
    /// The hands editor, while it has been opened (`hands_page`).
    #[cfg(feature = "hands-editor")]
    pub(super) hands_editor: Option<super::hands_view::Editor>,
    /// A request to open it: `Some(None)` at the first gun, else at the
    /// model with that id.
    #[cfg(feature = "hands-editor")]
    pub(super) hands_wanted: Option<Option<String>>,
    /// An import waiting for Apply (what it comes from, what it does).
    #[cfg(feature = "hands-editor")]
    pub(super) hands_import: Option<(String, super::hands_import::Plan)>,
    /// What the last import said.
    #[cfg(feature = "hands-editor")]
    pub(super) hands_note: Option<String>,
    /// The model to select once the editor is there.
    #[cfg(feature = "hands-editor")]
    pub(super) hands_select: Option<String>,
    /// The map editor (`super::world`).
    pub(super) world: super::world::State,
    /// The mission editor's own map (`super::mission_map`).
    pub(super) mission_map: super::world::State,
}

/// The game folder in `dir` (the folder as given, if none is found).
fn root(dir: &Path) -> PathBuf {
    c2_mods::pack::find_game_root(dir).unwrap_or_else(|| dir.to_path_buf())
}

/// The base game Play builds on: `game` (the game, then its overlays), or
/// the game and the recipe's own overlays when it lists them (those with a
/// known folder).
pub(crate) fn bases(
    r: &Recipe,
    game: &[PathBuf],
    folders: &BTreeMap<String, PathBuf>,
) -> Vec<PathBuf> {
    match game.first() {
        Some(first) if !r.overlays.is_empty() => std::iter::once(first.clone())
            .chain(
                r.overlays
                    .iter()
                    .filter_map(|m| folders.get(&m.id))
                    .map(|d| root(d)),
            )
            .collect(),
        _ => game.to_vec(),
    }
}

/// The game `r` makes over `game` (the game, then its overlays) with the
/// entries' `folders`, as Play builds it; and the ids of the entries whose
/// folder isn't known (left out).
pub(super) fn instance(
    r: &Recipe,
    game: &[PathBuf],
    folders: &BTreeMap<String, PathBuf>,
) -> (Option<Instance>, Vec<String>) {
    let mut missing = Vec::new();
    let mut found = |m: &RecipeMod| {
        let f = folders.get(&m.id).cloned();
        if f.is_none() {
            missing.push(m.id.clone());
        }
        f
    };
    if game.is_empty() {
        return (None, Vec::new());
    }
    r.overlays.iter().for_each(|m| {
        found(m);
    });
    let bases = bases(r, game, folders);
    let ids: Vec<String> = r.standalones.iter().map(|m| m.id.clone()).collect();
    let all_unlisted = c2_mods::variants::unlisted(&r.variants, &ids);
    let mut standalone_ids = Vec::new();
    let mut unlisted = Vec::new();
    let standalones = r
        .standalones
        .iter()
        .zip(all_unlisted)
        .filter_map(|(m, u)| {
            let dir = root(&found(m)?);
            standalone_ids.push(m.id.clone());
            unlisted.push(u);
            Some((dir, m.skip.clone()))
        })
        .collect();
    let by_id: HashMap<&str, &RecipeMod> = r.mods.iter().map(|m| (m.id.as_str(), m)).collect();
    let (mod_ids, mods) = super::add_on_order(r)
        .iter()
        .filter_map(|id| {
            by_id
                .get(id.as_str())
                .and_then(|m| Some((id.clone(), found(m)?)))
        })
        .unzip();
    let i = Instance {
        bases,
        base_skip: r.recipe.skip.clone(),
        standalones,
        standalone_ids,
        unlisted,
        mods,
        mod_ids,
        random_ambients: r.combine.as_ref().is_some_and(|c| c.ambients == "random"),
        scratch: crate::config::data_dir().join("recipe-balance"),
    };
    (Some(i), missing)
}

impl Extras {
    pub(super) fn new(r: &Recipe) -> Self {
        Extras {
            balance: crate::balance::Editor::over(r.settings.balance.clone().unwrap_or_default()),
            ..Default::default()
        }
    }

    /// The instance's values or the map editor's picture are being read.
    pub(super) fn reading(&self) -> bool {
        self.reading || self.hands_reading() || self.world.reading() || self.mission_map.reading()
    }

    /// The hands editor's weapons are being read (never, without the editor).
    fn hands_reading(&self) -> bool {
        #[cfg(feature = "hands-editor")]
        {
            self.hands.reading()
        }
        #[cfg(not(feature = "hands-editor"))]
        {
            false
        }
    }

    /// Reads the instance's values and parts again on the next frame.
    pub(super) fn refresh_list(&mut self) {
        crate::jobs::balance::forget_game();
        self.read_for = None;
        self.error = None;
        #[cfg(feature = "hands-editor")]
        {
            self.hands.forget();
            self.hands_editor = None;
        }
        self.parts.clear();
        self.base_parts = None;
        self.addon_names = None;
    }

    /// Inspect source entries before merging: merging discards duplicate names.
    pub(super) fn addon_collisions(
        &mut self,
        r: &Recipe,
        game: &[PathBuf],
        folders: &BTreeMap<String, PathBuf>,
    ) -> Vec<(String, String)> {
        let (Some(i), _) = instance(r, game, folders) else {
            return Vec::new();
        };
        if let Some((previous, names)) = &self.addon_names {
            if previous == &i {
                return names.clone();
            }
        }
        let mut names = Vec::new();
        if let Ok(base) = c2_mods::pack::vanilla(&i.bases) {
            for m in &r.mods {
                let Some(dir) = folders.get(&m.id) else {
                    continue;
                };
                for path in c2_mods::pack::expand_addons(dir) {
                    let Ok(source) = c2_mods::pack::load_mod(&base, &path) else {
                        continue;
                    };
                    for change in &source.res_changes {
                        use c2_mods::res_merge::{block_id, Change};
                        if let Change::Add { section, block }
                        | Change::Modify { section, block, .. } = change
                        {
                            if section.eq_ignore_ascii_case("characters") {
                                if let Some(name) = block_id(block) {
                                    names.push((m.id.clone(), name));
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut counts = HashMap::new();
        for (_, name) in &names {
            *counts.entry(name.clone()).or_insert(0usize) += 1;
        }
        names.retain(|(_, name)| counts[name] > 1);
        names.sort();
        names.dedup();
        self.addon_names = Some((i, names.clone()));
        names
    }

    pub(super) fn values_read(&mut self, values: Balance, built: BuiltGame) {
        self.values = Some(values);
        self.built = built;
        self.reading = false;
        self.error = None;
    }

    pub(super) fn catalog_read(&mut self, catalog: c2_mods::variants::Catalog) {
        self.catalog = Some(catalog);
        self.catalog_reading = false;
        self.catalog_error = None;
    }

    /// Reads the instance's dinosaurs and maps off the UI thread when the
    /// instance changed. Only one background read runs at a time, so a
    /// failure belongs to whichever read is pending.
    fn refresh_catalog(&mut self, i: &Instance, handle: &mut crate::jobs::Handle) {
        if self.catalog_reading || handle.busy() || self.catalog_for.as_ref() == Some(i) {
            return;
        }
        let job = i.clone();
        match handle.start_task("Reading the dinosaurs and maps for variants", move |_| {
            crate::jobs::balance::read_catalog(job)
        }) {
            Ok(()) => {
                self.catalog_for = Some(i.clone());
                self.catalog_reading = true;
                self.catalog_error = None;
            }
            Err(e) => self.catalog_error = Some(e),
        }
    }

    pub(super) fn failed(&mut self, error: &str) {
        if self.catalog_reading {
            self.catalog_error = Some(error.into());
            self.catalog = None;
            self.catalog_reading = false;
        }
        #[cfg(feature = "hands-editor")]
        self.hands.failed(error);
        self.world.failed(error);
        self.mission_map.failed(error);
        if self.reading {
            self.error = Some(error.into());
            self.values = None;
            // Not read again until something changes.
        }
        self.reading = false;
    }

    /// Reads the instance's values off the UI thread when it changed.
    fn refresh(&mut self, i: &Instance, handle: &mut crate::jobs::Handle) {
        if self.reading || handle.busy() || self.read_for.as_ref() == Some(i) {
            return;
        }
        let job = i.clone();
        match handle.start_task("Reading the instance's prices and scores", move |_| {
            crate::jobs::balance::read_instance(job)
        }) {
            Ok(()) => {
                self.read_for = Some(i.clone());
                self.reading = true;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// The parts of the base game picked (its own areas, animals and
    /// weapons, left out so add-ons or standalones can stand in for them):
    /// whether a choice changed.
    pub(super) fn base_parts_ui(
        &mut self,
        ui: &mut egui::Ui,
        r: &mut Recipe,
        game: &[PathBuf],
        folders: &BTreeMap<String, PathBuf>,
    ) -> bool {
        let dirs = bases(r, game, folders);
        if dirs.is_empty() {
            return false;
        }
        if self.base_parts.as_ref().is_none_or(|(d, _)| *d != dirs) {
            let p = c2_mods::standalone::base_parts(&dirs);
            self.base_parts = Some((dirs.clone(), p));
        }
        let Some((_, Some(p))) = &self.base_parts else {
            return false;
        };
        let tip = dirs
            .iter()
            .map(|d| d.display().to_string())
            .collect::<Vec<_>>()
            .join("\n");
        ui.label(
            RichText::new("The base game's parts")
                .color(theme::sand())
                .strong(),
        )
        .on_hover_text(tip);
        help(
            ui,
            "Untick its areas, animals or weapons to leave them out of this instance, and let \
             add-ons or standalone games stand in for them. What is kept is renumbered; add-ons \
             and standalone games come after it. Used on PC, in 3DS and Wii U packs.",
        );
        let s = &r.recipe.skip;
        let all_out = |n: usize, out: &[u32]| n > 0 && (1..=n as u32).all(|i| out.contains(&i));
        let gone: Vec<&str> = [
            ("areas", all_out(p.areas, &s.areas)),
            ("animals", all_out(p.huntables.len(), &s.huntables)),
            ("weapons", all_out(p.weapons.len(), &s.weapons)),
        ]
        .into_iter()
        .filter_map(|(k, all)| all.then_some(k))
        .collect();
        if !gone.is_empty() {
            ui.label(
                RichText::new(format!(
                    "All of the base game's {} are left out: add-ons or standalone games must \
                     bring their own.",
                    gone.join(" and ")
                ))
                .color(theme::gold()),
            );
        }
        crate::app::standalones::pick_parts(
            ui,
            egui::IdSalt::new("recipe-base-parts"),
            p,
            &mut r.recipe.skip,
        )
    }

    /// The parts of each standalone game picked (in the Standalone
    /// games list): whether a choice changed.
    pub(super) fn parts_ui(
        &mut self,
        ui: &mut egui::Ui,
        standalones: &mut [&mut RecipeMod],
        folders: &BTreeMap<String, PathBuf>,
    ) -> bool {
        let mut changed = false;
        for m in standalones.iter_mut() {
            let Some(dir) = folders.get(&m.id) else {
                help(
                    ui,
                    &format!(
                        "{}: no folder yet (Browse, or Fix missing) to pick its parts.",
                        m.id
                    ),
                );
                continue;
            };
            let p = self
                .parts
                .entry(dir.clone())
                .or_insert_with(|| c2_mods::standalone::parts(dir));
            match p {
                Some(p) => {
                    ui.label(RichText::new(&m.id).color(theme::text()));
                    ui.indent(("recipe-parts", &m.id), |ui| {
                        changed |= crate::app::standalones::pick_parts(
                            ui,
                            egui::IdSalt::new(("recipe-pick-parts", &m.id)),
                            p,
                            &mut m.skip,
                        )
                    });
                }
                None => help(ui, &format!("{}: no game in {}.", m.id, dir.display())),
            }
        }
        changed
    }

    /// Starting points, prices and scores (read from the instance's game
    /// when shown, again after "Refresh list").
    pub(super) fn balance_ui(
        &mut self,
        ui: &mut egui::Ui,
        r: &mut Recipe,
        game: &[PathBuf],
        folders: &BTreeMap<String, PathBuf>,
        handle: &mut crate::jobs::Handle,
    ) {
        let n = r.settings.balance.as_ref().map_or(0, |b| {
            b.areas.len() + b.animals.len() + b.weapons.len() + usize::from(b.start.is_some())
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("Points and scores ({n} changed)")).color(if n > 0 {
                    theme::gold()
                } else {
                    theme::sand()
                }),
            );
            if ui
                .add_enabled(!self.reading, egui::Button::new("Refresh list"))
                .on_hover_text(
                    "Read the areas, animals and weapons again from the base game and add-ons \
                     as set up on the other pages.",
                )
                .clicked()
            {
                self.refresh_list();
            }
        });
        help(
            ui,
            "A new hunter's points, and the price and score of each area, animal and weapon in \
             this instance (its parts left out are not listed). Kept in the recipe; used when the \
             instance is played or built.",
        );
        let values = self.read_values(ui, r, game, folders, handle);
        if let Some(values) = &values {
            panel(ui, |ui| {
                if self.balance.edit_ui(ui, values) {
                    let e = &self.balance.edits;
                    r.settings.balance = (!e.is_empty()).then(|| e.clone());
                }
            });
        }
        // Recipe variant cards are edited in the Variant manager (Add-ons).
        if !r.variants.is_empty() {
            ui.add_space(8.0);
            help(
                ui,
                &format!(
                    "This recipe has {} variant card(s) from earlier versions. They keep \
                     working; edit or convert them in the Variant manager on the Add-ons page.",
                    r.variants.len()
                ),
            );
        }
    }

    /// The Add-ons page's Variant manager (D53).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn species_ui(
        &mut self,
        ui: &mut egui::Ui,
        r: &mut Recipe,
        recipe_path: &std::path::Path,
        game: &[PathBuf],
        folders: &BTreeMap<String, PathBuf>,
        accept: &[String],
        handle: &mut crate::jobs::Handle,
        tools: Option<&std::path::Path>,
    ) {
        if let Some(inst) = instance(r, game, folders).0 {
            self.refresh_catalog(&inst, handle);
        }
        variants::manager_ui(
            ui,
            r,
            variants::Dinos {
                catalog: self.catalog.as_ref(),
                reading: self.catalog_reading,
                error: self.catalog_error.as_deref(),
            },
            variants::Place {
                recipe_path,
                game,
                folders,
                accept,
            },
            &mut self.variants,
            handle,
            tools,
        );
    }

    /// The instance's areas, animals and weapons with their values, read
    /// off the UI thread (showing progress or errors until they are).
    pub(super) fn read_values(
        &mut self,
        ui: &mut egui::Ui,
        r: &Recipe,
        game: &[PathBuf],
        folders: &BTreeMap<String, PathBuf>,
        handle: &mut crate::jobs::Handle,
    ) -> Option<Balance> {
        let (inst, missing) = instance(r, game, folders);
        let Some(inst) = inst else {
            ui.label(
                RichText::new("Choose the base game first (Base game page).").color(theme::red()),
            );
            return None;
        };
        if !missing.is_empty() {
            help(
                ui,
                &format!(
                    "Not read (no folder yet: Add-ons page or Fix missing): {}",
                    missing.join(", ")
                ),
            );
        }
        self.refresh(&inst, handle);
        if let Some(e) = &self.error {
            ui.label(RichText::new(format!("Can't read the instance: {e}")).color(theme::red()));
            if ui.small_button("Try again").clicked() {
                self.refresh_list();
            }
            return None;
        }
        let Some(values) = self.values.clone() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading the instance's game...");
            });
            return None;
        };
        if self.reading {
            ui.horizontal(|ui| {
                ui.spinner();
                help(ui, "Reading the changed instance...");
            });
        }
        Some(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str) -> RecipeMod {
        RecipeMod {
            id: id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn the_instance_takes_known_folders_in_load_order() {
        let mut r = Recipe {
            mods: vec![entry("a"), entry("b"), entry("c")],
            standalones: vec![entry("g")],
            ..Default::default()
        };
        r.load_order.order = vec!["c".into(), "a".into(), "b".into()];
        r.standalones[0].skip.areas = vec![2];
        let folders: BTreeMap<String, PathBuf> = [("a", "/m/a"), ("c", "/m/c"), ("g", "/m/g")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), PathBuf::from(v)))
            .collect();
        let (i, missing) = instance(&r, &["/game".into()], &folders);
        let i = i.expect("a game");
        assert_eq!(missing, ["b"]);
        assert_eq!(i.mods, [PathBuf::from("/m/c"), PathBuf::from("/m/a")]);
        assert_eq!(i.standalones.len(), 1);
        assert_eq!(i.standalones[0].1.areas, [2]);
        assert_eq!(i.bases, [PathBuf::from("/game")]);
        assert!(instance(&r, &[], &folders).0.is_none());
    }
}
