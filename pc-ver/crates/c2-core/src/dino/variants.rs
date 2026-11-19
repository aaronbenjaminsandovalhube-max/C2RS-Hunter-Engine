//! Resolved per-map variants. Authoring and asset loading live outside core.
#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

use super::Herd;
use crate::rng::MsRand;

/// The skin stream's salt (`MsRand::fork`) and its seed when the herd was
/// made without one.
pub const SKIN_STREAM: u32 = 0x534b_494e;

/// Preserve the saved model identity across pack reorderings. Missing members
/// stay recorded with ctype -1, and are shown again if their identity returns.
///
/// Species registry tokens (docs/SPECIES-VARIANTS.md §3.9, D13) resolve to
/// the character with that token or an alias of it (a confirmed rebind).
/// In a game without the registry they keep their index, so turning the
/// registry off hides nothing. An original, index-based trophy (token
/// zero) keeps its index; in a game with the registry it also takes its
/// character's token, so from then on it follows the animal when the
/// instance's characters move.
pub fn remap_trophies(species: &[super::Species], room: &mut c2_formats::sav::Save) {
    let registry = species.iter().any(|sp| sp.trophy_id.is_some());
    for trophy in &mut room.bodies {
        let token = trophy.variant_token();
        if token == 0 {
            let own = usize::try_from(trophy.ctype)
                .ok()
                .filter(|&c| c != 0)
                .and_then(|c| species.get(c));
            if let Some(id) = own
                .filter(|sp| sp.variant.is_none())
                .and_then(|sp| sp.trophy_id.as_ref())
            {
                trophy.set_registry_token(id.token);
            }
            continue;
        }
        let found = if trophy.token_from_registry() {
            if !registry {
                continue;
            }
            species
                .iter()
                .position(|sp| sp.trophy_id.as_ref().is_some_and(|t| t.answers(token)))
        } else {
            // A recipe card's token: its group's member, else the skin a
            // conversion to a link kept it for (an alias).
            species
                .iter()
                .position(|sp| sp.variant.as_ref().is_some_and(|v| v.token == token))
                .or_else(|| {
                    species.iter().position(|sp| {
                        sp.trophy_id
                            .as_ref()
                            .is_some_and(|t| t.aliases.contains(&token))
                    })
                })
        };
        trophy.ctype = found.map_or(-1, |i| i as i32);
    }
}

/// A character's trophy identity from the species registry (§3.9): its
/// variant's token, and the tokens of the IDs it replaced by a confirmed
/// rebind, so their trophies find it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrophyId {
    pub token: u64,
    pub aliases: Vec<u64>,
}

impl TrophyId {
    /// Whether a trophy with `token` is this character's.
    pub fn answers(&self, token: u64) -> bool {
        token == self.token || self.aliases.contains(&token)
    }
}

/// How the hunter's record names a species' kills, scans and deaths when
/// the species registry is active (docs/SPECIES-VARIANTS.md D13): the
/// Field Guide's name for its species and the variant's registry ID as the
/// skin. Spawning never reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordAs {
    pub animal: alloc::string::String,
    pub skin: alloc::string::String,
}

#[derive(Debug, Clone)]
pub struct Variant {
    pub owner: usize,
    /// Stable group/member/model identity stored in trophy spare fields.
    pub token: u64,
    /// The member's id in its group (`striped`): the skin the hunter's
    /// record keeps for it (`record::Kill::skin`).
    pub skin: alloc::string::String,
    /// Only the owner holds the normalized, eligible candidates.
    pub choices: Vec<(usize, f64)>,
    /// A species registry skin group (generated skin entries,
    /// docs/SPECIES-VARIANTS.md D44), not a recipe `[[variants]]` card: its
    /// draws use the herd's skin stream, so placement is unchanged, and the
    /// record keeps the registry's names.
    pub registry: bool,
    /// Custom rarity (P7): this member also spawns by its own rules (every
    /// variant's links stay active), and each spawn redraws its skin from
    /// the owner's choices. Otherwise only the owner's links spawn.
    pub own_spawns: bool,
}

impl Herd {
    /// Every spawn path uses this selector. Ordinary species consume no RNG;
    /// a registry skin group draws from the skin stream ([`Herd::skin_rng`]),
    /// never from `rng`.
    pub(crate) fn select_variant(&mut self, ct: usize, rng: &mut MsRand) -> Option<usize> {
        let sp = self.species.get(ct)?;
        let Some(member) = &sp.variant else {
            return Some(ct);
        };
        let group = self.species.get(member.owner)?.variant.as_ref()?;
        let rng = if group.registry {
            self.skin_rng
                .get_or_insert_with(|| MsRand::new(SKIN_STREAM))
        } else {
            rng
        };
        let positive = || group.choices.iter().filter(|(_, p)| *p > 0.0);
        let mut candidates = positive();
        let first = candidates.next()?;
        if candidates.next().is_none() {
            return Some(first.0);
        }
        // Combine two MSVC draws into a half-open 30-bit uniform sample.
        let draw = ((rng.rand() as u32) << 15) | rng.rand() as u32;
        let mut pick = f64::from(draw) / 1073741824.0;
        let mut last = first.0;
        for &(index, probability) in positive() {
            last = index;
            if pick < probability {
                return Some(index);
            }
            pick -= probability;
        }
        Some(last) // rounding at the cumulative upper boundary
    }

    pub(crate) fn variant_owner_enabled(&self, ct: usize) -> bool {
        self.species.get(ct).is_some_and(|sp| {
            sp.variant.as_ref().is_none_or(|v| {
                v.own_spawns || v.owner == ct && v.choices.iter().any(|(_, p)| *p > 0.0)
            })
        })
    }
}
