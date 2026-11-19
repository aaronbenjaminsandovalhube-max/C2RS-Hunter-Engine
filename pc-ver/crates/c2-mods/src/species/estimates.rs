//! Simulated encounter estimates (docs/SPECIES-VARIANTS.md D20, D51):
//! `c2-pc mod estimate` places a built game's animals many times per map,
//! time of day and pick (everything picked, nothing picked), the way a hunt
//! does with the registry applied, and writes how often each character
//! appeared to `SPECIES-ESTIMATES.TOML` beside the game's `HUNTDAT`. The
//! launcher shows them beside each skin. Empirical estimates over a fixed
//! seed range, never exact probabilities.

use std::path::Path;

use serde::{Deserialize, Serialize};

pub const FILE: &str = "SPECIES-ESTIMATES.TOML";
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Estimates {
    pub version: u32,
    /// Placements per context, seeds 1..=hunts.
    pub hunts: u32,
    pub contexts: Vec<Context>,
    /// Characters that appeared in at least one context.
    pub rows: Vec<Row>,
}

/// One map, time of day and pick.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Context {
    pub area: u32,
    /// 0 dusk, 1 day, 2 night.
    pub time: u8,
    /// Every menu animal (and roamer) picked; else none.
    pub picked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// Index in the built game's characters.
    pub index: usize,
    pub name: String,
    /// Its skin ID when the registry knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Per context: in how many hunts it appeared.
    pub present: Vec<u32>,
    /// Per context: how many of it in all.
    pub total: Vec<u32>,
}

impl Estimates {
    pub fn read(game: &Path) -> Result<Option<Self>, String> {
        let Ok(text) = std::fs::read_to_string(game.join(FILE)) else {
            return Ok(None);
        };
        let e: Estimates = toml::from_str(&text).map_err(|e| format!("{FILE}: {e}"))?;
        if e.version != VERSION {
            return Err(format!(
                "{FILE}: version {} (this build reads {VERSION})",
                e.version
            ));
        }
        Ok(Some(e))
    }

    pub fn write(&self, game: &Path) -> Result<(), String> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        std::fs::write(game.join(FILE), text).map_err(|e| format!("{FILE}: {e}"))
    }

    pub fn row(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|r| r.id.as_deref() == Some(id))
    }

    /// A row's share of hunts it appeared in, averaged over the contexts
    /// with `picked` (0 to 1), and its best context with that share.
    pub fn summary(&self, row: &Row, picked: bool) -> Option<(f64, &Context, f64)> {
        let hunts = f64::from(self.hunts.max(1));
        let mut n = 0.0;
        let mut sum = 0.0;
        let mut best: Option<(&Context, f64)> = None;
        for (c, p) in self.contexts.iter().zip(&row.present) {
            if c.picked != picked {
                continue;
            }
            let share = f64::from(*p) / hunts;
            n += 1.0;
            sum += share;
            if best.is_none_or(|(_, b)| share > b) {
                best = Some((c, share));
            }
        }
        let (c, b) = best?;
        Some((sum / n, c, b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summary_averages_one_pick_and_finds_the_best_context() {
        let ctx = |area, picked| Context {
            area,
            time: 1,
            picked,
        };
        let e = Estimates {
            version: VERSION,
            hunts: 10,
            contexts: vec![ctx(1, true), ctx(2, true), ctx(1, false)],
            rows: vec![Row {
                index: 3,
                name: "Albino".into(),
                id: Some("a:alb.car".into()),
                present: vec![2, 6, 1],
                total: vec![2, 9, 1],
            }],
        };
        let r = e.row("a:alb.car").expect("row");
        let (mean, best, share) = e.summary(r, true).expect("picked");
        assert!((mean - 0.4).abs() < 1e-9 && best.area == 2 && (share - 0.6).abs() < 1e-9);
        assert_eq!(e.summary(r, false).map(|s| s.0), Some(0.1));
        let back: Estimates = toml::from_str(&toml::to_string(&e).expect("toml")).expect("parse");
        assert_eq!(back, e);
    }
}
