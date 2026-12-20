//! A finished hunt as the hunter's record keeps it (`record`), the same on
//! every platform: its kills, the hunt itself when left alive, the hunt
//! deployed (left alive or not), each weapon's rounds and hits, and the
//! animals identified through the binoculars. The platform names the map,
//! the area and the weapons and writes the file. Nothing here changes the
//! simulation.

#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};

use super::Hunt;
use crate::area::Area;
use crate::record::{Deploy, HuntDone, Kill, Mode, Record, Scan, Shots};

/// What the platform knows of a finished hunt that the hunt does not.
pub struct HuntEnd<'a> {
    /// Left alive (the exit confirmed), not died or given up.
    pub completed: bool,
    /// The map's file stem (`AREA1`) and the area's name, as the record
    /// keeps them.
    pub map: &'a str,
    pub area: &'a str,
    /// The name of the hunt's weapon `i`.
    pub weapon: &'a dyn Fn(usize) -> String,
    /// The record's best survival score before this hunt (0: none).
    pub best_score: i32,
}

/// A finished hunt's lines for the record ([`Hunt::take_record`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HuntRecord {
    pub kills: Vec<Kill>,
    /// Left alive: a regular or hardcore hunt.
    pub hunt: Option<HuntDone>,
    /// A regular or hardcore hunt, left alive or not.
    pub deploy: Option<Deploy>,
    pub shots: Vec<Shots>,
    pub scans: Vec<Scan>,
    /// The survival wave reached (0: none).
    pub wave: u32,
    /// The survival score ([`Hunt::survival_score`]; 0: none).
    pub score: i32,
    /// A mission's end: its id and how it went.
    pub mission: Option<MissionEnd>,
    /// A mission paid for outside a hunt (the unlock), and whether the
    /// hunter hid the warning.
    pub unlock: Option<MissionUnlock>,
}

/// A mission unlocked from the terminal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionUnlock {
    pub id: String,
    pub hide_warning: bool,
}

/// How a mission hunt ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionEnd {
    pub id: String,
    /// Completed, in this many seconds; none: failed.
    pub seconds: Option<u32>,
}

impl HuntRecord {
    /// Adds these lines to `r`.
    pub fn apply(self, r: &mut Record) {
        r.kills.extend(self.kills);
        r.hunts.extend(self.hunt);
        r.deploys.extend(self.deploy);
        r.shots.extend(self.shots);
        r.scans.extend(self.scans);
        r.best_wave = r.best_wave.max(self.wave);
        r.best_score = r.best_score.max(self.score);
        if let Some(u) = self.unlock {
            r.missions.unlock(&u.id);
            r.missions.hide_warning |= u.hide_warning;
        }
        if let Some(m) = self.mission {
            match m.seconds {
                Some(t) => r.missions.complete(&m.id, t),
                None => r.missions.fail(&m.id),
            }
        }
    }
}

impl Hunt {
    /// The name and skin the record keeps for species `ct`: a skin
    /// variant under its menu owner's name, with its member id as the
    /// skin; else the species registry's name and variant ID, when the
    /// build has them (not when the hunt's context made it another animal:
    /// then its own resolved name, no skin); any other species under its own name, with no skin.
    pub fn record_name(&self, ct: usize) -> (String, String) {
        let species = &self.herd.species;
        let Some(sp) = species.get(ct) else {
            return Default::default();
        };
        if sp.record_guarded {
            return (sp.info.name.clone(), String::new());
        }
        match (&sp.variant, &sp.record_as) {
            (Some(v), Some(r)) if v.registry => (r.animal.clone(), r.skin.clone()),
            (Some(v), _) => {
                let owner = species.get(v.owner).unwrap_or(sp);
                (owner.info.name.clone(), v.skin.clone())
            }
            (None, Some(r)) => (r.animal.clone(), r.skin.clone()),
            (None, None) => (sp.info.name.clone(), String::new()),
        }
    }

    /// Notes the animal identified through the binoculars this tick
    /// (`life_info`), for the record. Not in the trophy room or an
    /// observer's hunt.
    pub(super) fn note_scan(&mut self, area: &Area) {
        if !self.bin_mode || self.opts.trophy || self.opts.observer {
            return;
        }
        if let Some(i) = self.life_info(area) {
            if let Some(c) = self.herd.chars.get(i.index) {
                let ct = c.ctype;
                // Ambients and aquatics too: the Field Guide's finds (P12).
                if self.is_huntable(c) || self.is_wild(c) {
                    self.tally.scan(ct);
                }
            }
        }
    }

    /// Whether the record has taken this hunt.
    pub fn finished(&self) -> bool {
        self.recorded
    }

    /// Takes this hunt's kills and tallies as the record adds them (none:
    /// nothing to add, or the hunt is taken already: a hunt is taken once,
    /// however often a platform finishes it). Counted as deployed: a regular or hardcore hunt,
    /// left alive or not; not survival, an observer's hunt or the trophy
    /// room. Died: the death camera ran (giving up is not a death).
    pub fn take_record(&mut self, end: &HuntEnd) -> Option<HuntRecord> {
        if core::mem::replace(&mut self.recorded, true) {
            return None;
        }
        let score = self.survival_score();
        let kills = core::mem::take(&mut self.kills);
        let tally = core::mem::take(&mut self.tally);
        let wave = self.wave();
        let o = &self.opts;
        let counted = !o.trophy && !o.observer;
        let deployed = self.survival.is_none() && counted;
        let fired = counted && tally.shots().next().is_some();
        let scanned = counted && !tally.scanned().is_empty();
        if kills.is_empty() && wave == 0 && !deployed && !fired && !scanned {
            return None;
        }
        let mode = if self.survival.is_some() {
            Mode::Survival
        } else {
            Mode::Hunt
        };
        let (y, mo, d, _, _) = self.clock;
        let date = (y << 20) + (mo << 10) + d;
        let map = String::from(end.map);
        let died = !end.completed && self.death.is_some();
        let mut out = HuntRecord {
            wave,
            score,
            hunt: (end.completed && deployed).then(|| HuntDone {
                map: map.clone(),
                date,
            }),
            mission: self.mission_end(),
            ..HuntRecord::default()
        };
        if deployed {
            let (killer, killer_skin) = tally
                .killed_by
                .filter(|_| died)
                .map(|ct| self.record_name(ct))
                .unwrap_or_default();
            out.deploy = Some(Deploy {
                map: map.clone(),
                date,
                died,
                killer,
                killer_skin,
                animals: self
                    .picked_species()
                    .into_iter()
                    .map(|ct| self.record_name(ct).0)
                    .collect(),
                weapons: self
                    .weapons
                    .present
                    .iter()
                    .take_while(|&w| w < self.weapons.info.len())
                    .map(end.weapon)
                    .collect(),
            });
        }
        if fired {
            out.shots = tally
                .shots()
                .map(|(w, fired, hits)| Shots {
                    weapon: (end.weapon)(w),
                    fired,
                    hits,
                })
                .collect();
        }
        if scanned {
            let mut scans: Vec<Scan> = Vec::new();
            for &ct in tally.scanned() {
                let (animal, skin) = self.record_name(ct);
                let seen = scans.iter().any(|s| s.animal == animal && s.skin == skin);
                if !animal.trim().is_empty() && !seen {
                    scans.push(Scan {
                        animal,
                        skin,
                        map: map.clone(),
                        date,
                    });
                }
            }
            out.scans = scans;
        }
        out.kills = kills
            .into_iter()
            .map(|k| {
                let (animal, skin) = self.record_name(k.ctype);
                Kill {
                    mode,
                    animal,
                    score: k.score,
                    range: k.range,
                    weapon: (end.weapon)(k.weapon),
                    area: String::from(end.area),
                    date,
                    scale: k.scale,
                    tranq: k.tranq,
                    map: map.clone(),
                    skin,
                }
            })
            .collect();
        Some(out)
    }
}
