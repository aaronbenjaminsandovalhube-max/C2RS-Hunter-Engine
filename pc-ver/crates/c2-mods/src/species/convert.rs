//! A recipe `[[variants]]` card turned into a registry link
//! (docs/SPECIES-VARIANTS.md §4, D9, D50), from the last build that had
//! the card: its `VARIANTS.TOML` gives each member's character, its trophy
//! token and its maps as the built game names them; its `SPECIES.TOML`
//! gives the species and skin IDs. The behaviour differences are listed
//! first; nothing changes until the user converts.

use std::collections::BTreeMap;

use super::packed::{Packed, PackedSpecies};
use super::settings::{LinkChoice, MapWeights, Weights};
use crate::variants::{self, weight_on, AreaId};

/// What converting a card gives, and how the game will differ.
#[derive(Debug, Clone, PartialEq)]
pub struct Conversion {
    pub link: LinkChoice,
    /// Each behaviour difference, for the user to read before converting.
    pub differences: Vec<String>,
}

/// The character `index`'s skin ID and species in `p`.
fn skin_of(p: &Packed, index: usize) -> Option<(String, &PackedSpecies)> {
    p.sources.iter().flat_map(|s| &s.species).find_map(|sp| {
        sp.morphs
            .iter()
            .flat_map(|m| &m.variants)
            .find(|v| v.index == index)
            .map(|v| v.id.0.clone())
            .or_else(|| {
                sp.models
                    .iter()
                    .find(|m| m.index == Some(index))
                    .map(|m| m.id.0.clone())
            })
            .map(|id| (id, sp))
    })
}

/// A card member as the conversion found it.
struct Found<'a> {
    rule: &'a variants::Member,
    skin: String,
    species: String,
    /// Its species' name, for the differences.
    name: String,
    /// Its species in the last build, when the registry saw it there.
    sp: Option<&'a PackedSpecies>,
    token: u64,
}

/// A member by its source's characters (`known`): its skin ID, species ID
/// and name. `None` when its source or a single character of that name is
/// not there.
fn known_of(p: &Packed, rule: &variants::Member) -> Option<(String, String, String)> {
    let origin = Some((rule.source.clone(), rule.child.clone()));
    let (id, _) = super::addon::source_id(&origin, &rule.source);
    let src = p
        .sources
        .iter()
        .find(|s| s.id == rule.source || s.id == id)?;
    let want = variants::canonical(&rule.character);
    let mut hits = src
        .known
        .iter()
        .filter(|k| variants::canonical(&k.name) == want);
    let k = hits.next()?;
    if hits.next().is_some() {
        return None;
    }
    Some((
        k.id.0.clone(),
        k.species.as_ref()?.0.clone(),
        k.name.clone(),
    ))
}

fn score_of(sp: &PackedSpecies, id: &str) -> Option<f64> {
    sp.morphs
        .iter()
        .flat_map(|m| &m.variants)
        .find(|v| v.id.0 == id)
        .and_then(|v| v.score)
}

/// `w` scaled to total 100; `None` when it totals nothing.
fn to_hundred(w: Weights) -> Option<Weights> {
    let total: f64 = w.values().sum();
    (total > 0.0).then(|| w.into_iter().map(|(k, v)| (k, v * 100.0 / total)).collect())
}

/// Converts the card `id` of the last build (`legacy`, its
/// `VARIANTS.TOML`; `p`, its `SPECIES.TOML`). `links`: the recipe's links,
/// none of whose species may be the card's. Refused with the reason when
/// the build lacks the card or a member, or the card is one species.
pub fn convert(
    id: &str,
    legacy: &variants::Packed,
    p: &Packed,
    links: &[LinkChoice],
) -> Result<Conversion, String> {
    let g =
        legacy.groups.iter().find(|g| g.rule.id == id).ok_or(
            "the last build doesn't have this card: rebuild the instance once, then convert",
        )?;
    let card = &g.rule;
    if g.members.len() != card.members.len() {
        return Err("the last build's card differs from the recipe's: rebuild first".into());
    }
    // Each member: its rule, skin ID, species, trophy token.
    let mut found: Vec<Found> = Vec::new();
    for (rule, built) in card.members.iter().zip(&g.members) {
        let f = match skin_of(p, built.index) {
            Some((skin, sp)) => Found {
                rule,
                skin,
                species: sp.id.0.clone(),
                name: sp.name.clone(),
                sp: Some(sp),
                token: built.token,
            },
            // A member the card moved out of the registry's reach: named
            // by its source's characters.
            None => {
                let (skin, species, name) = known_of(p, rule).ok_or_else(|| {
                    format!(
                        "'{}' is not in the registry: rebuild with the registry active first",
                        rule.character
                    )
                })?;
                let sp = p
                    .sources
                    .iter()
                    .flat_map(|s| &s.species)
                    .find(|s| s.id.0 == species);
                Found {
                    rule,
                    skin,
                    species,
                    name,
                    sp,
                    token: built.token,
                }
            }
        };
        found.push(f);
    }
    let owner = found
        .iter()
        .find(|f| f.rule.id == card.menu_owner)
        .ok_or("the card's menu owner is not among its members")?;
    let mut members: Vec<String> = Vec::new();
    for f in &found {
        if f.species != owner.species && !members.contains(&f.species) {
            members.push(f.species.clone());
        }
    }
    if members.is_empty() {
        return Err(format!(
            "all its dinosaurs are skins of {}: use that species' custom rarity instead",
            owner.name
        ));
    }
    for l in links {
        for s in std::iter::once(&owner.species).chain(&members) {
            if l.owner == *s || l.members.contains(s) {
                return Err(format!("'{s}' is already in link '{}'", l.id));
            }
        }
    }
    let mut differences = Vec::new();
    // Weights: the card's default distribution, then each map it names.
    let weights_on = |map: Option<&AreaId>| -> Weights {
        found
            .iter()
            .map(|f| (f.skin.clone(), weight_on(f.rule, map)))
            .filter(|(_, w)| *w > 0.0)
            .collect()
    };
    let weights = to_hundred(weights_on(None))
        .ok_or("the card spawns none of its dinosaurs by default; a link can't say that")?;
    let mut named: Vec<&AreaId> = card
        .members
        .iter()
        .flat_map(|m| {
            m.maps
                .iter()
                .flatten()
                .chain(m.map_weights.iter().map(|w| &w.map))
        })
        .collect();
    named.sort();
    named.dedup();
    let mut maps = Vec::new();
    for map in named {
        let Some(area) = c2_formats::mee::area_of(&map.area) else {
            differences.push(format!(
                "Map {}:{} is not a numbered map of the game; its setting is not carried over.",
                map.source, map.area
            ));
            continue;
        };
        match to_hundred(weights_on(Some(map))) {
            Some(w) if w != weights => maps.push(MapWeights { area, weights: w }),
            Some(_) => {}
            None => differences.push(format!(
                "On map {area} the card spawned none of its dinosaurs; the link spawns them there \
                 by its default weights."
            )),
        }
    }
    let trophies: BTreeMap<String, u64> = found.iter().map(|f| (f.skin.clone(), f.token)).collect();
    // Scores: the card scored every member as its owner (D16).
    let score = |f: &Found| f.sp.and_then(|sp| score_of(sp, &f.skin));
    let owner_score = score(owner);
    let other: Vec<String> = found
        .iter()
        .filter(|f| f.skin != owner.skin && score(f) != owner_score)
        .map(|f| f.rule.character.clone())
        .collect();
    if !other.is_empty() {
        differences.push(format!(
            "Scores: the card scored {} as {}; in the link each keeps its own score.",
            other.join(", "),
            owner.name
        ));
    }
    differences.push(
        "Skins are drawn from the hunt's skin stream, not the main sequence, so the same seed \
         places animals differently than before."
            .into(),
    );
    // Whole species: a link takes every skin of its species.
    let mut seen: Vec<&str> = Vec::new();
    for f in std::iter::once(owner).chain(found.iter()) {
        if seen.contains(&f.species.as_str()) {
            continue;
        }
        seen.push(&f.species);
        let Some(sp) = f.sp else {
            differences.push(format!(
                "{}: its other skins, if any, join the link too; they are listed after the next \
                 build.",
                f.name
            ));
            continue;
        };
        let extra: Vec<String> = sp
            .morphs
            .iter()
            .flat_map(|m| &m.variants)
            .filter(|v| !trophies.contains_key(&v.id.0))
            .map(|v| v.name.clone())
            .collect();
        if extra.is_empty() {
            continue;
        }
        differences.push(if f.species == owner.species {
            format!(
                "{}'s other skins ({}) keep spawning, but each of their spawns now draws from \
                 the link's weights.",
                sp.name,
                extra.join(", ")
            )
        } else {
            format!(
                "{}'s other skins ({}) join the link at 0% and stop spawning on their own.",
                sp.name,
                extra.join(", ")
            )
        });
    }
    differences.push(
        "The hunter's record names new kills by each animal's own species; earlier kills stay \
         where they were recorded. Trophies taken with the card stay found."
            .into(),
    );
    let slug = crate::manifest::slug(&card.id);
    Ok(Conversion {
        link: LinkChoice {
            id: format!("link:{slug}"),
            owner: owner.species.clone(),
            members,
            weights,
            maps,
            trophies,
        },
        differences,
    })
}

#[cfg(test)]
mod tests;
