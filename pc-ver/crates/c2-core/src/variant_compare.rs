//! Comparing a skin's gameplay with its species' default variant
//! (docs/SPECIES-VARIANTS.md §3.8, D17). Pure and shared by every platform;
//! no menu reads it yet (shadow mode, §5).
//!
//! **Verified difficulty.** [`facts`] reads a variant through the engine's
//! own path: `DinoInfo::from_def`, the dialect's `mee::tune`, and the AI
//! family's parameters (`HerbivoreParams` / `CarnivoreParams` /
//! `SmallParams` with the species' `Tuning`, or the dialect's `MeeInfo`
//! for ported AIs). A stat a family does not read is `None` and is never
//! compared as difficulty. Keys that differ but that no listed stat covers
//! are "other differences (effect not verified)".
//!
//! **No assumptions.** Rarity and reward never imply strength. An overall
//! word appears only when every verified difference points the same way.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use c2_formats::car::Car;
use c2_formats::mee::{Character, Tables};
use c2_formats::res_txt::{Block, CharacterDef};

use crate::dino::{CarnivoreParams, DinoInfo, HerbivoreParams, SmallParams, Species};

/// Which parameters the engine runs the animal with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Herbivore,
    Carnivore,
    Small,
    /// The dialect's own ported AI (`MeeInfo`).
    Ported,
    /// An AI with no movement parameters (ambient, flyer, unknown).
    Other,
}

/// What the engine reads of one variant in one context. `None`: the
/// family does not read that stat.
#[derive(Debug, Clone, PartialEq)]
pub struct VariantFacts {
    pub family: Family,
    /// Read as a Modder's Edition game (its dialect keys apply).
    pub dialect: bool,
    /// The AI the engine runs.
    pub ai: i32,
    pub health: i32,
    pub run_speed: Option<f32>,
    pub walk_speed: Option<f32>,
    pub swim_speed: Option<f32>,
    pub jump_speed: Option<f32>,
    pub aggression: Option<i32>,
    pub kill_distance: Option<i32>,
    pub smell: f32,
    pub hearing: f32,
    pub sight: f32,
    /// The effective score (after balance, as the block has it).
    pub score: f32,
    /// The resolved block's plain `key = value` lines, for differences no
    /// stat above covers.
    pub keys: Vec<(String, String)>,
}

fn empty_car() -> Car {
    Car {
        name_raw: [0; 32],
        mesh: Default::default(),
        animations: Vec::new(),
        sounds: Vec::new(),
        anim_sounds: None,
        trailing: Vec::new(),
    }
}

/// The facts of a resolved `characters` block (one context: picked or
/// not). `dialect`: the game is a Modder's Edition one, so its dialect keys
/// are read (`mee::tune`).
pub fn facts(block: &Block, dialect: bool) -> VariantFacts {
    let def = CharacterDef::from_block(block);
    let mut sp = Species::new(DinoInfo::from_def(&def), &empty_car());
    if dialect {
        let tables = Tables {
            characters: vec![Character {
                block: block.clone(),
                ..Default::default()
            }],
            ..Default::default()
        };
        crate::mee::tune(core::slice::from_mut(&mut sp), &tables);
    }
    let ai = sp.stock_ai.unwrap_or(sp.info.ai);
    let t = &sp.tuning;
    let (family, run, walk, swim, jump, aggression, kill) = if let Some(m) = &sp.mee {
        (
            Family::Ported,
            Some(m.run_speed),
            Some(m.walk_speed),
            Some(m.swim_speed),
            Some(m.jump_speed),
            Some(m.aggress),
            Some(m.kill_dist),
        )
    } else if let Some(p) = HerbivoreParams::for_ai(ai).map(|p| t.herbivore(p)) {
        (
            Family::Herbivore,
            Some(p.run_speed),
            Some(p.walk_speed),
            None,
            None,
            None,
            None,
        )
    } else if let Some(p) = CarnivoreParams::for_ai(ai).map(|p| t.carnivore(p)) {
        (
            Family::Carnivore,
            Some(p.run_speed),
            Some(p.walk_speed),
            Some(p.swim_speed),
            Some(p.jump_speed),
            None,
            None,
        )
    } else if let Some(p) = SmallParams::for_ai(ai).map(|p| t.small(p)) {
        (
            Family::Small,
            Some(p.run_speed),
            Some(p.walk_speed),
            None,
            None,
            None,
            None,
        )
    } else {
        (Family::Other, None, None, None, None, None, None)
    };
    VariantFacts {
        family,
        dialect,
        ai: sp.tuning.mee_ai.unwrap_or(sp.info.ai),
        health: sp.info.health0,
        run_speed: run,
        walk_speed: walk,
        swim_speed: swim,
        jump_speed: jump,
        aggression,
        kill_distance: kill,
        smell: sp.info.smell_k,
        hearing: sp.info.hear_k,
        sight: sp.info.look_k,
        score: sp.info.base_score,
        keys: block
            .entries
            .iter()
            .map(|e| {
                (
                    e.key.trim().to_ascii_lowercase(),
                    e.value.trim().to_string(),
                )
            })
            .collect(),
    }
}

/// A verified difficulty stat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stat {
    Health,
    RunSpeed,
    WalkSpeed,
    SwimSpeed,
    JumpSpeed,
    Aggression,
    KillDistance,
    Smell,
    Hearing,
    Sight,
}

impl Stat {
    pub const ALL: [Stat; 10] = [
        Stat::Health,
        Stat::RunSpeed,
        Stat::WalkSpeed,
        Stat::SwimSpeed,
        Stat::JumpSpeed,
        Stat::Aggression,
        Stat::KillDistance,
        Stat::Smell,
        Stat::Hearing,
        Stat::Sight,
    ];

    /// The value the engine reads, `None` when the family doesn't.
    pub fn of(self, f: &VariantFacts) -> Option<f32> {
        match self {
            Stat::Health => Some(f.health as f32),
            Stat::RunSpeed => f.run_speed,
            Stat::WalkSpeed => f.walk_speed,
            Stat::SwimSpeed => f.swim_speed,
            Stat::JumpSpeed => f.jump_speed,
            Stat::Aggression => f.aggression.map(|v| v as f32),
            Stat::KillDistance => f.kill_distance.map(|v| v as f32),
            Stat::Smell => Some(f.smell),
            Stat::Hearing => Some(f.hearing),
            Stat::Sight => Some(f.sight),
        }
    }

    /// The `_RES.TXT` keys that feed it (the engine's spellings), so they
    /// are not listed again as other differences.
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            Stat::Health => &["health"],
            Stat::RunSpeed => &["runspd"],
            Stat::WalkSpeed => &["wlkspd"],
            Stat::SwimSpeed => &["swmspd"],
            Stat::JumpSpeed => &["jmpspd"],
            Stat::Aggression => &["aggress"],
            Stat::KillDistance => &["killdist"],
            Stat::Smell => &["smell", "smellk"],
            Stat::Hearing => &["hear", "heark"],
            Stat::Sight => &["look", "lookk"],
        }
    }

    fn integer(self) -> bool {
        matches!(self, Stat::Health | Stat::Aggression | Stat::KillDistance)
    }

    /// Whether its [`Stat::keys`] reach the engine in this game: the
    /// original's character keys always, the dialect's movement and attack
    /// keys only in dialect games, and only when the family reads the stat.
    fn keys_read(self, f: &VariantFacts) -> bool {
        let dialect_only = !matches!(
            self,
            Stat::Health | Stat::Smell | Stat::Hearing | Stat::Sight
        );
        self.of(f).is_some() && (f.dialect || !dialect_only)
    }
}

/// For the hunter: more of every listed stat makes the animal harder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Harder,
    Easier,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StatDiff {
    pub stat: Stat,
    pub default: f32,
    pub other: f32,
}

impl StatDiff {
    pub fn direction(&self) -> Direction {
        if self.other > self.default {
            Direction::Harder
        } else {
            Direction::Easier
        }
    }

    /// Relative change in whole percent, if the default is not 0.
    pub fn percent(&self) -> Option<i32> {
        (self.default != 0.0)
            .then(|| (((self.other - self.default) / self.default.abs()) * 100.0).round() as i32)
    }

    /// Fixed, factual phrasing: "4% less health", "10% slower when running".
    pub fn text(&self) -> String {
        let more = self.other > self.default;
        let pct = self.percent().map(|p| p.abs());
        let by = |p: Option<i32>| p.map_or(String::new(), |p| format!("{p}% "));
        match self.stat {
            Stat::Health => format!("{}{} health", by(pct), if more { "more" } else { "less" }),
            Stat::RunSpeed | Stat::WalkSpeed | Stat::SwimSpeed | Stat::JumpSpeed => {
                let when = match self.stat {
                    Stat::RunSpeed => "running",
                    Stat::WalkSpeed => "walking",
                    Stat::SwimSpeed => "swimming",
                    _ => "jumping",
                };
                format!(
                    "{}{} when {when}",
                    by(pct),
                    if more { "faster" } else { "slower" }
                )
            }
            Stat::Aggression => {
                format!(
                    "{}{} aggressive",
                    by(pct),
                    if more { "more" } else { "less" }
                )
            }
            Stat::KillDistance => format!(
                "attacks from {}{}",
                by(pct),
                if more { "farther" } else { "closer" }
            ),
            Stat::Smell => format!("detects scent {}", if more { "sooner" } else { "later" }),
            Stat::Hearing => format!("hears you {}", if more { "sooner" } else { "later" }),
            Stat::Sight => format!("sees you {}", if more { "sooner" } else { "later" }),
        }
    }
}

/// A difference is meaningful (worth a warning) at 5% relative, or at 0.5
/// absolute when the default is 0 or a small integer (under 10, where 5% is
/// less than one point). Smaller verified differences are still listed in
/// [`Comparison::details`].
fn meaningful(stat: Stat, d: f32, o: f32) -> bool {
    let delta = (o - d).abs();
    if d == 0.0 || (stat.integer() && d.abs() < 10.0) {
        return delta >= 0.5;
    }
    delta / d.abs() >= 0.05
}

/// The summary word, from verified difficulty only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overall {
    /// No verified difference at all: "Appearance only".
    AppearanceOnly,
    /// Verified differences, none meaningful.
    Minor,
    Harder,
    Easier,
    Mixed,
}

/// Which hunt context a score applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Context {
    /// The species was picked for the hunt.
    Picked,
    /// It roams in unpicked (or was not chosen).
    Unpicked,
}

/// One score in one context.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScoreValue {
    pub context: Context,
    pub value: f32,
    /// The context the current hunt configuration uses.
    pub current: bool,
}

/// Picked and unpicked scores: both when they differ, the current one
/// first (emphasised); one value when they agree or one is unknown.
pub fn score_line(picked: Option<f32>, unpicked: f32, current: Context) -> Vec<ScoreValue> {
    let unpicked_v = ScoreValue {
        context: Context::Unpicked,
        value: unpicked,
        current: current == Context::Unpicked,
    };
    match picked {
        Some(p) if p != unpicked => {
            let picked_v = ScoreValue {
                context: Context::Picked,
                value: p,
                current: current == Context::Picked,
            };
            if current == Context::Picked {
                vec![picked_v, unpicked_v]
            } else {
                vec![unpicked_v, picked_v]
            }
        }
        Some(p) => vec![ScoreValue {
            context: current,
            value: p,
            current: true,
        }],
        None => vec![ScoreValue {
            current: true,
            ..unpicked_v
        }],
    }
}

/// How the source spawns the skin (Original mode), or the user's weight.
#[derive(Debug, Clone, PartialEq)]
pub enum Rarity {
    Original {
        /// In a spawn group of its own, rather than beside the default.
        own_group: bool,
        /// Picked from its group at random by ratio (else in turn).
        randomised: Option<bool>,
        /// It may appear when its species was not picked.
        unpicked: bool,
        /// A simulated estimate, if one was run: in `present` of `hunts`
        /// hunts, against the default's `default_present`.
        estimate: Option<Estimate>,
    },
    Custom {
        weight: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Estimate {
    pub hunts: u32,
    pub present: u32,
    pub default_present: u32,
}

impl Rarity {
    pub fn text(&self) -> String {
        match self {
            Rarity::Original {
                own_group,
                randomised,
                unpicked,
                estimate,
            } => {
                let mut parts: Vec<String> = Vec::new();
                parts.push(
                    if *own_group {
                        "its own spawn group"
                    } else {
                        "shares the default's spawn rules"
                    }
                    .to_string(),
                );
                match randomised {
                    Some(true) => parts.push("randomised".into()),
                    Some(false) => parts.push("taken in turn".into()),
                    None => {}
                }
                if *unpicked {
                    parts.push("may appear unpicked".into());
                }
                let mut t = parts.join(", ");
                if let Some(e) = estimate {
                    let rel = if e.present < e.default_present {
                        "rarer"
                    } else if e.present > e.default_present {
                        "more common"
                    } else {
                        "as common"
                    };
                    t.push_str(&format!(
                        "; estimate: {rel} than the default, present in {} of {} simulated hunts",
                        e.present, e.hunts
                    ));
                }
                t
            }
            Rarity::Custom { weight } => format!("custom weight {weight}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    /// A different AI runs it (categorical: always meaningful).
    pub ai_differs: Option<(i32, i32)>,
    /// Every verified numerical difference, small ones too (the file's
    /// detailed list).
    pub details: Vec<StatDiff>,
    /// The meaningful ones: the only ones that make a warning or a summary.
    pub difficulty: Vec<StatDiff>,
    pub overall: Overall,
    /// `(default, other)` scores, per context that differs.
    pub reward: Vec<(Context, f32, f32)>,
    pub rarity: Option<Rarity>,
    /// Keys that differ but are not verified to affect play.
    pub other: Vec<String>,
}

/// Keys that are a skin's identity, never a gameplay difference.
const SKIN_KEYS: [&str; 7] = ["name", "file", "radr", "radg", "radb", "radar", "basescore"];

/// `other` against `default`, both read in `context`.
pub fn compare(
    default: &VariantFacts,
    other: &VariantFacts,
    context: Context,
    rarity: Option<Rarity>,
) -> Comparison {
    let details: Vec<StatDiff> = Stat::ALL
        .iter()
        .filter(|s| s.keys_read(default) && s.keys_read(other))
        .filter_map(|&stat| {
            let (d, o) = (stat.of(default)?, stat.of(other)?);
            (d != o).then_some(StatDiff {
                stat,
                default: d,
                other: o,
            })
        })
        .collect();
    let difficulty: Vec<StatDiff> = details
        .iter()
        .filter(|d| meaningful(d.stat, d.default, d.other))
        .cloned()
        .collect();
    let ai_differs = (default.ai != other.ai || default.family != other.family)
        .then_some((default.ai, other.ai));
    let overall = if ai_differs.is_some() {
        Overall::Mixed
    } else if details.is_empty() {
        Overall::AppearanceOnly
    } else if difficulty.is_empty() {
        Overall::Minor
    } else if difficulty
        .iter()
        .all(|d| d.direction() == Direction::Harder)
    {
        Overall::Harder
    } else if difficulty
        .iter()
        .all(|d| d.direction() == Direction::Easier)
    {
        Overall::Easier
    } else {
        Overall::Mixed
    };
    // Keys covered by a stat the engine reads for both; any other differing
    // key is unverified.
    let verified: Vec<&str> = Stat::ALL
        .iter()
        .filter(|s| s.keys_read(default) && s.keys_read(other))
        .flat_map(|s| s.keys().iter().copied())
        .collect();
    let value = |f: &VariantFacts, k: &str| {
        f.keys
            .iter()
            .rev()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.clone())
    };
    let mut other_keys: Vec<String> = default
        .keys
        .iter()
        .chain(&other.keys)
        .map(|(k, _)| k.clone())
        .filter(|k| !SKIN_KEYS.contains(&k.as_str()) && !verified.contains(&k.as_str()))
        .collect();
    other_keys.sort();
    other_keys.dedup();
    other_keys.retain(|k| value(default, k) != value(other, k));
    let reward = if default.score != other.score {
        vec![(context, default.score, other.score)]
    } else {
        Vec::new()
    };
    Comparison {
        ai_differs,
        details,
        difficulty,
        overall,
        reward,
        rarity,
        other: other_keys,
    }
}

/// Reward lines for both contexts (picked first), each only where the
/// scores differ: `(default, other)` per context.
pub fn rewards(picked: Option<(f32, f32)>, unpicked: (f32, f32)) -> Vec<(Context, f32, f32)> {
    let mut out = Vec::new();
    if let Some((d, o)) = picked.filter(|(d, o)| d != o) {
        out.push((Context::Picked, d, o));
    }
    if unpicked.0 != unpicked.1 {
        out.push((Context::Unpicked, unpicked.0, unpicked.1));
    }
    out
}

fn number(v: f32) -> String {
    if v == v.trunc() {
        format!("{v:.0}")
    } else {
        format!("{v}")
    }
}

/// "scores 2.5×: 50 vs 20 when picked".
pub fn reward_text(context: Context, default: f32, other: f32) -> String {
    let when = match context {
        Context::Picked => "when picked",
        Context::Unpicked => "when not picked",
    };
    if default > 0.0 {
        let m = ((other / default) * 100.0).round() / 100.0;
        format!(
            "scores {}×: {} vs {} {when}",
            number(m),
            number(other),
            number(default)
        )
    } else {
        format!("scores {} vs {} {when}", number(other), number(default))
    }
}

impl Comparison {
    /// The file's detailed list: every verified difference with both
    /// values ("health 25 vs 26: 4% less health").
    pub fn detail_lines(&self) -> Vec<String> {
        self.details
            .iter()
            .map(|d| {
                let name = match d.stat {
                    Stat::Health => "health",
                    Stat::RunSpeed => "run speed",
                    Stat::WalkSpeed => "walk speed",
                    Stat::SwimSpeed => "swim speed",
                    Stat::JumpSpeed => "jump speed",
                    Stat::Aggression => "aggression",
                    Stat::KillDistance => "kill distance",
                    Stat::Smell => "smell",
                    Stat::Hearing => "hearing",
                    Stat::Sight => "sight",
                };
                format!(
                    "{name} {} vs {}: {}",
                    number(d.other),
                    number(d.default),
                    d.text()
                )
            })
            .collect()
    }

    /// The skin box's one line: "Albino: 4% less health, 10% slower when
    /// running; scores 2.5×: 50 vs 20 when picked; its own spawn group".
    pub fn summary(&self, label: &str) -> String {
        let mut parts: Vec<String> = Vec::new();
        if let Some((d, o)) = self.ai_differs {
            parts.push(format!("runs AI {o} (default {d})"));
        }
        match self.overall {
            Overall::AppearanceOnly if self.ai_differs.is_none() => {
                parts.push("appearance only: same stats as the default".into());
            }
            Overall::Minor => parts.push("minor stat differences only".into()),
            _ if !self.difficulty.is_empty() => {
                let mut d: Vec<String> = self.difficulty.iter().map(StatDiff::text).collect();
                if self.overall == Overall::Mixed && self.difficulty.len() > 1 {
                    d.push("mixed differences".into());
                }
                parts.push(d.join(", "));
            }
            _ => {}
        }
        for (c, d, o) in &self.reward {
            parts.push(reward_text(*c, *d, *o));
        }
        if let Some(r) = &self.rarity {
            parts.push(r.text());
        }
        if !self.other.is_empty() {
            parts.push("other source differences (effect not verified)".into());
        }
        format!("{label}: {}", parts.join("; "))
    }
}

#[cfg(test)]
mod tests;
