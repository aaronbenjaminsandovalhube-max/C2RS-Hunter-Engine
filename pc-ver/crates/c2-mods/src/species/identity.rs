//! Registry-backed menu identity (docs/SPECIES-VARIANTS.md P5, F5): which
//! hunt-menu slot picks each huntable of a built game, decided from the
//! registry's bindings instead of a bare `callNo`.
//!
//! **Gated.** Only a build with the species registry active
//! (`--species-registry-active`) applies it; other builds never call it.
//!
//! [`resolve`] compares each combined character's identity today (its
//! `menuSlot`, else `callNo`, else its radar slot: `mee::menu_identity`)
//! with the registry's:
//!
//! - **Selectable:** a variant of a menu species. Its slot is the one the
//!   species' variants share today (the combine renumbers slots, so the
//!   registry's source slot is not the combined one). A variant without it
//!   is written that slot.
//! - **Roaming:** no slot of its source picks it, and it roams today.
//! - **Unselectable:** no slot of its source picks it, but its `callNo`
//!   names one of its own source's menu slots, so today it counts as picked
//!   with that species (Genesis Troodon and Stegosaurus). In a Modder's
//!   Edition game `callNo` is only the call it answers, and picking a slot
//!   applies `charN` conditions alone, so the source never picks it. It is
//!   written `menuSlot = -2`: never picked, never offered as a roamer, and
//!   still spawned by its own tables. Its `callNo` is kept, so it still
//!   answers that call.
//! - **Unresolved:** the registry can't decide (no source, variants that
//!   disagree, a slot from something other than `callNo`). Today's identity
//!   is kept.
//! - **Disabled:** a variant the recipe left out of the game, an add-on's
//!   character a later add-on replaced (reported, never changed), or a
//!   menu species the instance hides (`[settings.rules] hidden`).
//!
//! Names, character order, stats, `callNo`, spawn tables and ratios are
//! never changed; only `menuSlot` is written, and only where the registry's
//! identity differs from today's.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use c2_formats::mee::{MenuIdentity, MENU_SLOT_UNSELECTABLE};
use c2_formats::res_txt::{c_atoi, Block, Entry, ResTxt};

use super::packed::Packed;
use super::settings::{IdentityChoice, MenuChoice};
use super::{Registry, VariantId, HUNTABLE};

mod emptied;

/// A huntable's menu identity as the registry resolves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Identity {
    /// Picked by this combined menu slot.
    Selectable { slot: usize },
    /// No slot picks it; offered as a roaming animal.
    Roaming,
    /// Never picked from the menu, never offered as a roamer.
    Unselectable,
    /// Not decided; today's identity is kept.
    Unresolved(Unresolved),
    /// Not on the hunt menu as the instance is built.
    Disabled(Disabled),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unresolved {
    /// No registry source has this character.
    NoSource,
    /// The variants of its menu species have different slots today (or
    /// none has one).
    SlotsDisagree(Vec<Option<usize>>),
    /// Today slot `slot` picks it, but the registry binds it to no slot and
    /// the slot does not come from a reused `callNo` of its own source.
    UnboundSlot { slot: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Disabled {
    /// The registry's variant is not in the built game (the recipe left it
    /// out).
    LeftOut,
    /// A later source changed the same character, so this source's block
    /// is not in the built game (today's merge: the later add-on wins).
    Superseded { by: String },
    /// Its menu species is hidden by the instance's rules; its slot is kept.
    Hidden { slot: usize },
}

/// One huntable's resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// Index in the combined `characters`; `None` for a variant left out.
    pub index: Option<usize>,
    pub source: Option<String>,
    pub variant: Option<VariantId>,
    pub name: String,
    /// Today's identity; `None` for a variant left out.
    pub today: Option<MenuIdentity>,
    pub identity: Identity,
    /// The `menuSlot` the build writes (only where it changes today's).
    pub write: Option<i32>,
    /// Set by the recipe's `[[settings.species.identity]]` (D42), not
    /// resolved.
    pub by_user: bool,
    /// The menu slot its own source declares, when the recipe's answer
    /// picks it otherwise (kept as the answer; reported, never changed).
    pub declared: Option<usize>,
}

/// Every huntable's resolution, in combined order, then the variants left
/// out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolution {
    pub entries: Vec<Resolved>,
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches('\'').trim().to_string()
}

/// A block's identity with no area, time or slot condition applied (as
/// [`super::packed::check`] reads it).
pub(crate) fn today_of(b: &Block) -> MenuIdentity {
    let resolved = c2_formats::mee::resolve(
        b,
        &c2_formats::mee::Hunt {
            area: Some(0),
            time: u8::MAX,
            picked: c2_formats::bits::Bits::NONE,
        },
    );
    c2_formats::mee::menu_identity(Some(b), &resolved)
}

/// Where a source's category slots are in the combined game: source slot
/// -> combined slot, for the slots that can be shown to be the same entry.
/// The registry holds the slot its source's `radar` marks declare
/// (`PackedSpecies::category`); the combine renumbers every `charN` of a
/// standalone, so the same marks read in the combined game give the new
/// number. A source slot is mapped only when all of these hold:
///
/// - every variant of every category species declaring it reads the same
///   combined slot today (no majority: one disagreeing block leaves the
///   slot unmapped);
/// - no other source slot of the source reads that combined slot (checked
///   before names, so both are left unmapped);
/// - the combined menu entry there has the source's own name for the slot
///   (`source_menu`, compared as [`crate::variants::canonical`]). The
///   combine keeps a menu entry's name unless it equals a character name
///   already in the game, which renames it: such a slot stays unmapped.
///
/// An unmapped slot leaves its animals unresolved (today's identity kept).
fn category_slots(
    species: &[super::packed::PackedSpecies],
    today: &[MenuIdentity],
    source_menu: &[(usize, String)],
    menu: &[String],
) -> BTreeMap<usize, usize> {
    // Source slot -> the combined slots its members read; `None` when a
    // member reads no slot.
    let mut read: BTreeMap<usize, BTreeSet<Option<usize>>> = BTreeMap::new();
    for sp in species.iter().filter(|sp| sp.slot.is_none()) {
        let Some(from) = sp.category else { continue };
        for v in sp.morphs.iter().flat_map(|m| &m.variants) {
            let k = match today.get(v.index) {
                Some(MenuIdentity::Slot(k)) => Some(*k),
                _ => None,
            };
            read.entry(from).or_default().insert(k);
        }
    }
    let mut mapped: BTreeMap<usize, usize> = BTreeMap::new();
    for (from, ks) in &read {
        let mut ks = ks.iter();
        if let (Some(Some(k)), None) = (ks.next(), ks.next()) {
            mapped.insert(*from, *k);
        }
    }
    // Two source slots at one combined slot: neither can be told apart.
    let taken: Vec<usize> = mapped.values().copied().collect();
    mapped.retain(|_, k| taken.iter().filter(|o| *o == k).count() == 1);
    let canon = crate::variants::canonical;
    mapped.retain(|from, k| {
        let named = source_menu
            .iter()
            .find(|(slot, _)| slot == from)
            .map(|(_, n)| canon(n));
        named.is_some() && named == menu.get(*k).map(|n| canon(n))
    });
    mapped
}

/// Resolves the identities of `combined` (the built game's `_RES.TXT`)
/// from `packed` (the registry mapped onto it). `registries` give the
/// variants the build left out, and `superseded` those a later source
/// replaced: `(source, variant, later source)`. `menu` is the combined
/// hunt menu in slot order and `hidden` the menu names the instance hides.
pub fn resolve(
    packed: &Packed,
    registries: &[&Registry],
    superseded: &[(String, VariantId, String)],
    combined: &ResTxt,
    menu: &[String],
    hidden: &[String],
) -> Resolution {
    let blocks: &[Block] = combined.section("characters").map_or(&[], |s| &s.blocks);
    let today: Vec<MenuIdentity> = blocks.iter().map(today_of).collect();
    let canon = crate::variants::canonical;
    let hidden: BTreeSet<String> = hidden.iter().map(|h| canon(h)).collect();
    let is_hidden = |slot: usize| menu.get(slot).is_some_and(|n| hidden.contains(&canon(n)));
    let mut out = Resolution::default();
    let mut seen = vec![false; blocks.len()];
    let mut mapped: BTreeSet<(String, VariantId)> = BTreeSet::new();
    for s in &packed.sources {
        // Each menu species' combined slot: the one its variants share.
        let mut consensus: Vec<Result<usize, Vec<Option<usize>>>> = Vec::new();
        let mut own_slots: BTreeMap<usize, &str> = BTreeMap::new();
        for sp in &s.species {
            let slots: BTreeSet<Option<usize>> = sp
                .morphs
                .iter()
                .flat_map(|m| &m.variants)
                .filter_map(|v| today.get(v.index))
                .map(|t| match t {
                    MenuIdentity::Slot(k) => Some(*k),
                    _ => None,
                })
                .collect();
            let some: Vec<usize> = slots.iter().flatten().copied().collect();
            let c = match (sp.slot, some.as_slice()) {
                (Some(_), [k]) => {
                    own_slots.insert(*k, &sp.name);
                    Ok(*k)
                }
                _ => Err(slots.into_iter().collect()),
            };
            consensus.push(c);
        }
        let source_menu = registries
            .iter()
            .find(|r| r.source == s.id)
            .map_or(&[][..], |r| r.unbound_menu.as_slice());
        let categories = category_slots(&s.species, &today, source_menu, menu);
        for (sp, c) in s.species.iter().zip(&consensus) {
            // Ambient and aquatic animals (P12) have no menu identity: left
            // as the game has them, never reported or written.
            if sp.wild.is_some() {
                for v in sp.morphs.iter().flat_map(|m| &m.variants) {
                    mapped.insert((s.id.clone(), v.id.clone()));
                }
                continue;
            }
            for v in sp.morphs.iter().flat_map(|m| &m.variants) {
                let Some(b) = blocks.get(v.index) else {
                    continue;
                };
                seen[v.index] = true;
                mapped.insert((s.id.clone(), v.id.clone()));
                let now = today[v.index];
                let (identity, write) = match (sp.slot, c) {
                    (Some(_), Ok(k)) => {
                        let write = (now != MenuIdentity::Slot(*k)).then_some(*k as i32);
                        if is_hidden(*k) {
                            (Identity::Disabled(Disabled::Hidden { slot: *k }), write)
                        } else {
                            (Identity::Selectable { slot: *k }, write)
                        }
                    }
                    (Some(_), Err(slots)) => (
                        Identity::Unresolved(Unresolved::SlotsDisagree(slots.clone())),
                        None,
                    ),
                    (None, _) => match now {
                        MenuIdentity::Roaming => (Identity::Roaming, None),
                        MenuIdentity::Unselectable => (Identity::Unselectable, None),
                        // A category entry its own source declares, at its
                        // combined slot.
                        MenuIdentity::Slot(k)
                            if sp.category.and_then(|c| categories.get(&c)) == Some(&k) =>
                        {
                            if is_hidden(k) {
                                (Identity::Disabled(Disabled::Hidden { slot: k }), None)
                            } else {
                                (Identity::Selectable { slot: k }, None)
                            }
                        }
                        MenuIdentity::Slot(k) => {
                            let from_call = b.get(&["menuSlot"]).is_none()
                                && b.get(&["callNo"]).map(c_atoi) == Some(k as i32);
                            if s.dialect && from_call && own_slots.contains_key(&k) {
                                (Identity::Unselectable, Some(MENU_SLOT_UNSELECTABLE))
                            } else {
                                (
                                    Identity::Unresolved(Unresolved::UnboundSlot { slot: k }),
                                    None,
                                )
                            }
                        }
                    },
                };
                out.entries.push(Resolved {
                    index: Some(v.index),
                    source: Some(s.id.clone()),
                    variant: Some(v.id.clone()),
                    name: unquote(b.get(&["name"]).unwrap_or_default()),
                    today: Some(now),
                    identity,
                    write,
                    by_user: false,
                    declared: None,
                });
            }
        }
    }
    for (i, b) in blocks.iter().enumerate() {
        if seen[i] || !HUNTABLE.contains(&super::ai_of(b)) {
            continue;
        }
        out.entries.push(Resolved {
            index: Some(i),
            source: None,
            variant: None,
            name: unquote(b.get(&["name"]).unwrap_or_default()),
            today: Some(today[i]),
            identity: Identity::Unresolved(Unresolved::NoSource),
            write: None,
            by_user: false,
            declared: None,
        });
    }
    out.entries.sort_by_key(|e| e.index);
    for reg in registries {
        for sp in &reg.species {
            for v in sp.variants() {
                if !mapped.contains(&(reg.source.clone(), v.id.clone())) {
                    let why = superseded
                        .iter()
                        .find(|(s, id, _)| *s == reg.source && *id == v.id)
                        .map_or(Disabled::LeftOut, |(_, _, by)| Disabled::Superseded {
                            by: by.clone(),
                        });
                    out.entries.push(Resolved {
                        index: None,
                        source: Some(reg.source.clone()),
                        variant: Some(v.id.clone()),
                        name: v.name.clone(),
                        today: None,
                        identity: Identity::Disabled(why),
                        write: None,
                        by_user: false,
                        declared: None,
                    });
                }
            }
        }
    }
    out
}

impl Resolution {
    /// Applies the recipe's identity corrections (D42) over the resolution:
    /// each named variant in the game takes the chosen identity (with a
    /// species: the slot that species' variants resolved to), marked
    /// `by_user`. Returns a note for each choice it could not apply (a
    /// variant not in the game, a species with no slot). An answer against
    /// the source's own slot is not a note here: it is kept on the entry
    /// (`declared`) and reported once, with names, by the registry.
    pub fn choose(&mut self, packed: &Packed, choices: &[IdentityChoice]) -> Vec<String> {
        let mut notes = Vec::new();
        for c in choices {
            let identity = match &c.menu {
                MenuChoice::Roaming => Identity::Roaming,
                MenuChoice::Unselectable => Identity::Unselectable,
                MenuChoice::With(species) => {
                    let members: BTreeSet<&VariantId> = packed
                        .sources
                        .iter()
                        .flat_map(|s| &s.species)
                        .filter(|sp| sp.id.0 == *species)
                        .flat_map(|sp| sp.morphs.iter().flat_map(|m| &m.variants))
                        .map(|v| &v.id)
                        .collect();
                    let slot = self.entries.iter().find_map(|e| match e.identity {
                        Identity::Selectable { slot }
                        | Identity::Disabled(Disabled::Hidden { slot })
                            if e.variant.as_ref().is_some_and(|v| members.contains(v)) =>
                        {
                            Some(slot)
                        }
                        _ => None,
                    });
                    match slot {
                        Some(slot) => Identity::Selectable { slot },
                        None => {
                            notes.push(format!(
                                "identity of '{}': '{species}' has no menu slot in the game",
                                c.variant
                            ));
                            continue;
                        }
                    }
                }
            };
            // The answer wins, but say where it departs from what the
            // source itself declares.
            let declared = self
                .entries
                .iter()
                .find(|e| e.index.is_some() && e.variant.as_ref().is_some_and(|v| v.0 == c.variant))
                .filter(|e| !e.by_user)
                .and_then(|e| match e.identity {
                    Identity::Selectable { slot } => Some(slot),
                    _ => None,
                })
                .filter(|slot| identity != Identity::Selectable { slot: *slot });
            if !self.set(&c.variant, identity) {
                notes.push(format!("identity of '{}': not in the game", c.variant));
            } else if let Some(slot) = declared {
                // Reported once, with names, where the registry is
                // written (`final_packed`) from `Resolved::declared`.
                if let Some(e) = self
                    .entries
                    .iter_mut()
                    .find(|e| e.variant.as_ref().is_some_and(|v| v.0 == c.variant))
                {
                    e.declared = Some(slot);
                }
            }
        }
        notes
    }

    /// Gives `variant` (in the game) `identity`, marked `by_user`; false
    /// when it is not in the game.
    fn set(&mut self, variant: &str, identity: Identity) -> bool {
        let Some(e) = self
            .entries
            .iter_mut()
            .find(|e| e.index.is_some() && e.variant.as_ref().is_some_and(|v| v.0 == variant))
        else {
            return false;
        };
        let target = match identity {
            Identity::Selectable { slot } => MenuIdentity::Slot(slot),
            Identity::Unselectable => MenuIdentity::Unselectable,
            _ => MenuIdentity::Roaming,
        };
        let value = match target {
            MenuIdentity::Slot(k) => k as i32,
            MenuIdentity::Unselectable => MENU_SLOT_UNSELECTABLE,
            MenuIdentity::Roaming => c2_formats::mee::MENU_SLOT_ROAMING,
        };
        e.write = (e.today != Some(target)).then_some(value);
        e.identity = identity;
        e.by_user = true;
        true
    }

    /// Placements' identities (D53): each variant the recipe put in another
    /// species takes that species' identity (`follows`, from
    /// [`super::placement::identity_follows`]): picked with its slot, or
    /// roaming or never picked as it is. Applied before [`Self::choose`],
    /// whose explicit corrections win. Returns a note for each it could
    /// not apply.
    pub fn follow(
        &mut self,
        packed: &Packed,
        follows: &[(VariantId, Vec<super::SpeciesId>)],
    ) -> Vec<String> {
        let mut notes = Vec::new();
        for (variant, targets) in follows {
            let members: BTreeSet<&VariantId> = packed
                .sources
                .iter()
                .flat_map(|s| &s.species)
                .filter(|sp| targets.contains(&sp.id))
                .flat_map(|sp| sp.morphs.iter().flat_map(|m| &m.variants))
                .map(|v| &v.id)
                .filter(|id| *id != variant)
                .collect();
            let theirs: Vec<&Identity> = self
                .entries
                .iter()
                .filter(|e| e.index.is_some())
                .filter(|e| e.variant.as_ref().is_some_and(|v| members.contains(v)))
                .map(|e| &e.identity)
                .collect();
            let slot = theirs.iter().find_map(|i| match i {
                Identity::Selectable { slot } | Identity::Disabled(Disabled::Hidden { slot }) => {
                    Some(*slot)
                }
                _ => None,
            });
            let identity = match slot {
                Some(slot) => Identity::Selectable { slot },
                None if theirs.iter().any(|i| **i == Identity::Roaming) => Identity::Roaming,
                None if theirs.iter().any(|i| **i == Identity::Unselectable) => {
                    Identity::Unselectable
                }
                None => {
                    notes.push(format!(
                        "placement of '{variant}': its species has no menu identity to take; \
                         its own is kept"
                    ));
                    continue;
                }
            };
            if !self.set(&variant.0, identity) {
                notes.push(format!("placement of '{variant}': not in the game"));
            }
        }
        notes
    }

    /// The variants the recipe leaves out (D53) are never picked and never
    /// offered (`menuSlot = -2`), whatever else the recipe chose. Applied
    /// last.
    pub fn exclude(&mut self, unused: &[VariantId]) {
        for v in unused {
            self.set(&v.0, Identity::Unselectable);
        }
    }

    /// `(variant ID, declared slot)` for every answer that picks an animal
    /// otherwise than its source declares.
    pub fn overrides(&self) -> Vec<(String, usize)> {
        self.entries
            .iter()
            .filter_map(|e| Some((e.variant.as_ref()?.0.clone(), e.declared?)))
            .collect()
    }

    /// `(combined index, menuSlot)` for every character whose identity
    /// changes.
    pub fn writes(&self) -> impl Iterator<Item = (usize, i32)> + '_ {
        self.entries
            .iter()
            .filter_map(|e| Some((e.index?, e.write?)))
    }

    /// Writes [`Self::writes`] into `res`: an existing `menuSlot` is changed
    /// in place, else one is appended to the block's own keys. Returns how
    /// many were written.
    pub fn apply(&self, res: &mut ResTxt) -> usize {
        let Some(s) = res
            .sections
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case("characters"))
        else {
            return 0;
        };
        let mut n = 0;
        for (i, slot) in self.writes() {
            let Some(b) = s.blocks.get_mut(i) else {
                continue;
            };
            let value = slot.to_string();
            match b
                .entries
                .iter_mut()
                .find(|e| e.key.eq_ignore_ascii_case("menuSlot"))
            {
                Some(e) => e.value = value,
                None => b.entries.push(Entry {
                    key: "menuSlot".into(),
                    value,
                }),
            }
            n += 1;
        }
        n
    }

    /// How many entries fall in each category: selectable, roaming,
    /// unselectable, unresolved, disabled.
    pub fn counts(&self) -> [usize; 5] {
        let mut c = [0; 5];
        for e in &self.entries {
            c[match e.identity {
                Identity::Selectable { .. } => 0,
                Identity::Roaming => 1,
                Identity::Unselectable => 2,
                Identity::Unresolved(_) => 3,
                Identity::Disabled(_) => 4,
            }] += 1;
        }
        c
    }

    /// The report: the counts, every change and every unresolved or
    /// disabled huntable.
    pub fn report(&self) -> String {
        let [sel, roam, unsel, unres, dis] = self.counts();
        let changes = self.writes().count();
        let mut out = format!(
            "menu identity: {sel} selectable, {roam} roaming, {unsel} unselectable, \
             {unres} unresolved, {dis} disabled; {changes} changed\n"
        );
        let today = |t: Option<MenuIdentity>| match t {
            Some(MenuIdentity::Slot(k)) => format!("slot {k}"),
            Some(MenuIdentity::Roaming) => "roaming".into(),
            Some(MenuIdentity::Unselectable) => "unselectable".into(),
            None => "absent".into(),
        };
        for e in &self.entries {
            let who = format!(
                "#{} '{}' ({})",
                e.index.map_or("-".into(), |i| i.to_string()),
                e.name,
                e.variant
                    .as_ref()
                    .map_or("no registry source".into(), |v| v.to_string())
            );
            let line = match (&e.identity, e.write) {
                (_, Some(w)) => {
                    let what = match &e.identity {
                        Identity::Unselectable => "unselectable".to_string(),
                        Identity::Selectable { slot } => format!("slot {slot}"),
                        Identity::Disabled(Disabled::Hidden { slot }) => {
                            format!("slot {slot} (hidden)")
                        }
                        other => format!("{other:?}"),
                    };
                    format!(
                        "changed {who}: {} -> {what} (menuSlot = {w})",
                        today(e.today)
                    )
                }
                (Identity::Unresolved(u), None) => {
                    let why = match u {
                        Unresolved::NoSource => "no registry source".to_string(),
                        Unresolved::SlotsDisagree(s) => {
                            format!("its species' variants have slots {s:?}")
                        }
                        Unresolved::UnboundSlot { slot } => {
                            format!("slot {slot} today, bound to none, not from its own callNo")
                        }
                    };
                    format!("unresolved {who}: kept {} ({why})", today(e.today))
                }
                (Identity::Disabled(Disabled::LeftOut), None) => {
                    format!("disabled {who}: not in the built game")
                }
                (Identity::Disabled(Disabled::Superseded { by }), None) => format!(
                    "disabled {who}: replaced by the later add-on '{by}' (same character name)"
                ),
                (Identity::Disabled(Disabled::Hidden { slot }), None) => {
                    format!("disabled {who}: slot {slot}, hidden by the instance")
                }
                _ => continue,
            };
            let mark = if e.by_user {
                " [chosen by the recipe]"
            } else {
                ""
            };
            let _ = writeln!(out, "  {line}{mark}");
        }
        out
    }
}

#[cfg(test)]
mod tests;
