//! Predation (an opt-in setting, not in the original game): carnivores hunt
//! the animals below them on the food chain, scavengers eat what is left,
//! and defensive herbivores charge carnivores below them.
//!
//! The settings come from `HUNTDAT/_PREDATION.TXT`
//! ([`c2_formats::predation`]). This module turns them into a table of who
//! does what to whom, per species ([`Rules`]); [`run`] steers the animals.
//!
//! The food chain is the hunt-menu price ([`Species::hunt_price`]), unless
//! the settings name an apex (above every other animal; the rest by price)
//! or the whole chain (top first; unlisted animals below it, by price).
//!
//! - A carnivore hunts a herbivore at or below it.
//! - With carnivore fights on, it hunts a carnivore priced at least 10%
//!   lower (any lower one on an explicit chain or under an apex). Within
//!   10%, the cheaper one backs off; at the same price they ignore each
//!   other.
//! - A defensive herbivore charges a carnivore strictly below it.
//!
//! Creature behavior (`_BEHAVIOR.TXT`, [`super::behave`]) adds its friend
//! and foe lists and its `scavenge` and `defend` capabilities on top
//! ([`Rules::with_behavior`]); with only those lists, and no predation
//! settings, no food chain applies.
//!
//! The animals keep their own AI: [`run`] gives each one a target other than
//! the player ([`crate::dino::Target`]), as survival's waypoints do.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use alloc::{vec, vec::Vec};

use c2_formats::predation::{Diet, Predation, Priority};

use super::{ai, mee, CarnivoreParams, HerbivoreParams, Species};

pub mod bench;
mod respawn;
pub mod run;
mod scan;
pub mod step;
#[cfg(test)]
pub(crate) mod tests;
pub mod water;

pub use run::{Goal, Landed, Track};

/// The settings file's `bytes` resolved for `species` (whose menu prices
/// must be set, `game::price_species`). `None` when it changes nothing.
pub fn load(bytes: &[u8], species: &[Species]) -> Option<alloc::boxed::Box<run::Predators>> {
    load_with(Some(bytes), None, species)
}

/// [`load`] with creature behavior's friends, foes and capabilities
/// folded in ([`Rules::with_behavior`]). `bytes`: the predation settings
/// file's, `None` when it is missing (only behavior's lists apply).
pub fn load_with(
    bytes: Option<&[u8]>,
    behavior: Option<&super::behave::Rules>,
    species: &[Species],
) -> Option<alloc::boxed::Box<run::Predators>> {
    let p = bytes.map(Predation::parse);
    let rules = Rules::with_behavior(p.as_ref(), behavior, species);
    rules
        .any()
        .then(|| alloc::boxed::Box::new(run::Predators::new(rules)))
}

/// What a species is to the others.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Role {
    /// Takes no part (flyers, fish, ambients, brachiosaurs, unknown AIs).
    #[default]
    None,
    Herbivore,
    Carnivore,
}

/// How species `a` treats species `b` (`Rules::rel(a, b)`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Rel {
    #[default]
    Ignore,
    /// `a` hunts `b`.
    Hunts,
    /// A defensive `a` charges `b`.
    Charges,
    /// `a` is the cheaper of two close carnivores and backs off from `b`.
    Yields,
    /// A herbivore `a` lists `b` as a foe and runs from it.
    Flees,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Kind {
    pub role: Role,
    pub scavenger: bool,
    pub defensive: bool,
    /// With [`Priority::Custom`]: the hunter comes before other animals.
    pub prefers_hunter: bool,
    pub drive: Drive,
}

/// How a species' AI moves relative to the "hunter".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Drive {
    /// Runs at him (carnivores).
    Chases,
    /// Runs from him (herbivores).
    #[default]
    Flees,
    /// Charges him when close, else runs (the original's Triceratops,
    /// within `256 * 16 + OptAgres / 8`).
    Charges,
}

/// The settings resolved for one hunt's species.
#[derive(Debug, Clone, Default)]
pub struct Rules {
    pub priority: Priority,
    pub kinds: Vec<Kind>,
    /// `rel[a * n + b]`.
    rel: Vec<Rel>,
    /// Chain position (smaller: higher) and price per species, for contests.
    level: Vec<(usize, i32)>,
    /// Creature behavior's senses per species (empty: the original's).
    senses: Vec<super::behave::Senses>,
}

/// The role a species' AI implies.
pub(crate) fn auto_role(sp: &Species) -> Role {
    ai_role(sp.mee.as_ref().map(|m| m.ai), sp.runs_as())
}

/// The role an AI implies: a dialect AI number (`mee_ai`), else the
/// original AI the species runs as.
fn ai_role(mee_ai: Option<i32>, runs_as: i32) -> Role {
    match mee_ai {
        Some(m) if m == ai::TREX => Role::Carnivore,
        Some(m) if mee::is_huntable(m) => {
            if mee::ai_info(m).carnivore {
                Role::Carnivore
            } else {
                Role::Herbivore
            }
        }
        Some(_) => Role::None,
        None => match runs_as {
            ai::TREX => Role::Carnivore,
            a if CarnivoreParams::for_ai(a).is_some() => Role::Carnivore,
            a if HerbivoreParams::for_ai(a).is_some() => Role::Herbivore,
            _ => Role::None,
        },
    }
}

/// A huntable's diet as predation sees it: `_PREDATION.TXT`'s tag for
/// the animal called `name`, else what its AI implies (none for an AI
/// that is neither: ambients, flyers, fish). The menus show it; the hunt
/// takes the same from [`Rules::new`].
pub fn diet(p: Option<&Predation>, name: &str, mee_ai: Option<i32>, runs_as: i32) -> Option<Diet> {
    let tagged = p.and_then(|p| p.animal(name)).and_then(|t| t.diet);
    match (ai_role(mee_ai, runs_as), tagged) {
        (Role::None, _) => None,
        (_, Some(d)) => Some(d),
        (Role::Carnivore, None) => Some(Diet::Carnivore),
        (_, None) => Some(Diet::Herbivore),
    }
}

/// How the species' AI moves relative to the hunter.
fn drive(sp: &Species) -> Drive {
    let chases = match &sp.mee {
        Some(m) => m.ai == ai::TREX || mee::ai_info(m.ai).carnivore,
        None => match sp.runs_as() {
            ai::TREX => true,
            a if HerbivoreParams::for_ai(a).is_some_and(|p| p.defensive) => return Drive::Charges,
            a => CarnivoreParams::for_ai(a).is_some(),
        },
    };
    if chases {
        Drive::Chases
    } else {
        Drive::Flees
    }
}

impl Rules {
    pub fn new(p: &Predation, species: &[Species]) -> Self {
        Self::with_behavior(Some(p), None, species)
    }

    /// The rules from the predation settings `p` (`None`: predation is off,
    /// and no food chain applies) with creature behavior's friend and foe
    /// lists and capabilities `b` folded in (`docs/BEHAVIOR.md`).
    ///
    /// Resolution for a capability: behavior's explicit switch, then
    /// predation's tag, then the archetype. A friend is never hunted,
    /// charged or fled from; a foe is hunted by a carnivore, charged by a
    /// defensive herbivore and fled from by the other herbivores. Each
    /// listing applies only to the side that lists it.
    pub fn with_behavior(
        p: Option<&Predation>,
        b: Option<&super::behave::Rules>,
        species: &[Species],
    ) -> Self {
        use c2_formats::behavior::Capability;
        let n = species.len();
        let fallback = Predation::default();
        let chain = p.unwrap_or(&fallback);
        let kinds: Vec<Kind> = species
            .iter()
            .enumerate()
            .map(|(ctype, sp)| {
                let tags = p.and_then(|p| p.animal(&sp.info.name));
                let role = match (auto_role(sp), tags.and_then(|t| t.diet)) {
                    (Role::None, _) => Role::None,
                    (_, Some(Diet::Herbivore)) => Role::Herbivore,
                    (_, Some(Diet::Carnivore)) => Role::Carnivore,
                    (r, None) => r,
                };
                let cap = |c: Capability, tagged: bool| match b {
                    Some(b) => b.resolve(ctype, c, tagged),
                    None => tagged,
                };
                Kind {
                    role,
                    scavenger: cap(Capability::Scavenge, tags.is_some_and(|t| t.scavenger))
                        && role != Role::None,
                    defensive: cap(Capability::Defend, tags.is_some_and(|t| t.defensive))
                        && role == Role::Herbivore,
                    prefers_hunter: tags.is_some_and(|t| t.prefers_hunter),
                    drive: drive(sp),
                }
            })
            .collect();
        let level: Vec<(usize, i32)> = species
            .iter()
            .map(|sp| {
                (
                    chain.chain_pos(&sp.info.name),
                    sp.hunt_price.unwrap_or(0).max(0),
                )
            })
            .collect();
        let mut rules = Self {
            priority: chain.priority,
            kinds,
            rel: vec![Rel::Ignore; n * n],
            level,
            senses: b.map_or_else(Vec::new, |b| (0..n).map(|i| b.senses(i)).collect()),
        };
        for a in 0..n {
            for bb in 0..n {
                let mut r = match p {
                    Some(p) => rules.relation(a, bb, p.carnivore_fights),
                    None => Rel::Ignore,
                };
                if let Some(tie) = b.and_then(|b| b.tie(a, bb)) {
                    r = rules.listed(a, bb, tie, r);
                }
                rules.rel[a * n + bb] = r;
            }
        }
        rules
    }

    /// `a`'s relation to `b` once `a` lists `b` as a friend (`true`) or a
    /// foe; `chain` is the food chain's.
    fn listed(&self, a: usize, b: usize, friend: bool, chain: Rel) -> Rel {
        let (ka, kb) = (self.kinds[a], self.kinds[b]);
        if a == b || ka.role == Role::None || kb.role == Role::None {
            return chain;
        }
        match (friend, ka.role) {
            (true, _) => Rel::Ignore,
            (false, Role::Carnivore) => Rel::Hunts,
            (false, _) if ka.defensive => Rel::Charges,
            (false, _) => Rel::Flees,
        }
    }

    fn relation(&self, a: usize, b: usize, fights: bool) -> Rel {
        use c2_formats::predation::{relation, Link, Relation};
        if a == b {
            return Rel::Ignore;
        }
        let link = |i: usize| {
            let k = self.kinds[i];
            Link {
                diet: match k.role {
                    Role::None => None,
                    Role::Herbivore => Some(Diet::Herbivore),
                    Role::Carnivore => Some(Diet::Carnivore),
                },
                defensive: k.defensive,
                pos: self.level[i].0,
                price: self.level[i].1,
            }
        };
        match relation(link(a), link(b), fights) {
            Relation::Ignore => Rel::Ignore,
            Relation::Hunts => Rel::Hunts,
            Relation::Charges => Rel::Charges,
            Relation::Yields => Rel::Yields,
        }
    }

    /// How species `a` treats species `b`.
    pub fn rel(&self, a: usize, b: usize) -> Rel {
        let n = self.kinds.len();
        if a >= n || b >= n {
            return Rel::Ignore;
        }
        self.rel[a * n + b]
    }

    /// Species `ctype`'s senses (its own without creature behavior).
    pub fn senses(&self, ctype: usize) -> super::behave::Senses {
        self.senses.get(ctype).copied().unwrap_or_default()
    }

    pub fn kind(&self, ctype: usize) -> Kind {
        self.kinds.get(ctype).copied().unwrap_or_default()
    }

    /// Two predators after the same prey: `Some(true)` if `a` clearly
    /// outranks `b` (higher on an explicit chain, or priced more than 10%
    /// above), `Some(false)` if `b` does, `None` if it comes down to who
    /// is closer.
    pub fn outranks(&self, a: usize, b: usize) -> Option<bool> {
        let (Some(&(pa, ca)), Some(&(pb, cb))) = (self.level.get(a), self.level.get(b)) else {
            return None;
        };
        if pa != pb {
            return Some(pa < pb);
        }
        if cb < ca && cb as f32 <= ca as f32 * 0.9 {
            Some(true)
        } else if ca < cb && ca as f32 <= cb as f32 * 0.9 {
            Some(false)
        } else {
            None
        }
    }

    /// Whether any species takes part (else the settings change nothing).
    pub fn any(&self) -> bool {
        self.rel.iter().any(|r| *r != Rel::Ignore) || self.kinds.iter().any(|k| k.scavenger)
    }
}
