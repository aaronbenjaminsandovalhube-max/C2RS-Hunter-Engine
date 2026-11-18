//! What the hunter found, for the DHC OS Field Guide: the animals identified
//! through the binoculars, whether a species is found at all (killed, a
//! killer of the hunter, or identified), and each skin variant's figures.
//! The record's other lines are `record.rs` and `tally.rs`.
//!
//! Lines: `scan<TAB>animal<TAB>skin<TAB>map<TAB>date`, one per species and
//! skin a hunt identified (animal by its menu owner's name for a skin
//! variant, as kills are; skin the member id, empty for none; map the
//! map's file stem).

#[cfg(not(feature = "std"))]
use alloc::{
    format,
    string::{String, ToString},
};

use super::{clean, same, Kill, Record};

/// An animal identified through the binoculars in one hunt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Scan {
    pub animal: String,
    /// The skin variant's member id (empty: none).
    pub skin: String,
    /// The map's file stem.
    pub map: String,
    /// As [`Kill::date`].
    pub date: i32,
}

/// One species' (or one of its skins') figures in the record.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SkinFigures<'a> {
    /// Kills, tranquilized animals among them.
    pub kills: usize,
    pub tranq: usize,
    /// Times it killed the hunter.
    pub killed_by: usize,
    /// Hunts it was identified in through the binoculars.
    pub scans: usize,
    /// The highest-scoring kill, and the biggest whose size was kept.
    pub best: Option<&'a Kill>,
    pub biggest: Option<&'a Kill>,
}

impl SkinFigures<'_> {
    /// Whether the hunter found it: killed it, was killed by it, or
    /// identified it.
    pub fn found(&self) -> bool {
        self.kills + self.killed_by + self.scans > 0
    }
}

/// Reads a `scan` line's fields into `r` (other lines are skipped).
pub(super) fn parse(r: &mut Record, f: &[&str]) {
    if let ["scan", animal, skin, map, date] = f {
        if !animal.trim().is_empty() {
            r.scans.push(Scan {
                animal: animal.trim().to_string(),
                skin: skin.trim().to_string(),
                map: map.to_string(),
                date: date.parse().unwrap_or(0),
            });
        }
    }
}

/// The `scan` lines of `r`, onto `s`.
pub(super) fn write(r: &Record, s: &mut String) {
    for c in &r.scans {
        s.push_str(&format!(
            "scan\t{}\t{}\t{}\t{}\n",
            clean(&c.animal),
            clean(&c.skin),
            clean(&c.map),
            c.date
        ));
    }
}

impl Record {
    /// Hunts in which the species called `animal` (and given `skin`, that
    /// skin) was identified through the binoculars.
    pub fn scans_of(&self, animal: &str, skin: Option<&str>) -> usize {
        self.scans
            .iter()
            .filter(|c| same(&c.animal, animal))
            .filter(|c| skin.is_none_or(|s| same(&c.skin, s)))
            .count()
    }

    /// The figures of the species called `animal` and, given `skin`, of
    /// that skin alone.
    pub fn figures(&self, animal: &str, skin: Option<&str>) -> SkinFigures<'_> {
        let mut f = SkinFigures {
            killed_by: self.killed_by_skin(animal, skin),
            scans: self.scans_of(animal, skin),
            ..SkinFigures::default()
        };
        for k in self.kills.iter().filter(|k| k.is_of(animal, skin)) {
            f.kills += 1;
            f.tranq += usize::from(k.tranq);
            if k.score > 0 && f.best.is_none_or(|b| k.score > b.score) {
                f.best = Some(k);
            }
            if k.scale > 0.0 && f.biggest.is_none_or(|b| k.scale > b.scale) {
                f.biggest = Some(k);
            }
        }
        f
    }

    /// Whether the hunter found the species called `animal`: killed it,
    /// was killed by it, or identified it through the binoculars.
    pub fn found(&self, animal: &str) -> bool {
        self.figures(animal, None).found()
    }
}

#[cfg(test)]
mod tests {
    use super::super::Deploy;
    use super::*;
    #[cfg(not(feature = "std"))]
    use alloc::vec;

    fn kill(skin: &str, score: i32, scale: f32, tranq: bool) -> Kill {
        Kill {
            animal: "Rex".into(),
            skin: skin.into(),
            score,
            scale,
            tranq,
            ..Kill::default()
        }
    }

    #[test]
    fn scans_and_skins_round_trip_and_count_apart() {
        let r = Record {
            kills: vec![
                kill("classic", 10, 1.0, false),
                kill("striped", 30, 0.9, true),
                kill("striped", 20, 1.2, false),
            ],
            deploys: vec![Deploy {
                map: "AREA1".into(),
                died: true,
                killer: "Rex".into(),
                killer_skin: "striped".into(),
                ..Deploy::default()
            }],
            scans: vec![
                Scan {
                    animal: "Rex".into(),
                    skin: "albino".into(),
                    map: "AREA2".into(),
                    date: 4,
                },
                Scan {
                    animal: "Ghost\tCat".into(),
                    ..Scan::default()
                },
            ],
            ..Record::default()
        };
        let back = Record::parse(&r.write());
        assert_eq!(back.scans.len(), 2);
        assert_eq!(back.scans[1].animal, "Ghost Cat");
        assert_eq!(back.kills[1].skin, "striped");
        assert_eq!(back.deploys[0].killer_skin, "striped");
        let all = back.figures("rex", None);
        assert_eq!(
            (all.kills, all.tranq, all.killed_by, all.scans),
            (3, 1, 1, 1)
        );
        let s = back.figures("REX", Some("Striped"));
        assert_eq!((s.kills, s.tranq, s.killed_by, s.scans), (2, 1, 1, 0));
        assert_eq!(s.best.map(|k| k.score), Some(30));
        assert_eq!(s.biggest.map(|k| k.scale), Some(1.2));
        let albino = back.figures("Rex", Some("albino"));
        assert!(albino.found() && albino.kills == 0);
        assert!(!back.figures("Rex", Some("golden")).found());
        assert!(back.found("ghost cat") && !back.found("Raptor"));
    }

    #[test]
    fn older_lines_read_without_skins_and_odd_scans_are_skipped() {
        // A kill and a deploy written before skins were kept.
        let r = Record::parse(
            "kill\thunt\tRex\t5\t1\tW\tX\t1\t1.000\t0\tAREA1\n\
             deploy\tAREA1\t1\t1\tRex\t\t\n\
             scan\t\t\tAREA1\t1\n\
             scan\tRex\tclassic\tAREA1\n",
        );
        assert!(r.kills[0].skin.is_empty());
        assert!(r.deploys[0].killer_skin.is_empty());
        assert_eq!(r.killed_by("rex"), 1);
        assert!(r.scans.is_empty(), "blank animal and short lines skipped");
        // A kill without a skin is no skin's.
        assert_eq!(r.figures("Rex", Some("classic")).kills, 0);
        assert_eq!(r.figures("Rex", None).kills, 1);
    }
}
