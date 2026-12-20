//! Missions in `HUNTDAT/_WORLD.TXT` ([`crate::world`]): fixed challenges on
//! an area (not in the original game). A mission pre-sets the time of day,
//! the animals, the weapons and the equipment, names the player starts the
//! hunter may enter by and the extraction points he may leave by, and asks
//! for kills before he leaves.
//!
//! A `mission <id>` line inside an area starts a mission; the lines after
//! it are its own until the next entry. Names are the rest of the line, as
//! the menus name them (case ignored).
//!
//! ```text
//! area area1
//! spawn beach 100 200
//! extraction pad 300 400
//! mission rex-run
//! title Rex run
//! time night               ; dawn, day (default) or night
//! entry beach              ; a spawn id of this area
//! exit pad                 ; an extraction id of this area
//! animal Tyrannosaurus Rex
//! weapon Shotgun
//! equipment Radar
//! kill 1 Tyrannosaurus Rex ; count, then the animal
//! kill 3                   ; no name: any of the mission's animals
//! limit 600                ; seconds; absent: no time limit
//! requires first-steps     ; a mission to complete first
//! ```

#[cfg(not(feature = "std"))]
use alloc::{format, string::String, vec::Vec};

use crate::rules::TIMES;
use crate::world::valid_id;

/// Accepted kills per requirement.
pub const KILL_RANGE: (u32, u32) = (1, 99);
/// Accepted time limit, seconds.
pub const LIMIT_RANGE: (u32, u32) = (30, 86_400);
/// The time of day when a mission names none: day.
pub const DEFAULT_TIME: u8 = 1;

/// A kill requirement.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kill {
    /// The animal; empty: any of the mission's animals.
    pub name: String,
    pub count: u32,
}

/// What leaving a mission before it is done counts as.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Escape {
    /// A failed try (the default).
    #[default]
    Fail,
    /// The way out of an ordinary hunt, at any point: not a failed try, and
    /// nothing is kept or spent.
    Normal,
}

impl Escape {
    /// `fail` or `normal`, in any case.
    pub fn parse(v: &str) -> Option<Self> {
        match v.trim().to_ascii_lowercase().as_str() {
            "fail" => Some(Self::Fail),
            "normal" => Some(Self::Normal),
            _ => None,
        }
    }

    /// The word the file and the recipe use.
    pub fn word(self) -> &'static str {
        match self {
            Self::Fail => "fail",
            Self::Normal => "normal",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mission {
    pub id: String,
    /// The name shown; empty: the id.
    pub title: String,
    /// Index into [`TIMES`].
    pub time: u8,
    /// Ids of the area's player starts the hunt may begin at.
    pub entries: Vec<String>,
    /// Ids of the area's extraction points the hunter may leave by.
    pub exits: Vec<String>,
    pub animals: Vec<String>,
    pub weapons: Vec<String>,
    pub equipment: Vec<String>,
    pub kills: Vec<Kill>,
    /// Seconds; 0: no limit.
    pub time_limit: u32,
    /// Missions to complete before this one is offered.
    pub requires: Vec<String>,
    /// A hard mission (the `tier hard` line); false: easy.
    pub hard: bool,
    /// Kills count as trophies (the `trophies on` line); false: none do.
    pub trophies: bool,
    /// What leaving early counts as (the `escape` line); none: the
    /// recipe's [`MissionRules::escape`].
    pub escape: Option<Escape>,
}

impl Default for Mission {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            time: DEFAULT_TIME,
            entries: Vec::new(),
            exits: Vec::new(),
            animals: Vec::new(),
            weapons: Vec::new(),
            equipment: Vec::new(),
            kills: Vec::new(),
            time_limit: 0,
            requires: Vec::new(),
            hard: false,
            trophies: false,
            escape: None,
        }
    }
}

/// The recipe-wide rules on missions (`mission_rule <key> <value>` lines,
/// outside any area); the defaults apply when a line is absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionRules {
    /// Hard missions stay locked until every easy mission is completed.
    pub hard_after_easy: bool,
    /// Hard missions can be played from the start (overrides the above).
    pub hard_open: bool,
    /// Every mission is free.
    pub free_all: bool,
    /// Every hard mission is free.
    pub free_hard: bool,
    /// Flat price of an easy mission, points.
    pub easy_cost: u32,
    /// Flat price of a hard mission, points, before its gear.
    pub hard_cost: u32,
    /// Mission kills may count as trophies; false overrides every
    /// mission's own flag.
    pub trophies: bool,
    /// What leaving a mission early counts as, unless the mission says.
    pub escape: Escape,
    /// Completed bar colour, `0xRRGGBB`.
    pub done_color: u32,
    /// Tried-and-failed glow colour, `0xRRGGBB`.
    pub failed_color: u32,
}

/// Default bar and glow colours: green and red.
pub const DONE_COLOR: u32 = 0x33cc55;
pub const FAILED_COLOR: u32 = 0xdd3333;

/// Accepted flat mission price, points.
pub const COST_MAX: u32 = 100_000;
/// The flat price of an easy mission.
pub const EASY_COST: u32 = 0;
/// The flat price of a hard mission.
pub const HARD_COST: u32 = 200;

impl Default for MissionRules {
    fn default() -> Self {
        Self {
            hard_after_easy: true,
            hard_open: false,
            free_all: false,
            free_hard: false,
            easy_cost: EASY_COST,
            hard_cost: HARD_COST,
            trophies: true,
            escape: Escape::Fail,
            done_color: DONE_COLOR,
            failed_color: FAILED_COLOR,
        }
    }
}

fn flag(v: &str) -> Option<bool> {
    match v.to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" | "1" => Some(true),
        "off" | "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

fn color(v: &str) -> Option<u32> {
    let h = v.strip_prefix('#')?;
    (h.len() == 6)
        .then(|| u32::from_str_radix(h, 16).ok())
        .flatten()
}

impl MissionRules {
    /// Reads `<key> <value>` of a `mission_rule` line; bad values keep the
    /// current setting.
    pub(crate) fn line(&mut self, rest: &str) {
        let (key, v) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let v = v.trim();
        let cost = |v: &str| v.parse::<u32>().ok().map(|c| c.min(COST_MAX));
        match key.to_ascii_lowercase().as_str() {
            "hard_after_easy" => self.hard_after_easy = flag(v).unwrap_or(self.hard_after_easy),
            "hard_open" => self.hard_open = flag(v).unwrap_or(self.hard_open),
            "free_all" => self.free_all = flag(v).unwrap_or(self.free_all),
            "free_hard" => self.free_hard = flag(v).unwrap_or(self.free_hard),
            "easy_cost" => self.easy_cost = cost(v).unwrap_or(self.easy_cost),
            "hard_cost" => self.hard_cost = cost(v).unwrap_or(self.hard_cost),
            "trophies" => self.trophies = flag(v).unwrap_or(self.trophies),
            "escape" => self.escape = Escape::parse(v).unwrap_or(self.escape),
            "done_color" => self.done_color = color(v).unwrap_or(self.done_color),
            "failed_color" => self.failed_color = color(v).unwrap_or(self.failed_color),
            _ => {}
        }
    }

    /// The lines that differ from the defaults.
    pub(crate) fn write(&self, s: &mut String) {
        let d = Self::default();
        let on = |b: bool| if b { "on" } else { "off" };
        for (key, v, dv) in [
            ("hard_after_easy", self.hard_after_easy, d.hard_after_easy),
            ("hard_open", self.hard_open, d.hard_open),
            ("free_all", self.free_all, d.free_all),
            ("free_hard", self.free_hard, d.free_hard),
            ("trophies", self.trophies, d.trophies),
        ] {
            if v != dv {
                s.push_str(&format!("mission_rule {key} {}\n", on(v)));
            }
        }
        if self.escape != d.escape {
            s.push_str(&format!("mission_rule escape {}\n", self.escape.word()));
        }
        for (key, v, dv) in [
            ("easy_cost", self.easy_cost, d.easy_cost),
            ("hard_cost", self.hard_cost, d.hard_cost),
        ] {
            if v != dv {
                s.push_str(&format!("mission_rule {key} {v}\n"));
            }
        }
        for (key, v, dv) in [
            ("done_color", self.done_color, d.done_color),
            ("failed_color", self.failed_color, d.failed_color),
        ] {
            if v != dv {
                s.push_str(&format!("mission_rule {key} #{v:06x}\n"));
            }
        }
    }
}

fn push_id(list: &mut Vec<String>, id: &str) {
    if valid_id(id) && !list.iter().any(|x| x.eq_ignore_ascii_case(id)) {
        list.push(id.into());
    }
}

impl Mission {
    pub fn new(id: &str) -> Self {
        Self {
            id: id.into(),
            ..Self::default()
        }
    }

    /// The name to show.
    pub fn label(&self) -> &str {
        if self.title.is_empty() {
            &self.id
        } else {
            &self.title
        }
    }

    /// The kills asked of animal `name` alone (requirements for any animal
    /// not counted).
    pub fn kills_of(&self, name: &str) -> u32 {
        self.kills
            .iter()
            .filter(|k| k.name.trim().eq_ignore_ascii_case(name.trim()))
            .map(|k| k.count)
            .sum()
    }

    /// Reads one of the mission's own lines. False: `key` is not one (bad
    /// values of a known key are skipped, and still true).
    pub(crate) fn line(&mut self, key: &str, rest: &str) -> bool {
        match key {
            "title" => self.title = rest.into(),
            "time" => {
                if let Some(t) = TIMES.iter().position(|t| t.eq_ignore_ascii_case(rest)) {
                    self.time = t as u8;
                }
            }
            "entry" => push_id(&mut self.entries, rest),
            "exit" => push_id(&mut self.exits, rest),
            "requires" => push_id(&mut self.requires, rest),
            "tier" => self.hard = rest.eq_ignore_ascii_case("hard"),
            "trophies" => self.trophies = flag(rest).unwrap_or(false),
            "escape" => self.escape = Some(Escape::parse(rest).unwrap_or_default()),
            "animal" if !rest.is_empty() => self.animals.push(rest.into()),
            "weapon" if !rest.is_empty() => self.weapons.push(rest.into()),
            "equipment" if !rest.is_empty() => self.equipment.push(rest.into()),
            "animal" | "weapon" | "equipment" => {}
            "kill" => {
                let (count, name) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
                if let Some(n) = count.parse::<u32>().ok().filter(|n| *n > 0) {
                    self.kills.push(Kill {
                        name: name.trim().into(),
                        count: n.clamp(KILL_RANGE.0, KILL_RANGE.1),
                    });
                }
            }
            "limit" => {
                if let Some(s) = rest.parse::<u32>().ok().filter(|s| *s > 0) {
                    self.time_limit = s.clamp(LIMIT_RANGE.0, LIMIT_RANGE.1);
                }
            }
            _ => return false,
        }
        true
    }

    /// The mission's lines.
    pub(crate) fn write(&self, s: &mut String) {
        s.push_str(&format!("mission {}\n", self.id));
        if !self.title.is_empty() {
            s.push_str(&format!("title {}\n", self.title));
        }
        if let Some(t) = TIMES.get(usize::from(self.time)) {
            if self.time != DEFAULT_TIME {
                s.push_str(&format!("time {t}\n"));
            }
        }
        for (key, list) in [
            ("entry", &self.entries),
            ("exit", &self.exits),
            ("animal", &self.animals),
            ("weapon", &self.weapons),
            ("equipment", &self.equipment),
        ] {
            for n in list {
                s.push_str(&format!("{key} {n}\n"));
            }
        }
        for k in &self.kills {
            s.push_str(format!("kill {} {}", k.count, k.name).trim_end());
            s.push('\n');
        }
        if self.time_limit > 0 {
            s.push_str(&format!("limit {}\n", self.time_limit));
        }
        for r in &self.requires {
            s.push_str(&format!("requires {r}\n"));
        }
        if self.hard {
            s.push_str("tier hard\n");
        }
        if self.trophies {
            s.push_str("trophies on\n");
        }
        if let Some(e) = self.escape {
            s.push_str(&format!("escape {}\n", e.word()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::World;
    use alloc::vec;

    fn sample() -> Mission {
        Mission {
            id: "rex-run".into(),
            title: "Rex run".into(),
            time: 2,
            entries: vec!["beach".into(), "cove".into()],
            exits: vec!["pad".into()],
            animals: vec!["Tyrannosaurus Rex".into(), "Velociraptor".into()],
            weapons: vec!["Shotgun".into()],
            equipment: vec!["Radar".into()],
            kills: vec![
                Kill {
                    name: "Tyrannosaurus Rex".into(),
                    count: 1,
                },
                Kill {
                    name: String::new(),
                    count: 3,
                },
            ],
            time_limit: 600,
            requires: vec!["first".into()],
            hard: true,
            trophies: true,
            escape: Some(Escape::Normal),
        }
    }

    #[test]
    fn missions_round_trip_inside_their_area() {
        let mut w = World::default();
        w.area_mut("area1").missions.push(sample());
        w.area_mut("area1").missions.push(Mission::new("first"));
        w.area_mut("area2").missions.push(Mission::new("other"));
        let text = w.to_text();
        assert_eq!(World::parse(text.as_bytes()), w);
        assert_eq!(w.mission("REX-RUN").map(|(m, _)| m), Some("area1"));
        assert_eq!(sample().kills_of("tyrannosaurus rex"), 1);
        assert_eq!(Mission::new("x").label(), "x");
    }

    #[test]
    fn rules_round_trip_and_defaults_write_nothing() {
        let mut w = World::default();
        w.area_mut("area1").missions.push(sample());
        assert!(!w.to_text().contains("mission_rule"));
        w.mission_rules.hard_open = true;
        w.mission_rules.hard_cost = 350;
        w.mission_rules.trophies = false;
        w.mission_rules.hard_after_easy = false;
        let back = World::parse(w.to_text().as_bytes());
        assert_eq!(back.mission_rules, w.mission_rules);
        let m = back.mission("rex-run").unwrap().1;
        assert!(m.hard && m.trophies);
        let r = World::parse(b"mission_rule hard_cost lots\nmission_rule easy_cost 9999999\n");
        assert_eq!(r.mission_rules.hard_cost, HARD_COST);
        assert_eq!(r.mission_rules.easy_cost, COST_MAX);
    }

    #[test]
    fn escape_key_round_trips_in_world_txt() {
        let mut w = World::default();
        w.area_mut("area1").missions.push(sample());
        let mut other = Mission::new("other");
        other.escape = Some(Escape::Fail);
        w.area_mut("area1").missions.push(other);
        w.area_mut("area1").missions.push(Mission::new("plain"));
        assert!(!w.to_text().contains("mission_rule escape"));
        w.mission_rules.escape = Escape::Normal;
        let text = w.to_text();
        assert!(text.contains("mission_rule escape normal\n"));
        let back = World::parse(text.as_bytes());
        assert_eq!(back, w);
        assert_eq!(
            back.mission("rex-run").unwrap().1.escape,
            Some(Escape::Normal)
        );
        assert_eq!(back.mission("other").unwrap().1.escape, Some(Escape::Fail));
        assert_eq!(back.mission("plain").unwrap().1.escape, None);
    }

    #[test]
    fn an_unknown_escape_value_falls_back_to_fail() {
        let w = World::parse(b"mission_rule escape sometimes\n");
        assert_eq!(w.mission_rules.escape, Escape::Fail);
        let w = World::parse(b"area area1\nmission a\nescape nope\n");
        assert_eq!(w.areas[0].missions[0].escape, Some(Escape::Fail));
    }

    #[test]
    fn bad_lines_are_skipped_and_values_clamped() {
        let text = "mission early\n\
                    area area1\n\
                    mission a\n\
                    time dusk\n\
                    kill 0 Moa\n\
                    kill 500 Moa\n\
                    kill many Moa\n\
                    limit 5\n\
                    entry two words\n\
                    entry beach\n\
                    entry BEACH\n\
                    future thing\n\
                    exit pad\n\
                    mission a\n\
                    title Second of the name\n\
                    mission not an id\n\
                    title Lost\n\
                    spawn beach 1 2\n\
                    title After a point\n";
        let w = World::parse(text.as_bytes());
        let a = &w.areas[0];
        assert_eq!(a.missions.len(), 1, "{:?}", a.missions);
        let m = &a.missions[0];
        // A repeated or unusable `mission` line takes its own lines with it.
        assert_eq!(m.title, "");
        assert_eq!(m.time, DEFAULT_TIME);
        assert_eq!(
            m.kills,
            vec![Kill {
                name: "Moa".into(),
                count: KILL_RANGE.1
            }]
        );
        assert_eq!(m.time_limit, LIMIT_RANGE.0);
        assert_eq!(m.entries, vec![String::from("beach")]);
        // An unknown line does not end the mission.
        assert_eq!(m.exits, vec![String::from("pad")]);
        assert_eq!(a.spawns.len(), 1);
    }
}
