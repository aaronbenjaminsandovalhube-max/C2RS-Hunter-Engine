//! A finished hunt's recap, in words.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use super::VITALS_OFFLINE;
use crate::game::{Ending, HuntKind, HuntSummary, SummaryKill, TrophyFate, Unbanked};

/// A kill's line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecapRow {
    /// The animal, with its skin's name.
    pub animal: String,
    /// `TRANQ`, `NOT TARGET`.
    pub tags: Vec<&'static str>,
    pub weapon: String,
    pub range: String,
    /// Empty without a trophy column ([`RecapText::trophies`]).
    pub trophy: String,
    /// Empty without a points column ([`RecapText::points`]).
    pub points: String,
}

/// A recap, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecapText {
    pub title: &'static str,
    /// How the hunter died.
    pub death: Option<String>,
    /// Time, shots and kills; the time of day is the platform's to add.
    pub area: String,
    pub stats: String,
    /// Over the list.
    pub heading: Option<&'static str>,
    /// Whether the list has a trophy column, and a points column.
    pub trophies: bool,
    pub points: bool,
    pub rows: Vec<RecapRow>,
    /// Instead of the list.
    pub empty: Option<&'static str>,
    /// Under the list.
    pub totals: Vec<String>,
    /// The blinking line at the bottom (a death).
    pub vitals: Option<&'static str>,
}

fn kills(n: usize) -> String {
    format!("{n} kill{}", if n == 1 { "" } else { "s" })
}

fn trophy(fate: TrophyFate) -> String {
    match fate {
        TrophyFate::Unkept => "none".to_string(),
        TrophyFate::Stand(t) => format!("stand {}", t + 1),
        TrophyFate::Replaced(t) => format!("stand {} (replaced)", t + 1),
        TrophyFate::NoStand => "no free stand".to_string(),
        TrophyFate::Overwritten => "replaced later".to_string(),
    }
}

impl HuntSummary {
    /// The recap's title.
    pub fn title(&self) -> &'static str {
        match (self.ending, self.kind) {
            (Ending::Died, _) => "You Died!",
            (Ending::Forfeited, _) => "Hunt Forfeited",
            (_, HuntKind::Survival) => "Survival Ended",
            _ => "Hunt Successful!",
        }
    }

    /// "You were eaten by Velociraptor."
    fn death_line(&self) -> Option<String> {
        let d = self.death.as_ref()?;
        let how = ["eaten", "drowned", "fell", "killed"];
        let how = usize::try_from(d.kind)
            .ok()
            .and_then(|k| how.get(k))
            .unwrap_or(&"killed");
        Some(if d.killer.is_empty() {
            format!("You were {how}.")
        } else {
            format!("You were {how} by {}.", d.killer)
        })
    }

    fn row(&self, k: &SummaryKill, trophies: bool, points: bool) -> RecapRow {
        let mut tags = Vec::new();
        if k.tranq {
            tags.push("TRANQ");
        }
        if k.off_target {
            tags.push("NOT TARGET");
        }
        RecapRow {
            animal: if k.skin.is_empty() {
                k.animal.clone()
            } else {
                format!("{} ({})", k.animal, k.skin)
            },
            tags,
            weapon: k.weapon.clone(),
            range: if self.imperial {
                format!("{:.0} ft", k.range / 0.3)
            } else {
                format!("{:.0} m", k.range)
            },
            trophy: if trophies {
                trophy(k.trophy)
            } else {
                String::new()
            },
            points: if points {
                format!("+{}", k.points)
            } else {
                String::new()
            },
        }
    }

    /// The recap in words, where a survival left alive writes its save.
    pub fn recap(&self) -> RecapText {
        self.recap_keeping(true)
    }

    /// The recap in words. `survival_saved`: a survival left alive writes
    /// its save here; where it writes only the record (the Wii U), the recap
    /// does not say it was saved.
    pub fn recap_keeping(&self, survival_saved: bool) -> RecapText {
        let survival = self.kind == HuntKind::Survival;
        let died = self.ending == Ending::Died;
        let banked = self.banked();
        let trophies = banked && !survival;
        // A mission left alive with its trophies off shows no points.
        let points = !survival && self.mission_unbanked.is_none();
        let n = self.kills.len();
        let time = format!(
            "{:02}:{:02} in the field",
            self.seconds / 60,
            self.seconds % 60
        );
        let stats = if survival {
            format!("{time}   wave {}   {}", self.wave, kills(n))
        } else {
            format!("{time}   shots {}, kills {n}", self.shots)
        };
        let mut totals = Vec::new();
        if survival {
            totals.push(format!("WAVE {}   {}", self.wave, kills(n)));
            totals.push(format!("FINAL SCORE {}", self.score));
            totals.push(if self.score > self.best_score {
                "NEW HIGH SCORE".to_string()
            } else {
                format!("HIGHEST SCORE {}", self.best_score)
            });
            if banked {
                let saved = if survival_saved {
                    "SAVED"
                } else {
                    "RECORD ONLY: NO SAVE"
                };
                totals.push(saved.to_string());
            }
        } else if banked {
            totals.push(format!("TOTAL {}   +{} PTS", kills(n), self.points()));
            totals.push(format!(
                "ACCOUNT {} -> {}   SAVED",
                self.account,
                self.account_after()
            ));
        } else if let Some(why) = self.mission_unbanked {
            totals.push(
                match why {
                    Unbanked::TrophiesOff => "NO POINTS BANKED (TROPHIES OFF FOR THIS MISSION)",
                    Unbanked::Left => "NO POINTS BANKED (LEFT THE MISSION EARLY)",
                }
                .to_string(),
            );
        } else if self.points() > 0 {
            totals.push(format!("{} PTS AND ITS TROPHIES LOST.", self.points()));
        } else {
            totals.push("NOTHING BANKED.".to_string());
        }
        // The record keeps the kills of a hunt that banked nothing.
        if !banked && n > 0 {
            totals.push("Kills stay in the Field Guide.".to_string());
        }
        RecapText {
            title: self.title(),
            death: self.death_line().filter(|_| died),
            area: self.area.clone(),
            stats,
            heading: (!banked && !survival && self.mission_unbanked.is_none() && n > 0)
                .then_some("KILLS THIS HUNT: NOT BANKED"),
            trophies,
            points,
            rows: self
                .kills
                .iter()
                .map(|k| self.row(k, trophies, points))
                .collect(),
            empty: (n == 0).then_some("No kills recorded this hunt."),
            totals,
            vitals: died.then_some(VITALS_OFFLINE),
        }
    }
}
