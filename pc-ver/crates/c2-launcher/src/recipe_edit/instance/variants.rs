//! The Variant manager (docs/SPECIES-VARIANTS.md D53) on the Add-ons
//! page: every hunt-menu entry with its skins, the skins with issues, the
//! cross-mod links and the recipe's variant cards from earlier versions, in
//! one view. Answers go straight into the recipe, which saves them.

mod cards;
mod convert;
mod manager;
mod model;
mod preview;
mod review;
mod window;

use c2_mods::recipe::Recipe;
use c2_mods::variants::Catalog;
use eframe::egui;

/// The manager's open state.
#[derive(Default)]
pub(super) struct Editor {
    /// A card member whose map settings are shown, as (group ID, member
    /// ID).
    maps_open: Option<(String, String)>,
    review: review::Cache,
    converting: convert::Pending,
    manager: manager::State,
    preview: preview::State,
}

/// What the page knows about the instance's dinosaurs and maps.
pub(super) struct Dinos<'a> {
    pub catalog: Option<&'a Catalog>,
    pub reading: bool,
    pub error: Option<&'a str>,
}

/// Where the recipe and its files are, for the preview.
pub(super) struct Place<'a> {
    pub recipe_path: &'a std::path::Path,
    /// The game, then its overlays.
    pub game: &'a [std::path::PathBuf],
    pub folders: &'a std::collections::BTreeMap<String, std::path::PathBuf>,
    /// `--accept-overlay` for the pinned overlays the player chose to use.
    pub accept: &'a [String],
}

/// The Add-ons page's Variant manager.
pub(super) fn manager_ui(
    ui: &mut egui::Ui,
    r: &mut Recipe,
    dinos: Dinos,
    place: Place,
    state: &mut Editor,
    handle: &mut crate::jobs::Handle,
    tools: Option<&std::path::Path>,
) {
    let inputs = preview::Inputs {
        recipe: r.clone(),
        recipe_path: place.recipe_path.to_path_buf(),
        game: place.game.to_vec(),
        folders: place
            .folders
            .iter()
            .map(|(id, dir)| (id.clone(), dir.clone()))
            .collect(),
        accept: place.accept.to_vec(),
        tool: crate::find_tool("c2-pc", tools),
    };
    state.preview.update(&inputs, ui.ctx());
    manager::ui(ui, r, dinos, &inputs, state, handle, tools);
}
