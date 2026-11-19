//! The Variant manager (docs/SPECIES-VARIANTS.md D53) on the Add-ons
//! page: every hunt-menu entry with its skins, the skins with issues, the
//! cross-mod links and the recipe's variant cards from earlier versions, in
//! one view. Answers go straight into the recipe, which saves them.

mod cards;
mod convert;
mod manager;
mod model;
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
}

/// What the page knows about the instance's dinosaurs and maps.
pub(super) struct Dinos<'a> {
    pub catalog: Option<&'a Catalog>,
    pub reading: bool,
    pub error: Option<&'a str>,
}

/// The Add-ons page's Variant manager.
pub(super) fn manager_ui(
    ui: &mut egui::Ui,
    r: &mut Recipe,
    dinos: Dinos,
    state: &mut Editor,
    handle: &mut crate::jobs::Handle,
    tools: Option<&std::path::Path>,
) {
    manager::ui(ui, r, dinos, state, handle, tools);
}
