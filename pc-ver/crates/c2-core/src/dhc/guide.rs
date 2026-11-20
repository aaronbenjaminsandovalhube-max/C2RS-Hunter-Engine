//! What the Field Guide (DHC OS on PC and Android) shows beyond the hunt
//! setup's lists, from the hunter's record: the species the setup does not
//! list (secret animals, roaming add-ons the menu leaves out) once the
//! hunter has killed one, been killed by one or identified one through the
//! binoculars, and each species' skin variants found the same way. A
//! secret or aquatic dinosaur not found yet is listed as `???` with only
//! the maps it is reported on; a skin never found is only its place. The
//! platform reads the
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
    /// What kind of find it is (docs/SPECIES-VARIANTS.md P12).
    pub kind: Find,
}

/// How a species not on the hunt setup joins the guide.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Find {
    /// A secret or unlicensed dinosaur: found by killing one, being
    /// killed by one or identifying one through the binoculars; counted
    /// among a map's unknown dinosaurs until then.
    #[default]
    Secret,
    /// An aquatic dinosaur worth points: found the same way; a map counts
    /// it on its own line ("aquatic dinos discovered"), not as unknown.
    Aquatic,
    /// Ambient wildlife on land: listed from the start, never counted on
    /// a map.
    Ambient,
    /// An aquatic animal worth no points: listed from the start, never
    /// counted on a map (it only adds life to the water).
    AquaticAmbient,
}

impl Find {
    /// The kind of an animal of AI `ai` worth `score` points, when it is
    /// not a huntable (AI 10 to 29): ambient wildlife (1 to 9) and a
    /// dialect game's waders and swimmers (30 to 34). `None`: neither.
    pub fn of_wild(ai: i32, score: f32) -> Option<Self> {
        match ai {
            1..=9 => Some(Find::Ambient),
            30..=34 if score > 0.0 => Some(Find::Aquatic),
            30..=34 => Some(Find::AquaticAmbient),
            _ => None,
        }
    }

    /// Whether the guide lists it without a find.
    pub fn always(self) -> bool {
        matches!(self, Find::Ambient | Find::AquaticAmbient)
    }

    /// The heading its file shows under the name; none for a dinosaur.
    pub fn label(self) -> Option<&'static str> {
        match self {
            Find::Secret => None,
            Find::Aquatic => Some("AQUATIC"),
            Find::Ambient | Find::AquaticAmbient => Some("AMBIENT WILDLIFE"),
        }
    }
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
    /// Not even a place in the guide until the hunter finds it (D53).
    pub secret: bool,
    /// The hunt menu slot whose picture was drawn for its model (D56).
    pub menu: Option<usize>,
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

/// What an unidentified species is called in the guide: its name, picture,
/// figures and skins stay out until it is found.
pub const UNKNOWN_NAME: &str = "???";

/// What the guide shows beyond the catalog for one hunter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Guide {
    /// The unlisted species found, in the candidates' order. The guide's
    /// animals are the catalog's, then these, then [`Guide::unknown`].
    pub found: Vec<Unlisted>,
    /// The secret and aquatic dinosaurs not found yet that are reported on
    /// at least one area, in the candidates' order: listed as
    /// [`UNKNOWN_NAME`], their file only their areas. A species reported
    /// nowhere stays off the guide until found.
    pub unknown: Vec<Unlisted>,
    /// The skins found, per species that has any.
    pub skins: Vec<SkinSet>,
    /// Every skin place of each species with two or more skins, found or
    /// not (the skin box's tiles).
    pub slots: Vec<SkinSlots>,
    /// Every aquatic dinosaur that may turn up, found or not, with its
    /// areas: a map's "aquatic dinos discovered" line counts them.
    pub aquatics: Vec<Unlisted>,
    /// Per catalog animal: the hunter found it (the Field Guide's status
    /// filter).
    pub listed_found: Vec<bool>,
}

/// A species' skin places in its variant group's order: `Some(k)` is skin
/// `k` of [`Guide::skins_of`], `None` one not found yet. A skin never
/// found is no more than its place: its name and model stay out of the
/// guide. A secret skin not found has no place either.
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
        let listed = |n: &str| cat.animals.iter().any(|a| same(&a.name, n));
        let met = |u: &Unlisted| u.kind.always() || rec.is_some_and(|r| r.found(u.name.trim()));
        let mut found: Vec<Unlisted> = Vec::new();
        for u in unlisted.iter().filter(|u| !listed(&u.name) && met(u)) {
            merge(&mut found, u);
        }
        let mut unknown: Vec<Unlisted> = Vec::new();
        for u in unlisted {
            let hidden = matches!(u.kind, Find::Secret | Find::Aquatic)
                && !u.areas.is_empty()
                && !listed(&u.name)
                && !found.iter().any(|f| same(&f.name, &u.name));
            if hidden {
                merge(&mut unknown, u);
            }
        }
        let mut aquatics: Vec<Unlisted> = Vec::new();
        for u in unlisted.iter().filter(|u| u.kind == Find::Aquatic) {
            merge(&mut aquatics, u);
        }
        let listed_found = cat
            .animals
            .iter()
            .map(|a| rec.is_some_and(|r| r.found(a.name.trim())))
            .collect();
        let Some(rec) = rec else {
            return Guide {
                found,
                unknown,
                aquatics,
                listed_found,
                ..Guide::default()
            };
        };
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
                    .filter_map(|s| {
                        let found = s.found_in(rec, &set.animal);
                        (found || !s.secret).then(|| {
                            found.then(|| {
                                k += 1;
                                k - 1
                            })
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
            unknown,
            skins,
            slots,
            aquatics,
            listed_found,
        }
    }

    /// Area `area`'s aquatic dinosaurs: `(found, in all)`.
    pub fn aquatic_on(&self, area: usize) -> (usize, usize) {
        let here: Vec<&Unlisted> = self
            .aquatics
            .iter()
            .filter(|a| a.areas.contains(&area))
            .collect();
        let found = here
            .iter()
            .filter(|a| self.found.iter().any(|f| same(&f.name, &a.name)))
            .count();
        (found, here.len())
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

/// The cooked registry's skin sets (`HUNTDAT/_SPECIES.TXT`) as the guide
/// lists them.
pub fn skin_sets(reg: &c2_formats::species_reg::Registry) -> Vec<SkinSet> {
    reg.skin_sets
        .iter()
        .map(|s| SkinSet {
            animal: s.animal.clone(),
            skins: s
                .skins
                .iter()
                .map(|k| Skin {
                    id: k.id.clone(),
                    aliases: k.aliases.clone(),
                    name: k.name.clone(),
                    file: k.file.clone(),
                    secret: k.secret,
                    menu: k.menu,
                })
                .collect(),
        })
        .collect()
}

/// Adds `u` to `list` under its trimmed name, or its areas to the entry of
/// the same name. A blank name is skipped.
fn merge(list: &mut Vec<Unlisted>, u: &Unlisted) {
    let name = u.name.trim();
    if name.is_empty() {
        return;
    }
    match list.iter_mut().find(|f| same(&f.name, name)) {
        Some(f) => {
            for a in &u.areas {
                if !f.areas.contains(a) {
                    f.areas.push(*a);
                }
            }
        }
        None => list.push(Unlisted {
            name: name.into(),
            areas: u.areas.clone(),
            kind: u.kind,
        }),
    }
}

/// Names compared without case or surrounding spaces.
fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}
