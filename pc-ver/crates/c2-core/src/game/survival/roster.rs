//! Roster eligibility for the rewritten survival modes.

use super::{Arena, SurvivalKind, SurvivalOptions, WaveList};
#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

use crate::{
    dino::{ai, mee, Species},
    game::Hunt,
};

/// Exact stock identity, including its root model path. Imported standalone
/// animals use namespaced paths and must not qualify merely by a similar name.
pub fn classic_identity(name: &str, file: &str) -> bool {
    let pairs = [
        ("parasaurolophus", "par2.car"),
        ("ankylosaurus", "ankylo1.car"),
        ("stegosaurus", "stego.car"),
        ("allosaurus", "allo.car"),
        ("chasmosaurus", "chasmosa.car"),
        ("velociraptor", "velo2.car"),
        ("spinosaurus", "spino.car"),
        ("ceratosaurus", "cerato1.car"),
        ("t-rex", "tirex.car"),
        ("brontoteriy", "bronto.car"),
        ("wild boar", "hog.car"),
        ("wolf", "wolf.car"),
        ("wooly rhinoceros", "rhino.car"),
        ("diatryma", "diatr.car"),
        ("giant deer", "deer.car"),
        ("smilodon", "smilo.car"),
        ("mammoth", "mamm.car"),
        ("bear", "bear.car"),
        ("yeti", "bigfoot.car"),
    ];
    pairs
        .iter()
        .any(|(n, f)| name.trim().eq_ignore_ascii_case(n) && file.trim().eq_ignore_ascii_case(f))
}

/// A water animal (fish, Mosasaurus, Ichthyosaur): survival is on land, so
/// none is sent.
fn aquatic(sp: &Species) -> bool {
    let ai_id = sp.mee.as_ref().map_or_else(|| sp.runs_as(), |m| m.ai);
    mee::is_fish(ai_id) || ai_id == mee::mee_ai::ICTH
}

fn can_attack(sp: &Species) -> bool {
    if sp.ani_time.is_empty() || aquatic(sp) {
        return false;
    }
    match &sp.mee {
        Some(m) => {
            super::dangerous(sp)
                && (mee::is_huntable(m.ai) || m.ai == ai::TREX)
                && m.kill_dist > 0
                && m.run_speed.is_finite()
                && m.run_speed > 0.0
        }
        None => matches!(
            sp.runs_as(),
            ai::ALLO | ai::VELO | ai::SPINO | ai::CERAT | ai::TREX | ai::CHASM
        ),
    }
}

/// Apply the same slot prices and roaming-animal donor prices as the menus.
/// Call after dialect tuning has resolved menu slots.
pub fn price_species(species: &mut [Species], menu: &c2_formats::menu_txt::MenuData) {
    for sp in species {
        let slot = sp
            .tuning
            .menu_slot
            .or_else(|| sp.mee.as_ref().map(|m| m.call_no))
            .or_else(|| sp.mee.is_none().then_some(sp.info.ai - 10));
        let entry = slot
            .and_then(|i| usize::try_from(i).ok())
            .and_then(|i| menu.huntables.get(i))
            .or_else(|| {
                menu.huntables
                    .iter()
                    .find(|h| h.ai == sp.tuning.mee_ai.unwrap_or(sp.info.ai))
            });
        sp.hunt_price = entry
            .map(|h| h.price)
            .or_else(|| (sp.tuning.menu_slot == Some(-1)).then_some(0));
    }
}

impl SurvivalOptions {
    /// The first wave's points: the configured starting budget, never below
    /// the automatic one (twice the cheapest eligible price, minimum ten), so
    /// a low setting or lock still buys the first wave (docs/DECISIONS.md,
    /// "Survival starting budget floor").
    pub fn initial_budget(&self) -> u32 {
        self.starting_budget.max(self.automatic_budget())
    }

    /// Twice the cheapest eligible price, minimum ten.
    fn automatic_budget(&self) -> u32 {
        self.roster
            .iter()
            .map(|(_, c)| *c)
            .min()
            .unwrap_or(0)
            .saturating_mul(2)
            .max(10)
    }

    pub fn wave_budget(&self, round: u32) -> u32 {
        super::wave_budget(self.initial_budget(), round)
    }

    /// Whether the initial budget can buy at least one loaded animal (with
    /// the floor: whether the roster has one and a wave may hold it). The
    /// fixed list: whether one of its animals is in the roster.
    pub fn budget_ready(&self) -> bool {
        self.max_wave > 0
            && match self.waves {
                WaveList::Budget => self.roster.iter().any(|(_, c)| *c <= self.initial_budget()),
                WaveList::Scripted => self.cast.iter().any(Option::is_some),
            }
    }

    /// The survival `kind` for a hunt: every loaded animal that can attack
    /// and has a menu price (Classic: the stock animals only), from Mount
    /// Ravan's ravine, with unlimited ammunition. Classic's waves follow the
    /// script and it has its own hunter and shotgun; the others buy their
    /// waves with points.
    pub fn pick(hunt: &Hunt, kind: SurvivalKind, max_wave: usize) -> Self {
        let roster = roster(&hunt.herd.species, kind);
        Self {
            kind,
            cast: fixed_cast(&hunt.herd.species, &roster),
            roster,
            max_wave,
            unlimited: true,
            arena: Arena::ravine(),
            starting_budget: 0,
            // Classic is the five stock animals' script; the others buy.
            waves: if kind == SurvivalKind::Classic {
                WaveList::Scripted
            } else {
                WaveList::Budget
            },
            classic_hunter: kind == SurvivalKind::Classic,
        }
    }
}

/// The model file a species' stock identity is checked by: a variant
/// member's own file name.
fn identity_file(sp: &Species) -> &str {
    if sp.variant.is_some() {
        sp.info.file.rsplit('/').next().unwrap_or(&sp.info.file)
    } else {
        &sp.info.file
    }
}

/// The fixed list's animals in `roster` (character types), in
/// [`super::tuning`]'s order: each the first with that stock identity.
pub fn fixed_cast(species: &[Species], roster: &[(usize, u32)]) -> [Option<usize>; 5] {
    super::tuning::CAST.map(|(name, file)| {
        roster.iter().map(|&(i, _)| i).find(|&i| {
            species.get(i).is_some_and(|sp| {
                sp.info.name.trim().eq_ignore_ascii_case(name)
                    && identity_file(sp).trim().eq_ignore_ascii_case(file)
            })
        })
    })
}

/// The animals survival `kind` may send (character types) with their prices.
pub fn roster(species: &[Species], kind: SurvivalKind) -> Vec<(usize, u32)> {
    species
        .iter()
        .enumerate()
        .filter_map(|(i, sp)| {
            if sp
                .variant
                .as_ref()
                .is_some_and(|v| v.owner != i || !v.choices.iter().any(|(_, p)| *p > 0.0))
            {
                return None;
            }
            let cost = u32::try_from(sp.hunt_price?).ok()?;
            (can_attack(sp)
                && (kind != SurvivalKind::Classic
                    || classic_identity(&sp.info.name, identity_file(sp))))
            .then_some((i, cost))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::classic_identity;

    #[test]
    fn stock_identity_requires_exact_name_and_root_model() {
        assert!(classic_identity("Chasmosaurus", "CHASMOSA.CAR"));
        assert!(classic_identity("Wild Boar", "hog.car"));
        assert!(!classic_identity("Mod Chasmosaurus", "chasmosa.car"));
        assert!(!classic_identity("Chasmosaurus", "MODS/game/chasmosa.car"));
        assert!(!classic_identity("Chasmosaurus", "other.car"));
    }
}
