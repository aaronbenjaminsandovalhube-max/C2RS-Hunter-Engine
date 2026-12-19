//! A hunter's record, beside the save (`trophy0N.rec`; the original's save
//! has no room for it): every kill, in hunts and in survival, the hunts
//! completed on each map, and the best survival wave. Statistics are worked
//! out from it: the longest shot, the highest-scoring kill, kills per mode,
//! per species the biggest and the best-scoring kill, and per map the hunts
//! (the DHC OS Field Guide's records, kept when the trophy is removed from
//! the room). The Field Guide's tallies (hunts deployed, deaths, rounds
//! fired) are `tally.rs`; the species and skins found (binocular scans,
//! per-skin figures) are `found.rs`.
//!
//! Plain text, a line each: `kill<TAB>mode<TAB>animal<TAB>score<TAB>range
//! <TAB>weapon<TAB>area<TAB>date[<TAB>scale[<TAB>tranq<TAB>map[<TAB>skin]]]`
//! (range in metres, date as the trophies keep it, scale as the animal's
//! `scale`, tranq `1` for a tranquilized animal, map the map's file stem,
//! skin the skin variant's member id; records written before they were
//! kept lack them), `hunt<TAB>map<TAB>date` (a hunt left alive, by the
//! map's file stem), `best_wave<TAB>n`, `best_score<TAB>n` (the best survival
//! score; absent while none), the tallies' `deploy` and `shots`
//! lines and `found.rs`'s `scan` lines. Unknown lines are skipped.

#[cfg(not(feature = "std"))]
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

/// Hunt or survival.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Hunt,
    Survival,
}

impl Mode {
    fn key(self) -> &'static str {
        match self {
            Mode::Hunt => "hunt",
            Mode::Survival => "survival",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Kill {
    pub mode: Mode,
    pub animal: String,
    pub score: i32,
    /// Metres (`TrophyItem::range`).
    pub range: f32,
    pub weapon: String,
    pub area: String,
    /// `(year << 20) + (month << 10) + day`.
    pub date: i32,
    /// The animal's size (`Character::scale`); 0: not recorded.
    pub scale: f32,
    /// Tranquilized, not killed (records from before it was kept: false).
    pub tranq: bool,
    /// The map's file stem (`AREA1`; empty: not recorded).
    pub map: String,
    /// A skin variant's member id (`striped`); empty: the species has no
    /// skin variants, or it was not recorded. A variant's kill is kept
    /// under its menu owner's name (`animal`) with its own skin.
    pub skin: String,
}

impl Kill {
    /// Whether this kill was of the species called `animal` (names
    /// compared without case or surrounding spaces).
    pub fn is(&self, animal: &str) -> bool {
        self.animal.trim().eq_ignore_ascii_case(animal.trim())
    }

    /// Whether this kill was of `animal` and, given `skin`, of that skin.
    pub fn is_of(&self, animal: &str, skin: Option<&str>) -> bool {
        self.is(animal) && skin.is_none_or(|s| same(&self.skin, s))
    }
}

/// A hunt completed: left alive, by the map's file stem (`AREA1`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HuntDone {
    pub map: String,
    /// As [`Kill::date`].
    pub date: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Record {
    pub kills: Vec<Kill>,
    pub hunts: Vec<HuntDone>,
    /// Every hunt deployed, and the rounds fired per weapon and hunt.
    pub deploys: Vec<Deploy>,
    pub shots: Vec<Shots>,
    /// The animals identified through the binoculars, one per species and
    /// skin per hunt.
    pub scans: Vec<Scan>,
    /// What the hunter has done on each mission.
    pub missions: crate::dhc::missions::State,
    pub best_wave: u32,
    /// The best survival score (0: none).
    pub best_score: i32,
}

/// Tabs and line breaks out of a name.
fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

/// Names compared without case or surrounding spaces.
fn same(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

impl Record {
    pub fn parse(text: &str) -> Self {
        let mut r = Record::default();
        for line in text.lines() {
            let f: Vec<&str> = line.split('\t').collect();
            match f.as_slice() {
                ["kill", mode, animal, score, range, weapon, area, date, rest @ ..]
                    if rest.len() <= 4 =>
                {
                    r.kills.push(Kill {
                        mode: if *mode == "survival" {
                            Mode::Survival
                        } else {
                            Mode::Hunt
                        },
                        animal: animal.to_string(),
                        score: score.parse().unwrap_or(0),
                        range: range.parse().unwrap_or(0.0),
                        weapon: weapon.to_string(),
                        area: area.to_string(),
                        date: date.parse().unwrap_or(0),
                        scale: rest
                            .first()
                            .and_then(|s| s.parse::<f32>().ok())
                            .filter(|s| s.is_finite() && *s > 0.0)
                            .unwrap_or(0.0),
                        tranq: rest.get(1).is_some_and(|t| t.trim() == "1"),
                        map: rest.get(2).map_or_else(String::new, |m| m.to_string()),
                        skin: rest
                            .get(3)
                            .map_or_else(String::new, |m| m.trim().to_string()),
                    })
                }
                ["hunt", map, date] if !map.trim().is_empty() => r.hunts.push(HuntDone {
                    map: map.to_string(),
                    date: date.parse().unwrap_or(0),
                }),
                ["best_wave", n] => r.best_wave = n.parse().unwrap_or(0),
                ["best_score", n] => r.best_score = n.parse().unwrap_or(0).max(0),
                f if r.missions.line(f) => {}
                f => {
                    tally::parse(&mut r, f);
                    found::parse(&mut r, f);
                }
            }
        }
        r
    }

    pub fn write(&self) -> String {
        let mut s = format!("best_wave\t{}\n", self.best_wave);
        if self.best_score > 0 {
            s.push_str(&format!("best_score\t{}\n", self.best_score));
        }
        for h in &self.hunts {
            s.push_str(&format!("hunt\t{}\t{}\n", clean(&h.map), h.date));
        }
        for k in &self.kills {
            s.push_str(&format!(
                "kill\t{}\t{}\t{}\t{:.1}\t{}\t{}\t{}\t{:.3}\t{}\t{}\t{}\n",
                k.mode.key(),
                clean(&k.animal),
                k.score,
                k.range,
                clean(&k.weapon),
                clean(&k.area),
                k.date,
                k.scale,
                u8::from(k.tranq),
                clean(&k.map),
                clean(&k.skin)
            ));
        }
        s.push_str(&self.missions.to_text());
        tally::write(self, &mut s);
        found::write(self, &mut s);
        s
    }

    /// The longest shot that killed.
    pub fn longest(&self) -> Option<&Kill> {
        self.kills.iter().max_by(|a, b| a.range.total_cmp(&b.range))
    }

    /// The highest-scoring kill.
    pub fn best(&self) -> Option<&Kill> {
        self.kills.iter().max_by_key(|k| k.score)
    }

    pub fn count(&self, mode: Mode) -> usize {
        self.kills.iter().filter(|k| k.mode == mode).count()
    }

    /// How many kills of the species called `animal` (names compared
    /// without case or surrounding spaces).
    pub fn count_of(&self, animal: &str) -> usize {
        self.kills.iter().filter(|k| k.is(animal)).count()
    }

    /// How many of [`count_of`](Self::count_of)'s were tranquilized.
    pub fn tranquilized(&self, animal: &str) -> usize {
        self.kills
            .iter()
            .filter(|k| k.tranq && k.is(animal))
            .count()
    }

    /// The biggest kill of `animal` whose size was recorded (the first of
    /// equals).
    pub fn biggest(&self, animal: &str) -> Option<&Kill> {
        self.kills
            .iter()
            .filter(|k| k.is(animal) && k.scale > 0.0)
            .fold(None, |best: Option<&Kill>, k| match best {
                Some(b) if b.scale >= k.scale => Some(b),
                _ => Some(k),
            })
    }

    /// The highest-scoring kill of `animal` (the first of equals); none
    /// when it never scored (survival kills score nothing).
    pub fn best_of(&self, animal: &str) -> Option<&Kill> {
        self.kills
            .iter()
            .filter(|k| k.is(animal) && k.score > 0)
            .fold(None, |best: Option<&Kill>, k| match best {
                Some(b) if b.score >= k.score => Some(b),
                _ => Some(k),
            })
    }

    /// Hunts completed on the map with file stem `map` (case ignored).
    pub fn hunts_on(&self, map: &str) -> usize {
        self.hunts.iter().filter(|h| same(&h.map, map)).count()
    }

    /// Kills made with the weapon called `weapon` (case ignored).
    pub fn kills_with<'a>(&'a self, weapon: &'a str) -> impl Iterator<Item = &'a Kill> + 'a {
        self.kills.iter().filter(move |k| same(&k.weapon, weapon))
    }

    /// Hunting kills (not survival) on the map with file stem `map`; a
    /// kill recorded before its map was kept counts by the area's name
    /// `title`, as the record kept it.
    pub fn kills_on(&self, map: &str, title: &str) -> usize {
        self.kills
            .iter()
            .filter(|k| k.mode == Mode::Hunt)
            .filter(|k| {
                if k.map.trim().is_empty() {
                    !title.trim().is_empty() && same(&k.area, title)
                } else {
                    same(&k.map, map)
                }
            })
            .count()
    }
}

mod found;
mod tally;

pub use found::{Scan, SkinFigures};
pub use tally::{Deploy, Shots};

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn round_trips_and_sums_up() {
        let k = |mode, animal: &str, score, range| Kill {
            mode,
            animal: animal.into(),
            score,
            range,
            weapon: "Rifle".into(),
            area: "Fort\tCiskin".into(),
            date: 7,
            ..Kill::default()
        };
        let r = Record {
            kills: vec![
                k(Mode::Hunt, "T-Rex", 25, 40.5),
                k(Mode::Survival, "Raptor", 6, 120.0),
                k(Mode::Hunt, "Stego", 3, 12.0),
            ],
            best_wave: 9,
            best_score: 4321,
            ..Record::default()
        };
        let back = Record::parse(&r.write());
        assert_eq!(back.best_wave, 9);
        assert_eq!(back.best_score, 4321);
        assert!(!Record::default().write().contains("best_score"));
        assert_eq!(back.kills.len(), 3);
        assert_eq!(back.kills[0].area, "Fort Ciskin");
        assert_eq!(back.longest().map(|k| k.animal.as_str()), Some("Raptor"));
        assert_eq!(back.best().map(|k| k.score), Some(25));
        assert_eq!((back.count(Mode::Hunt), back.count(Mode::Survival)), (2, 1));
        assert_eq!(Record::parse("junk\nbest_wave\tx\n"), Record::default());
    }

    #[test]
    fn per_species_records_keep_size_and_read_old_lines() {
        // A line written before the size was kept, and two with it.
        let text = "kill\thunt\tT-Rex\t25\t40.5\tRifle\tArea\t7\n\
                    kill\thunt\tt-rex \t31\t12.0\tRifle\tArea\t8\t1.150\n\
                    kill\tsurvival\tT-Rex\t0\t9.0\tRifle\tArea\t9\t1.400\n\
                    kill\thunt\tRaptor\t12\t9.0\tRifle\tArea\t9\t1.900\n";
        let r = Record::parse(text);
        assert_eq!(r.kills.len(), 4);
        assert_eq!(r.kills[0].scale, 0.0);
        assert_eq!(r.count_of("T-REX"), 3);
        assert_eq!(r.biggest("T-Rex").map(|k| k.date), Some(9));
        assert_eq!(r.best_of("T-Rex").map(|k| k.score), Some(31));
        assert!(r.biggest("Stego").is_none() && r.best_of("Stego").is_none());
        let back = Record::parse(&r.write());
        assert_eq!(back.biggest("t-rex").map(|k| k.scale), Some(1.4));
        // An unrecorded size never wins, nor does a malformed one.
        let odd = Record::parse("kill\thunt\tA\t5\t1\tW\tX\t1\tNaN\n");
        assert_eq!(odd.kills.len(), 1);
        assert!(odd.biggest("A").is_none());
        // Too many fields: not a kill line this version knows.
        assert!(
            Record::parse("kill\thunt\tA\t5\t1\tW\tX\t1\t1\t1\tM\ts\tz\n")
                .kills
                .is_empty()
        );
    }

    #[test]
    fn hunts_are_counted_per_map_and_weapons_per_kill() {
        let text = "best_wave\t0\nhunt\tAREA1\t7\nhunt\tarea1 \t8\nhunt\tAREA2\t9\n\
                    hunt\t\t9\nhunt\tAREA3\n\
                    kill\thunt\tRaptor\t12\t9.0\tRifle\tArea\t9\t1.900\n\
                    kill\thunt\tRaptor\t12\t30.0\tshotgun\tArea\t9\t1.900\n";
        let r = Record::parse(text);
        assert_eq!(r.hunts.len(), 3, "blank map and short lines skipped");
        assert_eq!((r.hunts_on("Area1"), r.hunts_on("AREA2")), (2, 1));
        assert_eq!(r.hunts_on("AREA9"), 0);
        assert_eq!(r.kills_with("SHOTGUN").count(), 1);
        let back = Record::parse(&r.write());
        assert_eq!(back, r);
        // A record from before hunts were kept reads as none.
        assert!(Record::parse("best_wave\t3\n").hunts.is_empty());
    }
}
