//! Roster eligibility for the rewritten survival modes.

use super::script::{self, WaveSetup};
use super::{Arena, SurvivalKind, SurvivalOptions, WaveList};
#[cfg(not(feature = "std"))]
use alloc::vec::Vec;
use c2_formats::mobile_arcade::STAND_INS;
use c2_formats::rules::{SurvivalAnimals, SurvivalWaves};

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
    /// the floor: whether the roster has one and a wave may hold it). A
    /// script: whether one of its waves has an animal.
    pub fn budget_ready(&self) -> bool {
        self.max_wave > 0
            && match self.waves {
                WaveList::Budget => self.roster.iter().any(|(_, c)| *c <= self.initial_budget()),
                WaveList::Scripted => !self.script.is_empty(),
            }
    }

    /// The survival `kind` for a hunt as the game was set up before the
    /// launcher's survival setup ([`WaveSetup::default`]): the consoles'.
    pub fn pick(hunt: &Hunt, kind: SurvivalKind, max_wave: usize) -> Self {
        Self::pick_with(hunt, kind, max_wave, &WaveSetup::default())
    }

    /// The survival `kind` for a hunt: every loaded animal that can attack
    /// and has a menu price (Classic: the stock animals only; Modded and
    /// Hardcore: those `setup` lets in), from Mount Ravan's ravine, with
    /// unlimited ammunition. Classic follows the built-in script and has
    /// its own hunter and shotgun; the others buy their waves with points or
    /// follow `setup`'s script (the built-in list without one), matched by
    /// name in their roster.
    pub fn pick_with(hunt: &Hunt, kind: SurvivalKind, max_wave: usize, setup: &WaveSetup) -> Self {
        let classic = kind == SurvivalKind::Classic;
        let species = &hunt.herd.species;
        let roster = roster(species, kind, setup.animals);
        let waves = if classic || setup.waves == SurvivalWaves::Scripted {
            WaveList::Scripted
        } else {
            WaveList::Budget
        };
        let script = match waves {
            WaveList::Budget => Vec::new(),
            WaveList::Scripted => {
                let builtin;
                let lines = match setup.script.as_deref().filter(|_| !classic) {
                    Some(s) => s,
                    None => {
                        builtin =
                            c2_formats::survival_waves::parse(c2_formats::survival_waves::DEFAULT);
                        &builtin
                    }
                };
                // The built-in list names Carnivores 2 animals. A roster
                // that lacks one (Ice Age) sends its stand-in instead; a
                // roster that has the animal never uses one. A custom list
                // names its animals itself.
                let stand_ins = setup.script.is_none() || classic;
                let by_name = |name: &str| {
                    roster.iter().map(|&(i, _)| i).find(|&i| {
                        species
                            .get(i)
                            .is_some_and(|sp| sp.info.name.trim().eq_ignore_ascii_case(name))
                    })
                };
                let find = |name: &str| {
                    by_name(name).or_else(|| {
                        let (_, to) = STAND_INS
                            .iter()
                            .find(|(from, _)| stand_ins && from.eq_ignore_ascii_case(name))?;
                        by_name(to)
                    })
                };
                let mut unknown = Vec::new();
                let s = script::resolve(lines, find, &mut unknown);
                #[cfg(feature = "std")]
                for name in &unknown {
                    tracing::warn!(
                        animal = %name,
                        "survival waves: no such animal in this survival's roster; skipped"
                    );
                }
                s
            }
        };
        Self {
            kind,
            roster,
            script,
            max_wave,
            unlimited: true,
            arena: Arena::ravine(),
            starting_budget: 0,
            waves,
            classic_hunter: classic,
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

/// The animals survival `kind` may send (character types) with their
/// prices. Classic: the stock animals; Modded and Hardcore: those of
/// `animals` (stock, installed non-stock, or both).
pub fn roster(
    species: &[Species],
    kind: SurvivalKind,
    animals: SurvivalAnimals,
) -> Vec<(usize, u32)> {
    let animals = if kind == SurvivalKind::Classic {
        SurvivalAnimals::Vanilla
    } else {
        animals
    };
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
            let stock = classic_identity(&sp.info.name, identity_file(sp));
            let wanted = match animals {
                SurvivalAnimals::Both => true,
                SurvivalAnimals::Vanilla => stock,
                SurvivalAnimals::Modded => !stock,
            };
            (can_attack(sp) && wanted).then_some((i, cost))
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
