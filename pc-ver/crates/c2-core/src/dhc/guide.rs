//! What the Field Guide (DHC OS on PC and Android) shows beyond the hunt
//! setup's lists, from the hunter's record: the species the setup does not
//! list (secret animals, roaming add-ons the menu leaves out) once the
//! hunter has killed one, been killed by one or identified one through the
//! binoculars, and each species' skin variants found the same way. A
//! species or skin never found stays off the guide. The platform reads the
//! candidates (the map rules' secrets, `VARIANTS.TOML`) and hands them in;
//! this module decides what is found.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use super::Catalog;
use crate::record::Record;

/// A species the setup does not list but that may turn up unpicked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Unlisted {
    /// Its `_RES.TXT` name, as the record keeps it.
    pub name: String,
    /// The areas (catalog indices) it may turn up on.
    pub areas: Vec<usize>,
}

/// One skin variant of a species: a member of its variant group.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Skin {
    /// The member's id in its group, as the record keeps it (`striped`).
    pub id: String,
    /// Older ids the record may keep it under (a species registry variant's
    /// rebound IDs, D21): a kill under one finds this skin.
    pub aliases: Vec<String>,
    /// What the guide calls it.
    pub name: String,
    /// Its model (`_RES.TXT`'s `file`, under `HUNTDAT/`).
    pub file: String,
}

impl Skin {
    /// Whether the hunter of `rec` found this skin of `animal`, under its
    /// id or an alias.
    pub fn found_in(&self, rec: &Record, animal: &str) -> bool {
        core::iter::once(&self.id)
            .chain(&self.aliases)
            .any(|id| rec.figures(animal, Some(id)).found())
    }
}

/// A species' skin variants: its variant group, by the menu owner's name
/// (the name its kills are kept under).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkinSet {
    pub animal: String,
    pub skins: Vec<Skin>,
}

/// What the guide shows beyond the catalog for one hunter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Guide {
    /// The unlisted species found, in the candidates' order. The guide's
    /// animals are the catalog's, then these.
    pub found: Vec<Unlisted>,
    /// The skins found, per species that has any.
    pub skins: Vec<SkinSet>,
    /// Every skin place of each species with two or more skins, found or
    /// not (the skin box's tiles).
    pub slots: Vec<SkinSlots>,
}

/// A species' skin places in its variant group's order: `Some(k)` is skin
/// `k` of [`Guide::skins_of`], `None` one not found yet. A skin never
/// found is no more than its place: its name and model stay out of the
/// guide.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkinSlots {
    pub animal: String,
    pub slots: Vec<Option<usize>>,
}

impl Guide {
    /// What the hunter of `rec` has found (none signed in: nothing) of the
    /// `unlisted` species (those the catalog lists are left out, each name
    /// once) and of each species' skins (`sets`). A skin whose name another
    /// skin of the species shares is told apart by its id.
    pub fn of(
        cat: &Catalog,
        unlisted: &[Unlisted],
        sets: &[SkinSet],
        rec: Option<&Record>,
    ) -> Self {
        let Some(rec) = rec else {
            return Guide::default();
        };
        let listed = |n: &str| cat.animals.iter().any(|a| same(&a.name, n));
        let mut found: Vec<Unlisted> = Vec::new();
        for u in unlisted {
            let name = u.name.trim();
            if name.is_empty() || listed(name) || !rec.found(name) {
                continue;
            }
            match found.iter_mut().find(|f| same(&f.name, name)) {
                Some(f) => {
                    for a in &u.areas {
                        if !f.areas.contains(a) {
                            f.areas.push(*a);
                        }
                    }
                }
                None => found.push(Unlisted {
                    name: name.into(),
                    areas: u.areas.clone(),
                }),
            }
        }
        let skins = sets
            .iter()
            .filter_map(|set| {
                let shared =
                    |s: &Skin| set.skins.iter().filter(|o| same(&o.name, &s.name)).count() > 1;
                let skins: Vec<Skin> = set
                    .skins
                    .iter()
                    .filter(|s| s.found_in(rec, &set.animal))
                    .map(|s| Skin {
                        name: if s.name.trim().is_empty() {
                            s.id.clone()
                        } else if shared(s) {
                            format!("{} ({})", s.name.trim(), s.id)
                        } else {
                            s.name.trim().into()
                        },
                        ..s.clone()
                    })
                    .collect();
                (!skins.is_empty()).then(|| SkinSet {
                    animal: set.animal.clone(),
                    skins,
                })
            })
            .collect();
        let slots = sets
            .iter()
            .filter(|set| set.skins.len() >= 2)
            .map(|set| {
                let mut k = 0;
                let slots = set
                    .skins
                    .iter()
                    .map(|s| {
                        s.found_in(rec, &set.animal).then(|| {
                            k += 1;
                            k - 1
                        })
                    })
                    .collect();
                SkinSlots {
                    animal: set.animal.clone(),
                    slots,
                }
            })
            .collect();
        Guide {
            found,
            skins,
            slots,
        }
    }

    /// The skin places of the species called `animal` (none: it has one
    /// skin only).
    pub fn slots_of(&self, animal: &str) -> &[Option<usize>] {
        self.slots
            .iter()
            .find(|s| same(&s.animal, animal))
            .map_or(&[], |s| &s.slots[..])
    }

    /// The skins found of the species called `animal`.
    pub fn skins_of(&self, animal: &str) -> &[Skin] {
        self.skins
            .iter()
            .find(|s| same(&s.animal, animal))
            .map_or(&[], |s| &s.skins[..])
    }
}

/// Names compared without case or surrounding spaces.
fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}
