//! A finished hunt for the end screens: what happened, with the record's
//! lines. [`Hunt::finish`] gives both, once. Reading it changes nothing in
//! the simulation.

#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};

use super::{HuntEnd, HuntRecord, Outcome, TrophyFate};

use super::Hunt;

/// How the hunt ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// Left alive: the trophies and points are kept.
    Escaped,
    /// The hunter died: nothing is banked.
    Died,
    /// A hardcore hunt left without the ship: nothing is banked.
    Forfeited,
    /// Given up for a new hunt: nothing is banked.
    Abandoned,
}

/// What kind of hunt it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HuntKind {
    /// A regular or hardcore hunt.
    Hunt,
    Survival,
    Observer,
    TrophyRoom,
}

/// Why a mission left alive banked nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unbanked {
    /// The mission's trophies are off.
    TrophiesOff,
    /// Left early by the normal way out (`escape normal`).
    Left,
}

/// One kill, named for the screen.
#[derive(Debug, Clone, PartialEq)]
pub struct SummaryKill {
    pub animal: String,
    /// A skin variant's name; empty: none, or none fit to show (a registry
    /// ID is a path).
    pub skin: String,
    pub weapon: String,
    /// Metres.
    pub range: f32,
    pub points: i32,
    pub tranq: bool,
    /// Scored as an animal that was not a target.
    pub off_target: bool,
    pub trophy: TrophyFate,
}

/// How the hunter died.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Death {
    /// `HUNT_EAT` and the like: eaten, drowned, fell, otherwise killed.
    pub kind: i32,
    /// The animal; empty: none.
    pub killer: String,
}

/// A finished hunt.
#[derive(Debug, Clone, PartialEq)]
pub struct HuntSummary {
    pub ending: Ending,
    pub kind: HuntKind,
    pub area: String,
    /// In the order made.
    pub kills: Vec<SummaryKill>,
    /// Shots fired.
    pub shots: u32,
    /// Seconds in the field.
    pub seconds: u32,
    /// The survival wave reached.
    pub wave: u32,
    /// The survival score, and the best before it (0: none).
    pub score: i32,
    pub best_score: i32,
    pub death: Option<Death>,
    /// The hunter's points before this hunt.
    pub account: i32,
    /// Distances are shown in feet.
    pub imperial: bool,
    /// A mission left alive that keeps nothing: the hunt ends well, but its
    /// kills' points and trophies are not kept.
    pub mission_unbanked: Option<Unbanked>,
}

impl HuntSummary {
    /// The points this hunt's kills scored, banked or not.
    pub fn points(&self) -> i32 {
        self.kills
            .iter()
            .map(|k| k.points)
            .fold(0, i32::saturating_add)
    }

    /// Whether the trophies and points are kept.
    pub fn banked(&self) -> bool {
        self.ending == Ending::Escaped && self.mission_unbanked.is_none()
    }

    /// The hunter's points after this hunt.
    pub fn account_after(&self) -> i32 {
        let points = if self.banked() { self.points() } else { 0 };
        self.account.saturating_add(points)
    }
}

/// A hunt as [`Hunt::finish`] gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    pub summary: HuntSummary,
    /// The lines to add to the hunter's record (none: nothing to add).
    pub record: Option<HuntRecord>,
}

/// A skin ID fit to show: not a path or a namespaced ID.
fn readable(skin: &str) -> bool {
    !skin.contains(['/', '\\', ':', '.'])
}

impl Hunt {
    /// The survival's score: the points of its kills, as a hunt scores them
    /// (0 outside a survival).
    pub fn survival_score(&self) -> i32 {
        if self.survival.is_none() {
            return 0;
        }
        self.kills
            .iter()
            .map(|k| k.score)
            .fold(0, i32::saturating_add)
    }

    /// The hunt as it stands, for the end screens. Read it before
    /// [`take_record`](Self::take_record), which empties the kills.
    pub fn summary(&self, end: &HuntEnd) -> HuntSummary {
        let ending = if end.completed {
            Ending::Escaped
        } else if self.death.is_some() {
            Ending::Died
        } else if self.outcome() == Some(Outcome::Died) {
            Ending::Forfeited
        } else {
            Ending::Abandoned
        };
        let kind = if self.opts.trophy {
            HuntKind::TrophyRoom
        } else if self.opts.observer {
            HuntKind::Observer
        } else if self.survival.is_some() {
            HuntKind::Survival
        } else {
            HuntKind::Hunt
        };
        let kills: Vec<SummaryKill> = self
            .kills
            .iter()
            .enumerate()
            .map(|(i, k)| {
                let (animal, skin) = self.record_name(k.ctype);
                // A stand a later kill took too no longer holds this one.
                let trophy = match k.trophy.stand() {
                    Some(t)
                        if self.kills[i + 1..]
                            .iter()
                            .any(|l| l.trophy.stand() == Some(t)) =>
                    {
                        TrophyFate::Overwritten
                    }
                    _ => k.trophy,
                };
                SummaryKill {
                    animal,
                    skin: if readable(&skin) { skin } else { String::new() },
                    weapon: (end.weapon)(k.weapon),
                    range: k.range,
                    points: k.score,
                    tranq: k.tranq,
                    off_target: k.off_target,
                    trophy,
                }
            })
            .collect();
        let death = self.death.map(|d| Death {
            kind: d.kind,
            killer: self
                .tally
                .killed_by
                .and_then(|ct| self.herd.species.get(ct))
                .map(|s| s.info.name.clone())
                .unwrap_or_default(),
        });
        let points = kills.iter().map(|k| k.points).fold(0, i32::saturating_add);
        HuntSummary {
            ending,
            kind,
            area: String::from(end.area),
            kills,
            shots: self.shots_made,
            seconds: self.time_s as u32,
            wave: self.wave(),
            score: self.survival_score(),
            best_score: end.best_score,
            death,
            account: self.room.score.saturating_sub(points),
            imperial: self.room.options.sys != 0,
            mission_unbanked: (ending == Ending::Escaped)
                .then(|| self.mission_unbanked())
                .flatten(),
        }
    }

    /// Finishes the hunt: its summary and record lines. `None` when it is
    /// finished already. The caller writes the record, and the save for a
    /// hunt left alive ([`HuntSummary::banked`]).
    pub fn finish(&mut self, end: &HuntEnd) -> Option<Finished> {
        if self.finished() {
            return None;
        }
        let summary = self.summary(end);
        let record = self.take_record(end);
        Some(Finished { summary, record })
    }
}
