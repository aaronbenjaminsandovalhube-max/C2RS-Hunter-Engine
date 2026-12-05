//! What play reads from an active build's species registry
//! (docs/SPECIES-VARIANTS.md P5, D13, D30, D36): the record's names and
//! trophy identity for each character, the Field Guide's skin sets and
//! each species' default model. A shadow build's `SPECIES.TOML` is never read here, nor is any
//! file when the registry is off: today's behaviour is unchanged.

use std::path::Path;

use c2_core::dhc::guide::SkinSet;
use c2_mods::species::packed::Packed;

/// The pack's `SPECIES.TOML`, when an active build wrote it.
pub fn active_registry(huntdat: &Path) -> Option<Packed> {
    let path = crate::area_view::find_file(huntdat, "SPECIES.TOML")?;
    let p = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| Packed::parse(&t).ok())?;
    p.active.then_some(p)
}

/// `p` cooked for play, with the record guard's base read from the pack's
/// own `_RES.TXT` (the same `Registry::set_bases` the consoles' cook runs).
/// Without a readable `_RES.TXT` no base is set and nothing is guarded.
pub fn cooked_registry(huntdat: &Path, p: &Packed) -> c2_formats::species_reg::Registry {
    let mut reg = c2_mods::species::cooked::cook(p);
    if let Some(res) = crate::area_view::find_file(huntdat, "_RES.TXT")
        .and_then(|f| std::fs::read(f).ok())
        .and_then(|b| c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(&b)).ok())
    {
        reg.set_bases(&res);
    }
    reg
}

/// Each mapped character's identity in the hunter's saves (D13, §3.9): its
/// kills, scans and deaths are kept under its species' name, with its
/// variant ID as the skin when the species has two or more skins, and its
/// trophies carry its variant's token (and its rebound IDs' tokens, so
/// their trophies find it). A legacy variant group's own names and tokens
/// win. Then the registry's skin groups: generated skin entries (D44),
/// custom rarity (P7) and cross-mod links (P9), drawn on the skin stream.
/// The same code runs on the consoles (`c2_core::dino::registry`, P11).
///
/// `area`: the hunt's map number, for per-map weights.
pub fn play_identity(huntdat: &Path, species: &mut [c2_core::dino::Species], area: Option<u32>) {
    let Some(p) = active_registry(huntdat) else {
        return;
    };
    let reg = cooked_registry(huntdat, &p);
    let a = c2_core::dino::registry::apply(species, &reg, area);
    tracing::info!(
        "species registry: {} characters named for the record and trophies",
        a.named
    );
    if a.skins > 0 {
        tracing::info!(
            "species registry: {} skin groups with generated skin entries",
            a.skins
        );
    }
    if a.rarity > 0 {
        tracing::info!("species registry: custom rarity for {} species", a.rarity);
    }
    for (id, n) in &a.links {
        tracing::info!("species registry: {id} links {n} skins");
    }
}

/// The Field Guide's skin sets (`c2_mods::species::cooked::skin_sets`), as
/// the consoles get them too.
pub fn guide_skins(p: &Packed) -> Vec<SkinSet> {
    let reg = c2_formats::species_reg::Registry {
        skin_sets: c2_mods::species::cooked::skin_sets(p),
        ..Default::default()
    };
    c2_core::dhc::guide::skin_sets(&reg)
}

/// The Field Guide classes the recipe set
/// (`c2_core::dhc::wild_class::classes`), as the consoles get them too:
/// from the game's `_GUIDE.TXT`, over its registry `p`. None without the
/// file; a file that can't be read is logged and ignored.
pub fn guide_classes(huntdat: &Path, p: &Packed) -> Vec<c2_core::dhc::wild_class::Classed> {
    read_guide_classes(huntdat, p).unwrap_or_else(|e| {
        tracing::warn!("{e}; the Field Guide uses the game's own classes");
        Vec::new()
    })
}

/// [`guide_classes`], with why a file there is was not read.
fn read_guide_classes(
    huntdat: &Path,
    p: &Packed,
) -> Result<Vec<c2_core::dhc::wild_class::Classed>, String> {
    use c2_mods::species::guide_class;
    let name = guide_class::PATH.trim_start_matches("HUNTDAT/");
    let Some(path) = crate::area_view::find_file(huntdat, name) else {
        return Ok(Vec::new());
    };
    let file = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut reg = c2_mods::species::cooked::cook(p);
    guide_class::cook_in(&mut reg, p, &file)?;
    Ok(c2_core::dhc::wild_class::classes(&reg))
}

/// The combined character index of the default variant of the species the
/// record and the Field Guide call `animal` (§3.6), for its model and
/// facts instead of a name lookup (F1, F4).
pub fn default_character(p: &Packed, animal: &str) -> Option<usize> {
    let sp = p.sources.iter().flat_map(|s| &s.species).find(|sp| {
        sp.animal
            .as_deref()
            .is_some_and(|a| a.trim().eq_ignore_ascii_case(animal.trim()))
    })?;
    let variants = || sp.morphs.iter().flat_map(|m| &m.variants);
    variants()
        .find(|v| v.id == sp.default)
        .or_else(|| variants().next())
        .map(|v| v.index)
}

/// The record's name for the species picked by combined hunt-menu slot
/// `slot`: the Field Guide's name for that slot's file, so its kills and
/// skins are found there even when two menu entries share a name.
pub fn menu_animal(p: &Packed, slot: usize) -> Option<&str> {
    p.sources
        .iter()
        .flat_map(|s| &s.species)
        .find(|sp| sp.menu_slot == Some(slot))
        .and_then(|sp| sp.animal.as_deref())
}

/// The combined character index of the default variant of the species
/// picked by hunt-menu slot `slot` (§3.6): the hunt setup's portrait and
/// score line, instead of the first character with the menu's name.
pub fn default_for_slot(p: &Packed, slot: usize) -> Option<usize> {
    let sp = p
        .sources
        .iter()
        .flat_map(|s| &s.species)
        .find(|sp| sp.menu_slot == Some(slot))?;
    let variants = || sp.morphs.iter().flat_map(|m| &m.variants);
    variants()
        .find(|v| v.id == sp.default)
        .or_else(|| variants().next())
        .map(|v| v.index)
}

#[cfg(test)]
mod tests;
