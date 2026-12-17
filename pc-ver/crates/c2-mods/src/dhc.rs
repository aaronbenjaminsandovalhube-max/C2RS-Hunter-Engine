//! A recipe's `[settings.dhc]`: the DinoHunt Corp terminal's rules
//! (discovery of secret animals, licence costs, what each island offers).
//! Written into the built game as `HUNTDAT/_DHC.TXT` ([`c2_formats::dhc`]),
//! which the menus read when they load the game. Opt-in: absent or
//! `enabled = false`, nothing is written and the build is unchanged.
//!
//! ```toml
//! [settings.dhc]
//! enabled = true
//! discovery = "sighting"       # off (default), sighting, scan or kill
//! licence_cost = 200           # score points (default 200)
//! other_maps_color = "#5cff9d" # the automatic "Other maps" World
//!
//! [settings.dhc.theme]         # menu colours by slot (c2_formats::dhc_theme)
//! hi = "#ffd070"
//! bg = "#0a0a14"
//!
//! [[settings.dhc.animals]]
//! name = "Velociraptor"
//! discovery = "kill"
//! licence_cost = 500
//!
//! [[settings.dhc.islands]]
//! area = "Vengar Peninsula"    # as the balance editor names it
//! animals = ["Parasaurolophus", "Pachycephalosaurus"]   # empty: all
//! weapons = ["Pistol", "Shotgun"]
//! equipment = ["Radar"]
//! times = ["dawn", "day"]
//!
//! [[settings.dhc.map_groups]]   # crate::map_group
//! name = "Anachronous"
//! color = "#46d9ff"
//! maps = ["AREA7", "AREA8"]
//! animals = ["Velociraptor"]
//! ```

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use c2_formats::dhc as fmt;
use c2_formats::dhc_theme as fmt_theme;
use c2_vfs::{MemBackend, Vfs};

use crate::variants::Resident;
use crate::ModError;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dhc {
    pub enabled: bool,
    /// `off` (default), `sighting`, `scan` or `kill`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub discovery: String,
    /// Score points; unset: 200.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub licence_cost: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub animals: Vec<Animal>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub islands: Vec<Island>,
    /// Map groups ("Worlds") and their exclusives (`crate::map_group`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub map_groups: Vec<crate::map_group::MapGroup>,
    /// The hologram colour of the "Other maps" World, `#rrggbb` (empty: the
    /// terminal's green).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub other_maps_color: String,
    /// The menu's colour overrides: slot key (`c2_formats::dhc_theme`) to
    /// `#rrggbb`. Unset slots keep the player's own colour theme.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub theme: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Animal {
    pub name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub discovery: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub licence_cost: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Island {
    /// The area's name, as the balance editor lists it.
    pub area: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub animals: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub weapons: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub equipment: Vec<String>,
    /// `dawn`, `day`, `night`; empty: all.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub times: Vec<String>,
}

/// The equipment names an island can list (the last two with dynamic time).
pub const EQUIPMENT: [&str; 6] = [
    "Camouflage",
    "Radar",
    "Cover Scent",
    "Double Ammo",
    "Night Vision",
    "Flashlight",
];

fn clean(list: &[String]) -> Vec<String> {
    list.iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

impl Dhc {
    /// The theme table as overrides; unknown slots and bad colours are left
    /// out (see [`Dhc::theme_problems`]).
    pub fn theme_overrides(&self) -> fmt_theme::Theme {
        let mut t = fmt_theme::Theme::default();
        for (key, value) in &self.theme {
            if let (Some(i), Some(c)) = (fmt_theme::find(key), fmt::parse_color(value)) {
                t.set(i, Some(c));
            }
        }
        t
    }

    /// What is wrong in the theme table, one line each.
    pub fn theme_problems(&self) -> Vec<String> {
        self.theme
            .iter()
            .filter_map(|(k, v)| match (fmt_theme::find(k), fmt::parse_color(v)) {
                (None, _) => Some(format!("theme: no colour slot called \"{k}\"")),
                (_, None) => Some(format!("theme: {k} = \"{v}\" is not #rrggbb")),
                _ => None,
            })
            .collect()
    }

    /// The file's form; `maps` gives each area name's map (islands whose
    /// area it lacks are skipped). Unknown modes fall back to the default.
    pub fn to_format(&self, maps: &[(String, String)]) -> fmt::Dhc {
        let map = |name: &str| {
            maps.iter()
                .find(|(n, m)| {
                    n.eq_ignore_ascii_case(name.trim()) || m.eq_ignore_ascii_case(name.trim())
                })
                .map(|(_, m)| m.clone())
        };
        let cost = |c: u32| c.clamp(fmt::LICENCE_RANGE.0, fmt::LICENCE_RANGE.1);
        fmt::Dhc {
            discovery: fmt::Discovery::from_key(&self.discovery).unwrap_or_default(),
            licence_cost: self.licence_cost.map_or(fmt::DEFAULT_LICENCE_COST, cost),
            animals: self
                .animals
                .iter()
                .filter(|a| !a.name.trim().is_empty())
                .map(|a| fmt::Animal {
                    name: a.name.trim().into(),
                    discovery: fmt::Discovery::from_key(&a.discovery),
                    licence_cost: a.licence_cost.map(cost),
                })
                .filter(|a| a.discovery.is_some() || a.licence_cost.is_some())
                .collect(),
            islands: self
                .islands
                .iter()
                .filter_map(|i| {
                    let mut times = 0u8;
                    for t in &i.times {
                        if let Some(b) = fmt::TIMES
                            .iter()
                            .position(|x| x.eq_ignore_ascii_case(t.trim()))
                        {
                            times |= 1 << b;
                        }
                    }
                    Some(fmt::Island {
                        area: map(&i.area)?,
                        animals: clean(&i.animals),
                        weapons: clean(&i.weapons),
                        equipment: clean(&i.equipment),
                        times: if times == 7 { 0 } else { times },
                        ..fmt::Island::default()
                    })
                })
                .collect(),
            groups: Vec::new(),
            other_color: fmt::parse_color(&self.other_maps_color),
            theme: self.theme_overrides(),
        }
    }

    /// The layer to put over the built game in `vfs`, when the section is
    /// on. `residents`: the base and the combined standalones
    /// (`standalone::Built::residents`; empty when none are combined), for
    /// map groups naming a `game`.
    pub fn layer(&self, vfs: &Vfs, residents: &[Resident]) -> Result<Option<MemBackend>, ModError> {
        if !self.enabled {
            return Ok(None);
        }
        let maps = if self.islands.is_empty() && self.map_groups.is_empty() {
            Vec::new()
        } else {
            crate::balance::area_maps(vfs)?
        };
        let mut file = self.to_format(&maps);
        if !self.map_groups.is_empty() {
            let menu_animals = if self.map_groups.iter().any(|g| g.game_animals) {
                crate::validate::Names::read(vfs)?.animals
            } else {
                Vec::new()
            };
            let game = crate::map_group::Game {
                maps: &maps,
                menu_animals: &menu_animals,
                residents,
            };
            crate::map_group::apply(&self.map_groups, &game, &mut file);
        }
        let mut m = MemBackend::new();
        m.insert(fmt::PATH, file.to_text().into_bytes());
        Ok(Some(m))
    }

    /// Puts the layer over `vfs` (nothing when off). True when it did.
    pub fn push(&self, vfs: &mut Vfs, residents: &[Resident]) -> Result<bool, ModError> {
        Ok(match self.layer(vfs, residents)? {
            Some(l) => {
                vfs.push("dhc", Box::new(l));
                true
            }
            None => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section() -> Dhc {
        toml::from_str(
            r#"
            enabled = true
            discovery = "scan"
            licence_cost = 300
            [[animals]]
            name = "Raptor"
            discovery = "kill"
            [[animals]]
            name = "Plain"
            [[animals]]
            name = "Rex"
            licence_cost = 900000
            [[islands]]
            area = "Ravan"
            animals = ["Trike", " "]
            times = ["Dawn", "day", "night"]
            [[islands]]
            area = "Gone"
            weapons = ["Pistol"]
            "#,
        )
        .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn a_recipe_section_becomes_the_settings_file() {
        let maps = [("Ravan".to_string(), "area2".to_string())];
        let f = section().to_format(&maps);
        assert_eq!(f.discovery, fmt::Discovery::Scan);
        assert_eq!(f.licence_cost, 300);
        assert_eq!(f.animals.len(), 2, "animals without settings are left out");
        assert_eq!(f.licence_cost_of("rex"), fmt::LICENCE_RANGE.1);
        assert_eq!(f.islands.len(), 1, "an island on a missing area is dropped");
        assert_eq!(f.islands[0].area, "area2");
        assert_eq!(f.islands[0].animals, ["Trike"]);
        assert_eq!(f.islands[0].times, 0, "every time is no restriction");
        assert_eq!(fmt::Dhc::parse(f.to_text().as_bytes()), f);
    }

    #[test]
    fn theme_slots_reach_the_file_and_bad_ones_are_reported() {
        let d: Dhc = toml::from_str(
            "enabled = true\n[theme]\nhi = \"#ffd070\"\nnope = \"#000000\"\nbg = \"red\"\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let f = d.to_format(&[]);
        let hi = fmt_theme::find("hi").unwrap_or(0);
        assert_eq!(f.theme.get(hi), Some([0xff, 0xd0, 0x70]));
        assert_eq!(f.theme.to_text().lines().count(), 1);
        assert_eq!(d.theme_problems().len(), 2);
        assert_eq!(fmt::Dhc::parse(f.to_text().as_bytes()), f);
    }

    #[test]
    fn off_or_absent_writes_nothing_and_unset_cost_is_200() {
        let vfs = Vfs::new();
        let mut d = section();
        d.enabled = false;
        assert!(matches!(d.layer(&vfs, &[]), Ok(None)));
        let d = Dhc {
            enabled: true,
            ..Dhc::default()
        };
        assert_eq!(d.to_format(&[]).licence_cost, 200);
        let mut vfs = Vfs::new();
        assert!(d.push(&mut vfs, &[]).unwrap_or(false));
        let back = fmt::Dhc::parse(&vfs.read(fmt::PATH).unwrap_or_default());
        assert_eq!(back, fmt::Dhc::default());
    }
}
