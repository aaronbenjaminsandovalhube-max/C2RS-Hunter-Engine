//! Cross-mod links on the registry (docs/SPECIES-VARIANTS.md §3.5, P9):
//! `[[settings.species.link]]` joins species of different sources. The
//! members leave the hunt menu (their names are added to the build's hidden
//! list) and stop spawning by their own rules; each spawn of the owner draws
//! its skin from every linked skin on the herd's skin stream. Each skin keeps
//! its own stats, score, record name and trophies. Nothing is linked unless
//! the recipe says so (D24).

use std::collections::BTreeSet;

use c2_formats::mee::MenuIdentity;
use c2_formats::res_txt::ResTxt;
use serde::{Deserialize, Serialize};

use super::packed::{Packed, PackedSpecies};
use super::rarity::Weight;
use super::settings::LinkChoice;
use super::SpeciesId;

/// A link in the built game.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackedLink {
    pub id: String,
    pub owner: SpeciesId,
    pub members: Vec<SpeciesId>,
    /// Every linked skin's share of the owner's spawns.
    pub weights: Vec<Weight>,
    /// The weights were seeded (the recipe gave none).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seeded: bool,
}

/// What is wrong with `links`: an ID not `link:…` or used twice, an owner
/// among its own members, a species in two links, weights not totalling 100.
pub fn check(links: &[LinkChoice]) -> Vec<String> {
    let mut out = Vec::new();
    let mut ids = BTreeSet::new();
    let mut used = BTreeSet::new();
    for l in links {
        if !l.id.starts_with("link:") || !ids.insert(l.id.as_str()) {
            out.push(format!(
                "link '{}': the ID must be link:<name> and unique",
                l.id
            ));
        }
        if l.members.is_empty() || l.members.contains(&l.owner) {
            out.push(format!(
                "link '{}': needs members other than its owner",
                l.id
            ));
        }
        for s in std::iter::once(&l.owner).chain(&l.members) {
            if !used.insert(s.as_str()) {
                out.push(format!("link '{}': '{s}' is already in another link", l.id));
            }
        }
        let total: f64 = l.weights.values().sum();
        if !l.weights.is_empty()
            && ((total - 100.0).abs() >= 0.01 || l.weights.values().any(|w| *w < 0.0))
        {
            out.push(format!(
                "link '{}': the weights total {total} (they must total 100)",
                l.id
            ));
        }
    }
    out
}

fn find<'a>(p: &'a Packed, id: &str) -> Option<&'a PackedSpecies> {
    p.sources
        .iter()
        .flat_map(|s| &s.species)
        .find(|s| s.id.0 == id)
}

/// A species' skins in the game: `(ID, combined index)`, its variants then
/// its model-only skins with an entry.
fn skins(sp: &PackedSpecies) -> Vec<(String, usize)> {
    sp.morphs
        .iter()
        .flat_map(|m| &m.variants)
        .map(|v| (v.id.0.clone(), v.index))
        .chain(
            sp.models
                .iter()
                .filter_map(|m| Some((m.id.0.clone(), m.index?))),
        )
        .collect()
}

/// Maps `links` onto `packed`. A link naming a species not in the game, or
/// weights naming a skin none of its species has, is left out with a note.
pub fn apply(packed: &mut Packed, links: &[LinkChoice]) -> Vec<String> {
    let mut notes = Vec::new();
    for l in links {
        let all: Vec<&str> = std::iter::once(&l.owner)
            .chain(&l.members)
            .map(String::as_str)
            .collect();
        let found: Option<Vec<Vec<(String, usize)>>> =
            all.iter().map(|id| find(packed, id).map(skins)).collect();
        let Some(per_species) = found else {
            notes.push(format!(
                "link '{}': one of its species is not in the game",
                l.id
            ));
            continue;
        };
        let (weights, seeded) = if l.weights.is_empty() {
            let share = 100.0 / per_species.len() as f64;
            let w = per_species
                .iter()
                .flat_map(|sk| {
                    let each = share / sk.len().max(1) as f64;
                    sk.iter().map(move |(_, index)| Weight {
                        index: *index,
                        weight: each,
                    })
                })
                .collect();
            (w, true)
        } else {
            let flat: Vec<&(String, usize)> = per_species.iter().flatten().collect();
            let mapped: Option<Vec<Weight>> = l
                .weights
                .iter()
                .map(|(id, &weight)| {
                    flat.iter().find(|(s, _)| s == id).map(|(_, index)| Weight {
                        index: *index,
                        weight,
                    })
                })
                .collect();
            match mapped {
                Some(w) => (w, false),
                None => {
                    notes.push(format!(
                        "link '{}': a weight names a skin none of its species has; left out",
                        l.id
                    ));
                    continue;
                }
            }
        };
        packed.links.push(PackedLink {
            id: l.id.clone(),
            owner: super::SpeciesId(l.owner.clone()),
            members: l.members.iter().cloned().map(super::SpeciesId).collect(),
            weights,
            seeded,
        });
    }
    notes
}

/// The hunt-menu names the links' members leave by (`menu`: the built
/// game's hunt menu in slot order): a menu member's slot name, a roaming
/// member's character names. A name the owner also goes by is kept, with a
/// note, so the owner never leaves the menu.
pub fn hidden_names(
    packed: &Packed,
    links: &[LinkChoice],
    res: &ResTxt,
    menu: &[String],
) -> (Vec<String>, Vec<String>) {
    let blocks = res.section("characters").map_or(&[][..], |s| &s.blocks[..]);
    let names_of = |sp: &PackedSpecies| -> Vec<String> {
        let mut out = Vec::new();
        for v in sp.morphs.iter().flat_map(|m| &m.variants) {
            let Some(b) = blocks.get(v.index) else {
                continue;
            };
            let name = match super::identity::today_of(b) {
                MenuIdentity::Slot(k) => menu.get(k).cloned(),
                MenuIdentity::Roaming => b
                    .get(&["name"])
                    .map(|n| n.trim().trim_matches('\'').trim().to_string()),
                MenuIdentity::Unselectable => None,
            };
            if let Some(n) = name.filter(|n| !out.contains(n)) {
                out.push(n);
            }
        }
        out
    };
    let (mut hide, mut notes) = (Vec::new(), Vec::new());
    for l in links {
        let Some(owner) = find(packed, &l.owner) else {
            continue;
        };
        let keep = names_of(owner);
        for m in l.members.iter().filter_map(|m| find(packed, m)) {
            for n in names_of(m) {
                if keep.iter().any(|k| k.eq_ignore_ascii_case(&n)) {
                    notes.push(format!(
                        "link '{}': '{n}' is also the owner's menu name, so it stays on the menu",
                        l.id
                    ));
                } else if !hide.contains(&n) {
                    hide.push(n);
                }
            }
        }
    }
    (hide, notes)
}

#[cfg(test)]
mod tests;
