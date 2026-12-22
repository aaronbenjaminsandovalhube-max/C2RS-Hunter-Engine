//! The order a pick's characters (a menu slot's skins) load in. The hunt's
//! seed chooses the starting skin, so hunts with the same pick differ. No
//! console code here: `c2-cook`'s tests build this file too.

use crate::rules::HuntRules;

/// Whether the map's tables place character `c` (always, without tables).
fn placed_here(rules: &HuntRules, c: usize) -> bool {
    rules
        .tables
        .as_ref()
        .is_none_or(|t| t.characters.get(c).is_some_and(|ch| ch.spawns()))
}

/// A well-mixed number of `seed` for the `k`th pick (MurmurHash3's
/// finalizer), so picks do not all turn the same way.
fn mix(seed: u32, k: u32) -> u32 {
    let mut x = seed ^ k.wrapping_add(1).wrapping_mul(0x9e37_79b9);
    x = (x ^ (x >> 16)).wrapping_mul(0x85eb_ca6b);
    x = (x ^ (x >> 13)).wrapping_mul(0xc2b2_ae35);
    x ^ (x >> 16)
}

/// `groups` with each one turned to start at the skin `seed` chooses, among
/// those the map places (they come first in a group). Unchanged without a
/// seed, and without spawn tables: there only a group's first character is
/// ever placed, unless the species registry says otherwise.
pub fn starting(rules: &HuntRules, groups: &[Vec<usize>], seed: Option<u32>) -> Vec<Vec<usize>> {
    let mut out = groups.to_vec();
    let Some(seed) = seed.filter(|_| rules.tables.is_some()) else {
        return out;
    };
    for (k, g) in (0u32..).zip(&mut out) {
        let n = g.iter().take_while(|&&c| placed_here(rules, c)).count();
        if n > 1 {
            g[..n].rotate_left(mix(seed, k) as usize % n);
        }
    }
    out
}

/// Characters to load one animal of, as `(character, 1)`.
pub type OneOfEach = Vec<(usize, usize)>;

/// The characters of `groups` that are not `picks`, one of each group in
/// turn: those the map places, then the others.
pub fn others(rules: &HuntRules, groups: &[Vec<usize>], picks: &[usize]) -> (OneOfEach, OneOfEach) {
    let longest = groups.iter().map(Vec::len).max().unwrap_or(0);
    (0..longest)
        .flat_map(|k| groups.iter().filter_map(move |g| g.get(k).copied()))
        .filter(|c| !picks.contains(c))
        .map(|c| (c, 1))
        .partition(|&(c, _)| placed_here(rules, c))
}

/// Of each group, the characters that load as picks, where several do.
pub fn pools(groups: &[Vec<usize>], huntables: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let loaded = |c: &usize| huntables.iter().any(|h| h.0 == *c);
    groups
        .iter()
        .map(|g| g.iter().copied().filter(loaded).collect::<Vec<_>>())
        .filter(|g| g.len() > 1)
        .collect()
}
