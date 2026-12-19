//! The mission HUD of the 3DS and the Wii U: a touch button in the hunt's
//! controls that swaps the bottom screen (3DS) or the GamePad (Wii U) for a
//! mission status screen, and a Back button that swaps it back. The hunt
//! runs on meanwhile. This is the platform-neutral part: the figures, the
//! text lines, and when the button shows and which view is up. The
//! frontends only draw them and place the buttons.

#[cfg(not(feature = "std"))]
use alloc::{format, string::String, vec::Vec};

use super::Hunt;

/// One kill requirement's progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillLine {
    /// The animal; empty: any of the mission's animals.
    pub name: String,
    pub done: u32,
    pub need: u32,
}

/// What the status screen shows, read from the running hunt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissionStatus {
    pub title: String,
    pub kills: Vec<KillLine>,
    /// Whole seconds left (none: no limit).
    pub time_left: Option<u32>,
    pub limit_s: u32,
    pub entries: usize,
    pub exits: usize,
    pub weapons: Vec<String>,
    pub equipment: Vec<String>,
    /// The kill requirements are met, so an exit completes the mission.
    pub exit_open: bool,
}

impl Hunt {
    /// The status of the mission under way (none: not a mission hunt).
    pub fn mission_status(&self) -> Option<MissionStatus> {
        let m = self.mission()?;
        let p = &m.plan;
        let title = if p.title.trim().is_empty() {
            &p.id
        } else {
            &p.title
        };
        Some(MissionStatus {
            title: title.clone(),
            kills: p
                .kills
                .iter()
                .map(|k| KillLine {
                    name: k.name.trim().into(),
                    done: self.kills_toward(k, &p.animals).min(k.count),
                    need: k.count,
                })
                .collect(),
            time_left: m.seconds_left(),
            limit_s: p.limit_s,
            entries: p.entries.len(),
            exits: p.exits.len(),
            weapons: p.weapons.clone(),
            equipment: p.equipment.clone(),
            exit_open: self.mission_kills_met(),
        })
    }

    /// Whether the HUD button shows: in a mission hunt that is still going
    /// (not over, the hunter not dead).
    pub fn mission_hud_shown(&self) -> bool {
        self.mission().is_some_and(|m| m.result.is_none()) && self.death.is_none()
    }
}

/// Which screen the bottom screen / GamePad shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HudView {
    #[default]
    Normal,
    Status,
}

impl HudView {
    /// The view after the HUD button is pressed (ignored when the button
    /// is not shown).
    pub fn pressed(self, shown: bool) -> Self {
        if shown {
            Self::Status
        } else {
            Self::Normal
        }
    }

    /// The view after Back.
    pub fn back(self) -> Self {
        Self::Normal
    }

    /// What is up now: the status screen only while the mission goes on.
    pub fn now(self, shown: bool) -> Self {
        if shown {
            self
        } else {
            Self::Normal
        }
    }
}

/// `m:ss`.
pub fn clock(s: u32) -> String {
    format!("{}:{:02}", s / 60, s % 60)
}

fn list(v: &[String], none: &str) -> String {
    let v: Vec<&str> = v
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if v.is_empty() {
        none.into()
    } else {
        v.join(", ")
    }
}

/// One line of the status screen; `met` colours it (none: plain).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub met: Option<bool>,
}

fn line(text: String, met: Option<bool>) -> Line {
    Line { text, met }
}

impl MissionStatus {
    /// The status as text lines, top to bottom (the title first).
    pub fn lines(&self) -> Vec<Line> {
        let mut out = Vec::new();
        out.push(line(self.title.clone(), None));
        if self.kills.is_empty() {
            out.push(line("Kills: none needed".into(), None));
        }
        for k in &self.kills {
            let who = if k.name.is_empty() {
                "any of its animals"
            } else {
                &k.name
            };
            out.push(line(
                format!("Kill {who}: {}/{}", k.done, k.need),
                Some(k.done >= k.need),
            ));
        }
        out.push(line(
            match self.time_left {
                Some(left) => format!("Time: {} of {}", clock(left), clock(self.limit_s)),
                None => "Time: no limit".into(),
            },
            None,
        ));
        out.push(line(
            format!("Entries {}  Exits {}", self.entries, self.exits),
            None,
        ));
        out.push(line(format!("Guns: {}", list(&self.weapons, "any")), None));
        out.push(line(
            format!("Gear: {}", list(&self.equipment, "any")),
            None,
        ));
        out.push(line(
            if self.exit_open {
                "Exit: open".into()
            } else {
                "Exit: shut until the kills are met".into()
            },
            Some(self.exit_open),
        ));
        out
    }
}
