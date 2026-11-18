//! The Field Guide's tallies in the hunter's record: every hunt deployed
//! (its map, whether the hunter died and to what, the animals picked and
//! the weapons brought), and the rounds each weapon fired and how many hit
//! an animal. The record's other lines are `record.rs`.
//!
//! Lines: `deploy<TAB>map<TAB>date<TAB>died<TAB>killer<TAB>animals<TAB>
//! weapons[<TAB>killer's skin]` (died `1` or `0`; killer the species' name,
//! empty for none, and its skin variant's member id, empty for none;
//! animals and weapons by name, `|` between them) and
//! `shots<TAB>weapon<TAB>fired<TAB>hits` (one a weapon fired, per hunt).

#[cfg(not(feature = "std"))]
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

use super::{clean, same, Record};

/// A hunt deployed: left alive or not, by the map's file stem.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Deploy {
    pub map: String,
    /// As [`super::Kill::date`].
    pub date: i32,
    /// The hunter died on it.
    pub died: bool,
    /// The species that killed the hunter (empty: none, or not an animal),
    /// and its skin variant's member id (empty: none).
    pub killer: String,
    pub killer_skin: String,
    /// The animals picked for it and the weapons brought, by name.
    pub animals: Vec<String>,
    pub weapons: Vec<String>,
}

/// One weapon's rounds in one hunt: fired, and those that hit an animal.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Shots {
    pub weapon: String,
    pub fired: u32,
    pub hits: u32,
}

/// A list's names, `|` between them (none in a name).
fn join(names: &[String]) -> String {
    names
        .iter()
        .map(|n| clean(n).replace('|', "/"))
        .collect::<Vec<_>>()
        .join("|")
}

fn split(s: &str) -> Vec<String> {
    s.split('|')
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .collect()
}

/// Reads a tally line's fields into `r` (other lines are skipped).
pub(super) fn parse(r: &mut Record, f: &[&str]) {
    match f {
        ["deploy", map, date, died, killer, animals, weapons, rest @ ..]
            if !map.trim().is_empty() && rest.len() <= 1 =>
        {
            r.deploys.push(Deploy {
                map: map.to_string(),
                date: date.parse().unwrap_or(0),
                died: died.trim() == "1",
                killer: killer.trim().to_string(),
                killer_skin: rest
                    .first()
                    .map_or_else(String::new, |s| s.trim().to_string()),
                animals: split(animals),
                weapons: split(weapons),
            })
        }
        ["shots", weapon, fired, hits] if !weapon.trim().is_empty() => {
            let fired = fired.parse().unwrap_or(0);
            r.shots.push(Shots {
                weapon: weapon.to_string(),
                fired,
                // Never more hits than rounds (a hand-edited record).
                hits: hits.parse::<u32>().unwrap_or(0).min(fired),
            })
        }
        _ => {}
    }
}

/// The tally lines of `r`, onto `s`.
pub(super) fn write(r: &Record, s: &mut String) {
    for d in &r.deploys {
        s.push_str(&format!(
            "deploy\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            clean(&d.map),
            d.date,
            u8::from(d.died),
            clean(&d.killer),
            join(&d.animals),
            join(&d.weapons),
            clean(&d.killer_skin)
        ));
    }
    for t in &r.shots {
        s.push_str(&format!(
            "shots\t{}\t{}\t{}\n",
            clean(&t.weapon),
            t.fired,
            t.hits
        ));
    }
}

impl Record {
    /// Hunts deployed on the map with file stem `map`.
    pub fn deploys_on(&self, map: &str) -> usize {
        self.deploys.iter().filter(|d| same(&d.map, map)).count()
    }

    /// Hunts on the map with file stem `map` the hunter died on.
    pub fn deaths_on(&self, map: &str) -> usize {
        self.deploys
            .iter()
            .filter(|d| d.died && same(&d.map, map))
            .count()
    }

    /// Hunts the animal called `animal` was picked for.
    pub fn selected(&self, animal: &str) -> usize {
        self.deploys
            .iter()
            .filter(|d| d.animals.iter().any(|a| same(a, animal)))
            .count()
    }

    /// Times the species called `animal` killed the hunter.
    pub fn killed_by(&self, animal: &str) -> usize {
        self.killed_by_skin(animal, None)
    }

    /// Times the species called `animal`, and given `skin` that skin,
    /// killed the hunter.
    pub fn killed_by_skin(&self, animal: &str, skin: Option<&str>) -> usize {
        self.deploys
            .iter()
            .filter(|d| d.died && !d.killer.is_empty() && same(&d.killer, animal))
            .filter(|d| skin.is_none_or(|s| same(&d.killer_skin, s)))
            .count()
    }

    /// Hunts the weapon called `weapon` was brought on.
    pub fn brought(&self, weapon: &str) -> usize {
        self.deploys
            .iter()
            .filter(|d| d.weapons.iter().any(|w| same(w, weapon)))
            .count()
    }

    /// The rounds the weapon called `weapon` fired, and those that hit an
    /// animal, over every hunt.
    pub fn shots_with(&self, weapon: &str) -> (u32, u32) {
        self.shots
            .iter()
            .filter(|t| same(&t.weapon, weapon))
            .fold((0, 0), |(f, h), t| {
                (f.saturating_add(t.fired), h.saturating_add(t.hits))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Kill, Mode};
    use super::*;
    #[cfg(not(feature = "std"))]
    use alloc::vec;

    fn deploy(map: &str, died: bool, killer: &str) -> Deploy {
        Deploy {
            map: map.into(),
            date: 3,
            died,
            killer: killer.into(),
            killer_skin: String::new(),
            animals: vec!["T-Rex".into(), "Raptor|Alpha".into()],
            weapons: vec!["Rifle".into()],
        }
    }

    #[test]
    fn deploys_and_shots_round_trip_and_sum_up() {
        let r = Record {
            deploys: vec![
                deploy("AREA1", false, ""),
                deploy("area1", true, "T-Rex"),
                deploy("AREA2", true, ""),
            ],
            shots: vec![
                Shots {
                    weapon: "Rifle".into(),
                    fired: 10,
                    hits: 4,
                },
                Shots {
                    weapon: "rifle ".into(),
                    fired: 5,
                    hits: 5,
                },
            ],
            ..Record::default()
        };
        let back = Record::parse(&r.write());
        assert_eq!(back.deploys.len(), 3);
        assert_eq!(back.deploys[0].animals, ["T-Rex", "Raptor/Alpha"]);
        assert_eq!((back.deploys_on("AREA1"), back.deaths_on("AREA1")), (2, 1));
        assert_eq!((back.deploys_on("AREA2"), back.deaths_on("AREA2")), (1, 1));
        assert_eq!(back.selected("t-rex"), 3);
        assert_eq!(
            back.killed_by("T-REX"),
            1,
            "a death to no animal counts none"
        );
        assert_eq!(back.killed_by(""), 0);
        assert_eq!(back.brought("RIFLE"), 3);
        assert_eq!(back.shots_with("Rifle"), (15, 9));
        assert_eq!(back.shots_with("Pistol"), (0, 0));
    }

    #[test]
    fn odd_tally_lines_are_skipped_or_bounded() {
        let r = Record::parse(
            "deploy\t\t1\t0\t\t\t\n\
             deploy\tAREA1\t1\t0\n\
             shots\tRifle\t3\t9\n\
             shots\t\t3\t1\n\
             deploy\tAREA4\tx\t1\t\t\t\n",
        );
        assert_eq!(r.deploys.len(), 1, "blank map and short lines skipped");
        assert!(r.deploys[0].died && r.deploys[0].animals.is_empty());
        assert_eq!(r.shots_with("rifle"), (3, 3), "hits never pass rounds");
        assert_eq!(r.shots.len(), 1);
    }

    #[test]
    fn kills_keep_tranq_and_map_and_count_per_map() {
        let k = |map: &str, area: &str, tranq, mode| Kill {
            mode,
            animal: "Raptor".into(),
            area: area.into(),
            map: map.into(),
            tranq,
            ..Kill::default()
        };
        let r = Record {
            kills: vec![
                k("AREA1", "Fort Ciskin", true, Mode::Hunt),
                k("AREA1", "Fort Ciskin", false, Mode::Hunt),
                k("AREA1", "Fort Ciskin", false, Mode::Survival),
                // Recorded before maps were kept: by the area's name.
                k("", "fort ciskin", false, Mode::Hunt),
                k("AREA2", "Fort Ciskin", false, Mode::Hunt),
            ],
            ..Record::default()
        };
        let back = Record::parse(&r.write());
        assert_eq!(back, r);
        assert_eq!(back.kills_on("area1", "Fort Ciskin"), 3);
        assert_eq!(back.kills_on("AREA1", ""), 2, "no name: old kills unknown");
        assert_eq!(back.tranquilized("RAPTOR"), 1);
        // A line from before tranq and map were kept.
        let old = Record::parse("kill\thunt\tRaptor\t5\t1\tW\tX\t1\t1.000\n");
        assert!(!old.kills[0].tranq && old.kills[0].map.is_empty());
    }
}
