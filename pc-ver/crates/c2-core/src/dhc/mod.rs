//! The DinoHunt Corp terminal ("DHC OS"): an optional in-universe front end
//! for the hunt setup. This is its shared model, the same on every
//! platform: what the pack offers ([`Catalog`]), what the recipe's rules
//! allow on each island ([`Rules`], from `_DHC.TXT`), the terminal's
//! screens and actions ([`terminal::Terminal`]) and what the field
//! manual's files say (`specimen`, `survey`, `armoury`, with the species
//! and skins found beyond the catalog in `guide`), and the Advanced
//! DHC OS UI's preparation over the terminal (`prep`), and the screens over
//! a hunt (`hunt_end`). No rendering, no I/O: each platform draws the state
//! and turns its input into [`terminal::Action`]s.
//!
//! Without `_DHC.TXT` the terminal offers what the original menu offers.

use alloc::string::String;
use alloc::vec::Vec;

pub use c2_formats::dhc::{Dhc, Discovery, Island, MapGroup, WORLD_GREEN};

pub mod armoury;
pub mod beep;
pub mod book;
pub mod filter;
pub mod guide;
#[cfg(any(feature = "std", feature = "portable-hunt"))]
pub mod hunt_end;
mod keys;
pub mod missions;
pub mod prep;
pub mod senses;
pub mod specimen;
pub mod survey;
pub mod terminal;
pub mod theme;
pub mod wild;
pub mod wild_class;

#[cfg(test)]
mod tests;

/// The hunt setup's lists, in the order the original menu has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Area,
    Targets,
    Arms,
    Gear,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Area, Tab::Targets, Tab::Arms, Tab::Gear];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn title(self) -> &'static str {
        match self {
            Tab::Area => "AREA",
            Tab::Targets => "TARGETS",
            Tab::Arms => "ARMS",
            Tab::Gear => "GEAR",
        }
    }
}

/// One thing the menu lists: its name and price.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Item {
    pub name: String,
    pub price: i32,
    /// Areas: the map's name (`AREA1`), which islands are keyed by.
    pub stem: String,
    /// Its `Name #2` key ([`Item::of_menu`]); empty: the list it is in is
    /// in the game's menu order, so its place there gives the key
    /// ([`Catalog::key`]).
    pub key: String,
}

impl AsRef<str> for Item {
    fn as_ref(&self) -> &str {
        &self.name
    }
}

impl Item {
    pub fn new(name: &str, price: i32) -> Self {
        Item {
            name: name.into(),
            price,
            stem: String::new(),
            key: String::new(),
        }
    }
}

/// What the pack offers, as the platform's own menu loaded it. Indices
/// into these lists are the front end's, so a loadout maps straight back;
/// a list may be sorted or leave entries out, its items then carrying their
/// menu-order keys ([`Item::of_menu`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    pub areas: Vec<Item>,
    pub animals: Vec<Item>,
    pub weapons: Vec<Item>,
    pub equipment: Vec<Item>,
}

impl Catalog {
    pub fn list(&self, tab: Tab) -> &[Item] {
        match tab {
            Tab::Area => &self.areas,
            Tab::Targets => &self.animals,
            Tab::Arms => &self.weapons,
            Tab::Gear => &self.equipment,
        }
    }
}

/// Limits the platform's menu applies beside the recipe's rules (the
/// instance's times of day, `--max-picks`, the hardcore hunt ruleset), so
/// the terminal refuses what the original menu refuses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Limits {
    /// Bit per time of day (0 dawn, 1 day, 2 night); 0: every time.
    pub times: u8,
    pub max_animals: Option<usize>,
    pub max_weapons: Option<usize>,
    /// Equipment the hunt leaves out (indices into the catalog's list).
    pub barred_equipment: Vec<usize>,
}

/// The island the rules name for a map, by its file stem (`AREA1`) or,
/// failing that, its menu name. None: the map is unrestricted.
pub fn island_for<'a>(dhc: Option<&'a Dhc>, stem: &str, name: &str) -> Option<&'a Island> {
    let dhc = dhc?;
    dhc.island(stem).or_else(|| dhc.island(name))
}

/// Whether the item called `name` (or keyed so: [`Catalog::key`]) from
/// list `tab` may be picked on `island`.
pub fn island_allows(island: Option<&Island>, tab: Tab, name: &str) -> bool {
    match (tab, island) {
        (Tab::Area, _) | (_, None) => true,
        (Tab::Targets, Some(isl)) => isl.allows_animal(name),
        (Tab::Arms, Some(isl)) => isl.allows_weapon(name),
        (Tab::Gear, Some(isl)) => isl.allows_equipment(name),
    }
}

/// [`island_allows`] for entry `i` of the menu's `names`, a whole list in
/// the game's menu order (a [`Catalog`] may not be one: its items carry
/// their keys). It tells same-named entries apart: the rules' `Rifle #2`
/// is the second "Rifle".
pub fn island_allows_at<S: AsRef<str>>(
    island: Option<&Island>,
    tab: Tab,
    names: &[S],
    i: usize,
) -> bool {
    match (tab, island) {
        (Tab::Area, _) | (_, None) => true,
        (Tab::Targets, Some(isl)) => isl.allows_animal_at(names, i),
        (Tab::Arms, Some(isl)) => isl.allows_weapon_at(names, i),
        (Tab::Gear, Some(isl)) => isl.allows_equipment_at(names, i),
    }
}

/// [`island_hides`] for entry `i` of the menu's `names`.
pub fn island_hides_at<S: AsRef<str>>(
    island: Option<&Island>,
    tab: Tab,
    names: &[S],
    i: usize,
) -> bool {
    match (tab, island) {
        (Tab::Targets, Some(isl)) => isl.hides_animal_at(names, i),
        (Tab::Arms, Some(isl)) => isl.hides_weapon_at(names, i),
        _ => false,
    }
}

/// Whether the item called `name` from list `tab` is left out of
/// `island`'s lists altogether (another map group's exclusive), rather than
/// listed as restricted. A hidden item is never allowed either.
pub fn island_hides(island: Option<&Island>, tab: Tab, name: &str) -> bool {
    match (tab, island) {
        (Tab::Targets, Some(isl)) => isl.hides_animal(name),
        (Tab::Arms, Some(isl)) => isl.hides_weapon(name),
        _ => false,
    }
}

/// The entries of `order` that a list of `tab` shows on `island`: all but
/// those it hides ([`island_hides_at`]), in `order`'s order. Entries are
/// indices into the menu's `names`, in the game's menu order. What an
/// island merely does not issue stays listed, as restricted
/// ([`Rules::listed`] is the same for a [`Catalog`]).
pub fn island_listed<S: AsRef<str>>(
    island: Option<&Island>,
    tab: Tab,
    names: &[S],
    order: impl IntoIterator<Item = usize>,
) -> Vec<usize> {
    order
        .into_iter()
        .filter(|&i| !island_hides_at(island, tab, names, i))
        .collect()
}

/// The World the menus list maps no group holds under, last.
pub const OTHER_MAPS: &str = "Other maps";

/// A map group as the menus list it: its name, its areas (catalog
/// indices, in the catalog's order) and its hologram's colour.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub areas: Vec<usize>,
    /// The recipe's colour, or [`WORLD_GREEN`].
    pub color: [u8; 3],
    /// The automatic World of the maps no group holds ([`OTHER_MAPS`]).
    pub other: bool,
}

/// Whether a hunt start breaks `island`'s rules: an animal, weapon or
/// piece of gear it does not list, or a time it does not offer. The
/// original menus refuse such a start (picks kept from another area, or a
/// save edited by hand).
pub fn island_forbids(
    island: Option<&Island>,
    animals: &[&str],
    weapons: &[&str],
    equipment: &[&str],
    time: usize,
) -> bool {
    let Some(isl) = island else {
        return false;
    };
    !isl.allows_time(time)
        || [
            (Tab::Targets, animals),
            (Tab::Arms, weapons),
            (Tab::Gear, equipment),
        ]
        .into_iter()
        .any(|(tab, names)| names.iter().any(|n| !island_allows(Some(isl), tab, n)))
}

/// The rules in force: the recipe's `_DHC.TXT`, if any, over the catalog.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    pub dhc: Option<Dhc>,
    pub limits: Limits,
}

impl Rules {
    /// Whether item `i` of `tab` may be picked on area `area`.
    pub fn allows(&self, cat: &Catalog, area: usize, tab: Tab, i: usize) -> bool {
        if i >= cat.list(tab).len() {
            return false;
        }
        if tab == Tab::Gear && self.limits.barred_equipment.contains(&i) {
            return false;
        }
        self.issues(cat, area, tab, i)
    }

    /// Whether area `area`'s island lists issue item `i` of `tab` (the
    /// hunt's barred gear aside).
    fn issues(&self, cat: &Catalog, area: usize, tab: Tab, i: usize) -> bool {
        self.island(cat, area)
            .is_none_or(|isl| island_allows(Some(isl), tab, &cat.key(tab, i)))
    }

    /// Whether time `t` (0 dawn, 1 day, 2 night) is offered on `area`.
    pub fn allows_time(&self, cat: &Catalog, area: usize, t: usize) -> bool {
        let inst = self.limits.times == 0 || (t < 8 && self.limits.times & (1 << t) != 0);
        inst && self.island(cat, area).is_none_or(|i| i.allows_time(t))
    }

    /// Whether the Advanced UI's carousels list item `i` of `tab` on area
    /// `area`: not hidden and issued by the map's island lists. What the
    /// map does not issue is left out there instead of listed as
    /// restricted (the hardcore hunt's barred gear is not this rule's).
    pub fn offers(&self, cat: &Catalog, area: usize, tab: Tab, i: usize) -> bool {
        i < cat.list(tab).len() && !self.hides(cat, area, tab, i) && self.issues(cat, area, tab, i)
    }

    /// Whether item `i` of `tab` is left out of area `area`'s lists (see
    /// [`island_hides`]).
    pub fn hides(&self, cat: &Catalog, area: usize, tab: Tab, i: usize) -> bool {
        i < cat.list(tab).len()
            && self
                .island(cat, area)
                .is_some_and(|isl| island_hides(Some(isl), tab, &cat.key(tab, i)))
    }

    /// The items of `tab` area `area`'s setup lists show: all but those it
    /// hides, in the catalog's order.
    pub fn listed(&self, cat: &Catalog, area: usize, tab: Tab) -> Vec<usize> {
        (0..cat.list(tab).len())
            .filter(|&i| !self.hides(cat, area, tab, i))
            .collect()
    }

    /// The map groups ("Worlds") with the areas the catalog has of each,
    /// in the rules' order, then [`OTHER_MAPS`] with the areas no group
    /// holds. Groups with no area in the catalog are left out. Empty when
    /// the rules define no groups: the menus list the maps as they are.
    pub fn groups(&self, cat: &Catalog) -> Vec<Group> {
        let Some(dhc) = self.dhc.as_ref().filter(|d| !d.groups.is_empty()) else {
            return Vec::new();
        };
        let group_of = |a: &Item| {
            dhc.groups
                .iter()
                .position(|g| g.has(&a.stem) || g.has(&a.name))
        };
        let mut v: Vec<Group> = dhc
            .groups
            .iter()
            .map(|g| Group {
                name: g.name.clone(),
                areas: Vec::new(),
                color: g.color.unwrap_or(WORLD_GREEN),
                other: false,
            })
            .chain(core::iter::once(Group {
                name: OTHER_MAPS.into(),
                areas: Vec::new(),
                color: dhc.other_color.unwrap_or(WORLD_GREEN),
                other: true,
            }))
            .collect();
        let other = v.len() - 1;
        for (i, a) in cat.areas.iter().enumerate() {
            v[group_of(a).unwrap_or(other)].areas.push(i);
        }
        v.retain(|g| !g.areas.is_empty());
        v
    }

    /// The items of `tab` (dinosaurs or guns) exclusive to World `g`: hidden
    /// on some map outside it and on none of its own.
    pub fn exclusives(&self, cat: &Catalog, g: &Group, tab: Tab) -> Vec<usize> {
        let outside: Vec<usize> = (0..cat.areas.len())
            .filter(|a| !g.areas.contains(a))
            .collect();
        (0..cat.list(tab).len())
            .filter(|&i| {
                outside.iter().any(|&a| self.hides(cat, a, tab, i))
                    && !g.areas.iter().any(|&a| self.hides(cat, a, tab, i))
            })
            .collect()
    }

    /// The island of area `area`, when the rules name one.
    pub fn island(&self, cat: &Catalog, area: usize) -> Option<&Island> {
        let a = cat.areas.get(area)?;
        island_for(self.dhc.as_ref(), &a.stem, &a.name)
    }
}

/// The original's kill-score multipliers for the accessories picked
/// (`Game.cpp`, `AddScore`: tranquilizer ×1.25, radar ×0.70, cover scent
/// ×0.80, camouflage ×0.85), and the advanced binoculars' ×0.60 and scuba
/// gear's ×0.85 (not in the original), matched by the equipment's name.
pub fn earnings_factor<'a>(equipment: impl IntoIterator<Item = &'a str>, tranq: bool) -> f32 {
    let mut k = if tranq { 1.25 } else { 1.0 };
    for name in equipment {
        let n = name.trim();
        for (key, f) in [
            ("radar", 0.70),
            ("cover scent", 0.80),
            ("camouflage", 0.85),
            (
                "advanced binoculars",
                crate::game::ADVANCED_BINOCULARS_SCORE,
            ),
            ("scuba gear", crate::game::SCUBA_SCORE),
        ] {
            if n.eq_ignore_ascii_case(key) {
                k *= f;
            }
        }
    }
    k
}

/// What the terminal sends the hunt: indices into the [`Catalog`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Loadout {
    pub area: usize,
    pub animals: Vec<usize>,
    pub weapons: Vec<usize>,
    pub equipment: Vec<usize>,
    /// 0 dawn, 1 day, 2 night.
    pub time: usize,
    /// Observer mode: watch the animals, unarmed and free.
    pub observer: bool,
    /// A hardcore hunt: the recipe's ruleset applies (a regular hunt
    /// ignores it).
    pub hardcore: bool,
}
