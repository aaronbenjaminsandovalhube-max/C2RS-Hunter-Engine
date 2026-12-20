//! A recipe's `[[settings.world.missions]]`: fixed challenges on an area
//! (an advanced setting, not in the original game). A mission pre-sets the
//! time of day, the animals on the map, the weapons and the equipment; the
//! hunter enters by one of its player starts, makes its kills and leaves by
//! one of its extraction points. Written into `HUNTDAT/_WORLD.TXT` with the
//! rest of `[settings.world]` ([`c2_formats::mission`]).
//!
//! Missions are offered from the DHC OS terminal only: with the original
//! menus they are hidden. The lists are the mission's whole loadout (an
//! empty `equipment`: none carried).
//!
//! ```toml
//! [[settings.world.missions]]
//! id = "rex-run"                   # letters, digits, - and _
//! name = "Rex run"
//! area = "Vengar Peninsula"        # as the balance editor names it
//! hard = true                     # a hard mission (default: easy)
//! trophies = true                  # its kills count as trophies (default: no)
//! escape = "normal"                # leaving early: "fail" (default) or "normal"
//! time = "night"                   # dawn, day (default) or night
//! entries = ["beach"]              # ids of [[settings.world.spawns]] there
//! exits = ["pad"]                  # ids of [[settings.world.extractions]]
//! animals = ["Tyrannosaurus Rex", "Velociraptor"]
//! weapons = ["Shotgun"]
//! equipment = ["Radar"]
//! time_limit = 600                 # seconds; unset: none
//! requires = ["first-steps"]       # missions to complete first
//! kills = [
//!     { name = "Tyrannosaurus Rex", count = 1 },
//!     { count = 3 },               # no name: any of the mission's animals
//! ]
//! ```

use serde::{Deserialize, Serialize};

use c2_formats::mission as fmt;
use c2_formats::rules::TIMES;
use c2_formats::world::{self as world_fmt, valid_id};

use crate::mission_map::Bad;
use crate::validate::Names;
use crate::world::{Marker, World};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kill {
    /// The animal; empty: any of the mission's animals.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub count: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mission {
    pub id: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The area's name, as the balance editor lists it.
    pub area: String,
    /// `dawn`, `day` or `night`; empty: day.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub time: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exits: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub animals: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub weapons: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub equipment: Vec<String>,
    /// Seconds; unset: no limit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_limit: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kills: Vec<Kill>,
    /// A hard mission; unset: easy.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hard: bool,
    /// Kills count as trophies; unset: they do not.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub trophies: bool,
    /// What leaving early counts as: `fail` or `normal`; unset: the
    /// recipe's `mission_rules.escape`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escape: Option<String>,
}

/// `[settings.world.mission_rules]`: the rules on every mission. Unset
/// values are the defaults of [`fmt::MissionRules`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// Hard missions unlock only after every easy mission is completed
    /// (default on).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hard_after_easy: Option<bool>,
    /// Hard missions can be played from the start (default off).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hard_open: Option<bool>,
    /// Every mission is free (default off).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_all: Option<bool>,
    /// Every hard mission is free (default off).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub free_hard: Option<bool>,
    /// Flat price of an easy mission (default 0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub easy_cost: Option<u32>,
    /// Flat price of a hard mission, before its gear (default 200).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hard_cost: Option<u32>,
    /// Mission kills may count as trophies; false overrides every
    /// mission's own flag (default on).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trophies: Option<bool>,
    /// What leaving a mission early counts as, unless the mission says:
    /// `fail` (a failed try) or `normal` (the ordinary way out; default
    /// `fail`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escape: Option<String>,
    /// Colour of the completed bar, `#rrggbb` (default green).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done_color: Option<String>,
    /// Colour of the tried-and-failed glow, `#rrggbb` (default red).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed_color: Option<String>,
}

impl Rules {
    pub fn is_blank(&self) -> bool {
        *self == Self::default()
    }

    /// The rules the game reads.
    pub fn to_format(&self) -> fmt::MissionRules {
        let d = fmt::MissionRules::default();
        fmt::MissionRules {
            hard_after_easy: self.hard_after_easy.unwrap_or(d.hard_after_easy),
            hard_open: self.hard_open.unwrap_or(d.hard_open),
            free_all: self.free_all.unwrap_or(d.free_all),
            free_hard: self.free_hard.unwrap_or(d.free_hard),
            easy_cost: self.easy_cost.map_or(d.easy_cost, |c| c.min(fmt::COST_MAX)),
            hard_cost: self.hard_cost.map_or(d.hard_cost, |c| c.min(fmt::COST_MAX)),
            trophies: self.trophies.unwrap_or(d.trophies),
            escape: parse_escape(self.escape.as_deref()).unwrap_or(d.escape),
            done_color: parse_color(self.done_color.as_deref()).unwrap_or(d.done_color),
            failed_color: parse_color(self.failed_color.as_deref()).unwrap_or(d.failed_color),
        }
    }
}

/// `fail` or `normal`; an unknown word is `fail`, unset is none.
fn parse_escape(s: Option<&str>) -> Option<fmt::Escape> {
    s.map(|v| fmt::Escape::parse(v).unwrap_or_default())
}

/// `#rrggbb` as the file's `0xRRGGBB`.
fn parse_color(s: Option<&str>) -> Option<u32> {
    let h = s?.trim().strip_prefix('#')?;
    (h.len() == 6)
        .then(|| u32::from_str_radix(h, 16).ok())
        .flatten()
}

fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn clean(list: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in list.iter().map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if !out.iter().any(|o| same(o, s)) {
            out.push(s.into());
        }
    }
    out
}

/// The `ids` that name one of `markers` (by the marker's own spelling).
fn known(ids: &[String], markers: &[world_fmt::Marker]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in ids {
        if let Some(m) = markers.iter().find(|m| same(&m.id, id)) {
            if !out.contains(&m.id) {
                out.push(m.id.clone());
            }
        }
    }
    out
}

impl Mission {
    fn time(&self) -> Option<u8> {
        if self.time.trim().is_empty() {
            return Some(fmt::DEFAULT_TIME);
        }
        TIMES
            .iter()
            .position(|t| same(t, &self.time))
            .map(|t| t as u8)
    }
}

/// Puts `w`'s missions in `out` (which holds the zones and points already);
/// `map` gives an area name's map. Left out: a mission on an area the game
/// lacks, with an unusable or repeated id, or without a usable entry and
/// exit ([`check`] reports each).
pub(crate) fn to_format(
    w: &World,
    out: &mut world_fmt::World,
    map: impl Fn(&str) -> Option<String>,
) {
    for m in &w.missions {
        let id = m.id.trim();
        let Some(area) = map(&m.area) else { continue };
        if !valid_id(id) || out.mission(id).is_some() {
            continue;
        }
        let a = out.area_mut(&area);
        let (entries, exits) = (
            known(&m.entries, &a.spawns),
            known(&m.exits, &a.extractions),
        );
        if entries.is_empty() || exits.is_empty() {
            continue;
        }
        a.missions.push(fmt::Mission {
            id: id.into(),
            title: m.name.trim().into(),
            time: m.time().unwrap_or(fmt::DEFAULT_TIME),
            entries,
            exits,
            animals: clean(&m.animals),
            weapons: clean(&m.weapons),
            equipment: clean(&m.equipment),
            kills: m
                .kills
                .iter()
                .filter(|k| k.count > 0)
                .map(|k| fmt::Kill {
                    name: k.name.trim().into(),
                    count: k.count.clamp(fmt::KILL_RANGE.0, fmt::KILL_RANGE.1),
                })
                .collect(),
            time_limit: m
                .time_limit
                .filter(|s| *s > 0)
                .map_or(0, |s| s.clamp(fmt::LIMIT_RANGE.0, fmt::LIMIT_RANGE.1)),
            requires: clean(&m.requires),
            hard: m.hard,
            trophies: m.trophies,
            escape: parse_escape(m.escape.as_deref()),
        });
    }
    // A requirement on a mission that was left out can never be met.
    let ids: Vec<String> = out
        .areas
        .iter()
        .flat_map(|a| a.missions.iter().map(|m| m.id.clone()))
        .collect();
    for a in &mut out.areas {
        for m in &mut a.missions {
            let own = m.id.clone();
            m.requires
                .retain(|r| !same(r, &own) && ids.iter().any(|i| same(i, r)));
        }
    }
}

/// The missions that can never be offered: each needs, directly or through
/// others, a mission that needs it back.
fn in_cycle(missions: &[Mission]) -> Vec<usize> {
    let find = |id: &str| missions.iter().position(|m| same(&m.id, id));
    let reaches = |from: usize, to: usize| {
        let mut seen = vec![false; missions.len()];
        let mut todo = vec![from];
        while let Some(i) = todo.pop() {
            for r in missions[i].requires.iter().filter_map(|r| find(r)) {
                if r == to {
                    return true;
                }
                if !std::mem::replace(&mut seen[r], true) {
                    todo.push(r);
                }
            }
        }
        false
    };
    (0..missions.len()).filter(|&i| reaches(i, i)).collect()
}

/// What looks wrong in `w`'s missions, as warnings (`crate::validate`).
/// `names`: the built game's (none: names are not checked).
pub fn check(w: &World, names: Option<&Names>, warn: &mut dyn FnMut(String, String)) {
    const AT: &str = "settings.world.missions";
    if w.missions.is_empty() {
        return;
    }
    if !w.enabled {
        warn(
            "settings.world.enabled".into(),
            "missions are set but [settings.world] is off; they are not built into the game".into(),
        );
    }
    crate::world::id_faults(AT, w.missions.iter().map(|m| m.id.as_str()), warn);
    for (key, c) in [
        ("done_color", &w.mission_rules.done_color),
        ("failed_color", &w.mission_rules.failed_color),
    ] {
        if c.is_some() && parse_color(c.as_deref()).is_none() {
            warn(
                format!("settings.world.mission_rules.{key}"),
                format!(
                    "{:?} is not #rrggbb; the default is used",
                    c.as_deref().unwrap_or("")
                ),
            );
        }
    }
    let bad_escape = |at: String, v: &Option<String>, warn: &mut dyn FnMut(String, String)| {
        if let Some(v) = v.as_deref().filter(|v| fmt::Escape::parse(v).is_none()) {
            warn(
                at,
                format!("{v:?} is not \"fail\" or \"normal\"; \"fail\" is used"),
            );
        }
    };
    bad_escape(
        "settings.world.mission_rules.escape".into(),
        &w.mission_rules.escape,
        warn,
    );
    let listed = |list: &[String], name: &str| list.iter().any(|n| same(n, name));
    let on = |list: &[Marker], area: &str, id: &str| {
        list.iter()
            .any(|p| same(&p.area, area) && same(&p.id, id) && p.at.is_some())
    };
    for (i, m) in w.missions.iter().enumerate() {
        let at = format!("{AT}[{i}]");
        if m.area.trim().is_empty() {
            warn(format!("{at}.area"), "no area is given; skipped".into());
        } else if names.is_some_and(|n| !listed(&n.areas, &m.area)) {
            warn(
                format!("{at}.area"),
                format!("the game has no area named {:?}; skipped", m.area),
            );
        }
        bad_escape(format!("{at}.escape"), &m.escape, warn);
        if m.time().is_none() {
            warn(
                format!("{at}.time"),
                format!("{:?} is not dawn, day or night; day is used", m.time),
            );
        }
        for (key, ids, points, what) in [
            ("entries", &m.entries, &w.spawns, "player start"),
            ("exits", &m.exits, &w.extractions, "extraction point"),
        ] {
            for (j, id) in ids.iter().enumerate() {
                if !on(points, &m.area, id) {
                    warn(
                        format!("{at}.{key}[{j}]"),
                        format!("{:?} has no {what} called {id:?}; ignored", m.area.trim()),
                    );
                }
            }
            if !ids.iter().any(|id| on(points, &m.area, id)) {
                warn(
                    format!("{at}.{key}"),
                    format!("no usable {what}; the mission is skipped"),
                );
            }
        }
        let facts = names.and_then(|n| n.maps.iter().find(|f| same(&f.area, &m.area)));
        if let Some(t) = facts.and_then(|f| f.terrain.as_ref()) {
            for (key, ids, points) in [
                ("entries", &m.entries, &w.spawns),
                ("exits", &m.exits, &w.extractions),
            ] {
                for (j, id) in ids.iter().enumerate() {
                    let found = points
                        .iter()
                        .find(|p| same(&p.area, &m.area) && same(&p.id, id) && p.at.is_some());
                    let why = match found.and_then(|p| p.at).and_then(|at| t.problem(at)) {
                        Some(Bad::Water) => "is on water",
                        Some(Bad::Steep) => "is on ground too steep to stand on",
                        None => continue,
                    };
                    warn(
                        format!("{at}.{key}[{j}]"),
                        format!(
                            "{id:?} {why} on {:?}; the hunter could not use it",
                            m.area.trim()
                        ),
                    );
                }
            }
        }
        for (key, list, game, what) in [
            ("animals", &m.animals, names.map(|n| &n.animals), "animal"),
            ("weapons", &m.weapons, names.map(|n| &n.weapons), "weapon"),
        ] {
            if list.is_empty() {
                warn(format!("{at}.{key}"), format!("no {what} is listed"));
            }
            for (j, n) in list.iter().enumerate() {
                if game.is_some_and(|g| !listed(g, n)) {
                    warn(
                        format!("{at}.{key}[{j}]"),
                        format!("the game has no {what} named {n:?}"),
                    );
                }
            }
        }
        for (j, e) in m.equipment.iter().enumerate() {
            if !crate::dhc::EQUIPMENT.iter().any(|x| same(x, e)) {
                warn(
                    format!("{at}.equipment[{j}]"),
                    format!("{e:?} is not an equipment name; ignored"),
                );
            }
        }
        if !m.kills.iter().any(|k| k.count > 0) {
            warn(
                format!("{at}.kills"),
                "no kill is required: reaching an exit completes the mission".into(),
            );
        }
        let (lo, hi) = fmt::KILL_RANGE;
        for (j, k) in m.kills.iter().enumerate() {
            if k.count == 0 {
                warn(
                    format!("{at}.kills[{j}].count"),
                    "0 kills; this requirement is skipped".into(),
                );
            } else if k.count > hi {
                warn(
                    format!("{at}.kills[{j}].count"),
                    format!("{} is outside {lo}..={hi}; {hi} is used", k.count),
                );
            }
            if !k.name.trim().is_empty() && facts.is_some_and(|f| !f.spawns(&k.name)) {
                warn(
                    format!("{at}.kills[{j}].name"),
                    format!(
                        "{:?} is never spawned on {:?}; the kill can't be met",
                        k.name,
                        m.area.trim()
                    ),
                );
            }
            if !k.name.trim().is_empty() && !m.animals.is_empty() && !listed(&m.animals, &k.name) {
                warn(
                    format!("{at}.kills[{j}].name"),
                    format!(
                        "{:?} is not among the mission's animals; it can't be met",
                        k.name
                    ),
                );
            }
        }
        if let Some(s) = m.time_limit.filter(|s| *s > 0) {
            let (lo, hi) = fmt::LIMIT_RANGE;
            if !(lo..=hi).contains(&s) {
                warn(
                    format!("{at}.time_limit"),
                    format!(
                        "{s} is outside {lo}..={hi} seconds; {} is used",
                        s.clamp(lo, hi)
                    ),
                );
            }
        }
        for (j, r) in m.requires.iter().enumerate() {
            if same(r, &m.id) {
                warn(
                    format!("{at}.requires[{j}]"),
                    "a mission can't require itself; ignored".into(),
                );
            } else if !w.missions.iter().any(|o| same(&o.id, r)) {
                warn(
                    format!("{at}.requires[{j}]"),
                    format!("no mission is called {r:?}; ignored"),
                );
            }
        }
        gap(w, m, &at, warn);
    }
    for i in in_cycle(&w.missions) {
        warn(
            format!("{AT}[{i}].requires"),
            "it requires a mission that requires it back; it can never be offered".into(),
        );
    }
    let open = |m: &Mission| {
        !m.requires
            .iter()
            .any(|r| !same(r, &m.id) && w.missions.iter().any(|o| same(&o.id, r)))
    };
    if !w.missions.iter().any(open) {
        warn(
            AT.into(),
            "every mission requires another: none is offered at the start".into(),
        );
    }
}

/// The extraction gap rule: one of the mission's entries must be far enough
/// from one of its exits.
fn gap(w: &World, m: &Mission, at: &str, warn: &mut dyn FnMut(String, String)) {
    let side = c2_formats::map::MAP_SIZE as f64;
    let Some(gap) = w
        .min_extraction_gap
        .filter(|g| g.is_finite() && *g > 0.0)
        .map(|g| g.min(f64::from(world_fmt::GAP_RANGE.1)) * side)
    else {
        return;
    };
    let points = |ids: &[String], list: &[Marker]| -> Vec<[f64; 2]> {
        list.iter()
            .filter(|p| same(&p.area, &m.area) && ids.iter().any(|i| same(i, &p.id)))
            .filter_map(|p| p.at)
            .collect()
    };
    let (starts, ends) = (
        points(&m.entries, &w.spawns),
        points(&m.exits, &w.extractions),
    );
    if starts.is_empty() || ends.is_empty() {
        return;
    }
    let far = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) >= gap;
    if !starts.iter().any(|a| ends.iter().any(|b| far(a, b))) {
        warn(
            format!("{at}.exits"),
            format!("no exit is {gap} cells or more from an entry (min_extraction_gap)"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECTION: &str = r#"
        enabled = true
        [[spawns]]
        id = "beach"
        area = "Ravan"
        at = [100.0, 200.0]
        [[spawns]]
        id = "far"
        area = "Vengar"
        at = [10.0, 10.0]
        [[extractions]]
        id = "pad"
        area = "Ravan"
        at = [300.0, 400.0]
        [[missions]]
        id = "rex-run"
        name = "Rex run"
        area = "ravan"
        time = "Night"
        entries = ["Beach", "far", "nowhere"]
        exits = ["pad"]
        animals = ["Tyrannosaurus Rex", " Velociraptor ", "velociraptor"]
        weapons = ["Shotgun"]
        equipment = ["Radar"]
        time_limit = 5
        requires = ["first", "rex-run", "gone"]
        kills = [{ name = "Tyrannosaurus Rex", count = 1 }, { count = 300 }, { count = 0 }]
        [[missions]]
        id = "first"
        area = "Ravan"
        entries = ["beach"]
        exits = ["pad"]
        [[missions]]
        id = "gone"
        area = "Atlantis"
        entries = ["beach"]
        exits = ["pad"]
        [[missions]]
        id = "no-exit"
        area = "Ravan"
        entries = ["beach"]
    "#;

    fn section() -> World {
        toml::from_str(SECTION).unwrap_or_else(|e| panic!("{e}"))
    }

    fn maps() -> Vec<(String, String)> {
        vec![
            ("Vengar".to_string(), "area1".to_string()),
            ("Ravan".to_string(), "area2".to_string()),
        ]
    }

    #[test]
    fn a_bad_mission_colour_is_warned_about() {
        let mut w = section();
        w.mission_rules.done_color = Some("green".into());
        w.mission_rules.failed_color = Some("#ff0000".into());
        let mut keys = Vec::new();
        check(&w, None, &mut |k, _| keys.push(k));
        assert!(keys.iter().any(|k| k.ends_with("mission_rules.done_color")));
        assert!(!keys.iter().any(|k| k.ends_with("failed_color")));
    }

    #[test]
    fn escape_value_validated() {
        let mut w = section();
        w.mission_rules.escape = Some("sometimes".into());
        w.missions[0].escape = Some("normal".into());
        w.missions[1].escape = Some("nope".into());
        let mut keys = Vec::new();
        check(&w, None, &mut |k, _| keys.push(k));
        assert!(keys.iter().any(|k| k.ends_with("mission_rules.escape")));
        assert!(keys.iter().any(|k| k.ends_with("missions[1].escape")));
        assert!(!keys.iter().any(|k| k.ends_with("missions[0].escape")));
        let f = w.to_format(&maps());
        assert_eq!(f.mission_rules.escape, fmt::Escape::Fail);
        assert_eq!(
            f.mission("rex-run").unwrap().1.escape,
            Some(fmt::Escape::Normal)
        );
    }

    #[test]
    fn per_mission_escape_overrides_recipe_default() {
        let mut w = section();
        w.mission_rules.escape = Some("normal".into());
        w.missions[0].escape = Some("fail".into());
        let f = w.to_format(&maps());
        assert_eq!(f.mission_rules.escape, fmt::Escape::Normal);
        assert_eq!(
            f.mission("rex-run").unwrap().1.escape,
            Some(fmt::Escape::Fail)
        );
        assert_eq!(f.mission("first").unwrap().1.escape, None);
        let again = c2_formats::world::World::parse(f.to_text().as_bytes());
        assert_eq!(again.mission_rules, f.mission_rules);
        assert_eq!(
            again.mission("rex-run").unwrap().1.escape,
            Some(fmt::Escape::Fail)
        );
    }

    #[test]
    fn rules_and_tiers_reach_the_file() {
        let mut w = section();
        w.missions[0].hard = true;
        w.missions[0].trophies = true;
        w.mission_rules = toml::from_str(
            "hard_open = true\nhard_cost = 350\ntrophies = false\ndone_color = \"#00ff80\"\nfailed_color = \"nope\"",
        )
        .unwrap();
        let f = w.to_format(&maps());
        let m = f.mission("rex-run").unwrap().1;
        assert!(m.hard && m.trophies);
        assert!(!f.mission("first").unwrap().1.hard);
        let r = &f.mission_rules;
        assert!(r.hard_open && r.hard_after_easy && !r.trophies);
        assert_eq!((r.hard_cost, r.easy_cost), (350, 0));
        assert_eq!(r.done_color, 0x00ff80);
        assert_eq!(r.failed_color, fmt::MissionRules::default().failed_color);
        let again = c2_formats::world::World::parse(f.to_text().as_bytes());
        assert_eq!(again.mission_rules, f.mission_rules);
    }

    #[test]
    fn missions_are_written_with_what_the_game_can_use() {
        let f = section().to_format(&maps());
        let a = f.area("area2").expect("area2");
        let ids: Vec<&str> = a.missions.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["rex-run", "first"]);
        let m = &a.missions[0];
        assert_eq!((m.title.as_str(), m.time), ("Rex run", 2));
        // Entries of another area and unknown ids are dropped; ids take the
        // point's spelling.
        assert_eq!(m.entries, ["beach"]);
        assert_eq!(m.animals, ["Tyrannosaurus Rex", "Velociraptor"]);
        assert_eq!(m.kills.len(), 2);
        assert_eq!(m.kills[1].count, fmt::KILL_RANGE.1);
        assert_eq!(m.time_limit, fmt::LIMIT_RANGE.0);
        // Itself and the mission that was left out are not requirements.
        assert_eq!(m.requires, ["first"]);
        assert_eq!(a.missions[1].time, fmt::DEFAULT_TIME);
        let again = world_fmt::World::parse(f.to_text().as_bytes());
        assert_eq!(again, f);
    }

    #[test]
    fn missions_alone_make_the_section_active_and_survive_toml() {
        let w = section();
        let text = toml::to_string(&w).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(toml::from_str::<World>(&text).ok(), Some(w));
        let only = World {
            enabled: true,
            missions: vec![Mission::default()],
            ..World::default()
        };
        assert!(only.is_active());
    }

    fn keys(w: &World, names: Option<&Names>) -> Vec<String> {
        let mut out = Vec::new();
        check(w, names, &mut |k, _| out.push(k));
        out
    }

    #[test]
    fn faults_are_reported_by_key() {
        let names = Names {
            areas: vec!["Vengar".into(), "Ravan".into()],
            animals: vec!["Tyrannosaurus Rex".into(), "Velociraptor".into()],
            weapons: vec!["Pistol".into()],
            ..Names::default()
        };
        let mut w = section();
        w.missions[0].time = "dusk".into();
        w.missions[0].equipment.push("Jetpack".into());
        w.missions[0].kills.push(Kill {
            name: "Moa".into(),
            count: 1,
        });
        let k = keys(&w, Some(&names));
        const AT: &str = "settings.world.missions";
        for want in [
            "[0].time",
            "[0].entries[1]",
            "[0].entries[2]",
            "[0].weapons[0]",
            "[0].equipment[1]",
            "[0].time_limit",
            "[0].requires[1]",
            "[0].kills[1].count",
            "[0].kills[2].count",
            "[0].kills[3].name",
            "[1].animals",
            "[1].kills",
            "[2].area",
            "[3].exits",
        ] {
            assert!(k.contains(&format!("{AT}{want}")), "{want}: {k:?}");
        }
        assert!(!k.contains(&format!("{AT}[0].entries[0]")), "{k:?}");
        assert!(!k.contains(&"settings.world.enabled".to_string()));
        w.enabled = false;
        assert!(keys(&w, None).contains(&"settings.world.enabled".to_string()));
    }

    fn with_maps(f: crate::mission_map::AreaFacts) -> Names {
        Names {
            areas: vec!["Ravan".into(), "Vengar".into()],
            animals: vec!["Tyrannosaurus Rex".into(), "Velociraptor".into()],
            weapons: vec!["Shotgun".into(), "Pistol".into()],
            maps: vec![f],
            ..Names::default()
        }
    }

    #[test]
    fn an_entry_or_exit_on_water_is_warned_and_dry_ground_is_not() {
        let mut terrain = crate::mission_map::Terrain::flat(10);
        terrain.set_wet(300, 400);
        let n = with_maps(crate::mission_map::AreaFacts {
            area: "Ravan".into(),
            terrain: Some(terrain),
            spawning: None,
        });
        let w = section();
        let k = keys(&w, Some(&n));
        // "pad" (300, 400) is wet; "beach" (100, 200) is dry.
        assert!(
            k.contains(&"settings.world.missions[0].exits[0]".to_string()),
            "{k:?}"
        );
        assert!(
            !k.contains(&"settings.world.missions[0].entries[0]".to_string()),
            "{k:?}"
        );
        let off = keys(&w, None);
        assert!(
            !off.contains(&"settings.world.missions[0].exits[0]".to_string()),
            "no map: not checked"
        );
    }

    #[test]
    fn a_kill_of_a_species_the_area_never_spawns_is_warned() {
        let n = with_maps(crate::mission_map::AreaFacts {
            area: "Ravan".into(),
            terrain: None,
            spawning: Some(vec!["velociraptor".into()]),
        });
        let mut w = section();
        w.missions[0].kills = vec![
            Kill {
                name: "Tyrannosaurus Rex".into(),
                count: 1,
            },
            Kill {
                name: "velociraptor".into(),
                count: 2,
            },
        ];
        let k = keys(&w, Some(&n));
        assert!(
            k.contains(&"settings.world.missions[0].kills[0].name".to_string()),
            "{k:?}"
        );
        assert!(
            !k.contains(&"settings.world.missions[0].kills[1].name".to_string()),
            "{k:?}"
        );
    }

    #[test]
    fn requirement_cycles_and_the_gap_rule_are_reported() {
        let mut w = section();
        w.missions.truncate(2);
        w.missions[0].requires = vec!["first".into()];
        w.missions[1].requires = vec!["rex-run".into()];
        let k = keys(&w, None);
        const AT: &str = "settings.world.missions";
        assert!(k.contains(&format!("{AT}[0].requires")), "{k:?}");
        assert!(k.contains(&format!("{AT}[1].requires")), "{k:?}");
        assert!(k.contains(&AT.to_string()), "{k:?}");
        w.missions[1].requires.clear();
        let k = keys(&w, None);
        assert!(!k.contains(&format!("{AT}[0].requires")) && !k.contains(&AT.to_string()));
        // beach to pad is about 283 cells: under half the map's side.
        assert!(!k.contains(&format!("{AT}[0].exits")));
        w.min_extraction_gap = Some(0.5);
        assert!(keys(&w, None).contains(&format!("{AT}[0].exits")));
    }
}
