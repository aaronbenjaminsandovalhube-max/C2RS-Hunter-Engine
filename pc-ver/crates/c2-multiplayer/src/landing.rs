//! Dry ground for a hunter's drop point.
//!
//! A map's spawn markers and landing cells are not guaranteed to be on land
//! (a marker can sit in a lake), and a map without markers has no start of its
//! own. These helpers keep a drop on dry, walkable ground.

use c2_core::area::cell_flags::{NO_WAY, WATER_ANY};
use c2_core::area::NO_WATER;
use c2_core::collide::WALK_CELLS;
use c2_formats::map::{Map, LANDING};

const SIZE: i32 = 1024;
/// How far, in cells, a wet marker is moved to find dry ground.
const REACH: i32 = 48;

fn plain(map: &Map, x: i32, z: i32) -> bool {
    if !WALK_CELLS.contains(&x) || !WALK_CELLS.contains(&z) {
        return false;
    }
    let i = (z * SIZE + x) as usize;
    map.flags
        .get(i)
        .is_some_and(|f| f & (WATER_ANY | NO_WAY) == 0)
        && map.water.get(i).is_none_or(|&w| w == NO_WATER)
}

/// Dry with dry cells all round it, so the hunter does not start on a shore.
fn inland(map: &Map, x: i32, z: i32) -> bool {
    (-1..=1).all(|dz| (-1..=1).all(|dx| plain(map, x + dx, z + dz)))
}

/// The cell `at` (cells) when it is dry, else the nearest dry cell's centre
/// within [`REACH`], preferring one away from the shore; `at` when none.
pub fn dry_near(map: &Map, at: [f32; 2]) -> [f32; 2] {
    let (cx, cz) = (at[0] as i32, at[1] as i32);
    if inland(map, cx, cz) {
        return at;
    }
    for test in [inland, plain] {
        for r in 0..=REACH {
            for dz in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dz.abs()) == r && test(map, cx + dx, cz + dz) {
                        return [(cx + dx) as f32 + 0.5, (cz + dz) as f32 + 0.5];
                    }
                }
            }
        }
    }
    at
}

/// The map's own landing cells (the original game's start spots) that are on
/// dry ground, as cell centres.
pub fn dry_landings(map: &Map) -> Vec<[f32; 2]> {
    map.objects
        .iter()
        .enumerate()
        .filter(|&(_, &o)| o == LANDING)
        .map(|(i, _)| ((i as i32) % SIZE, (i as i32) / SIZE))
        .filter(|&(x, z)| inland(map, x, z))
        .map(|(x, z)| [x as f32 + 0.5, z as f32 + 0.5])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> Map {
        let n = (SIZE * SIZE) as usize;
        Map {
            height: vec![0; n],
            texture1: vec![0; n],
            texture2: vec![0; n],
            objects: vec![c2_formats::map::NO_OBJECT; n],
            flags: vec![0; n],
            light: [vec![], vec![], vec![]],
            water: vec![NO_WATER; n],
            object_height: vec![0; n],
            fogs: vec![],
            ambient: vec![],
        }
    }

    #[test]
    fn a_dry_marker_stays_where_it_is() {
        assert_eq!(dry_near(&flat(), [300.0, 400.0]), [300.0, 400.0]);
    }

    #[test]
    fn a_marker_in_the_water_moves_to_the_shore_side() {
        let mut m = flat();
        for z in 380..420 {
            for x in 280..320 {
                m.flags[(z * SIZE + x) as usize] |= WATER_ANY;
            }
        }
        let at = dry_near(&m, [300.0, 400.0]);
        let (x, z) = (at[0] as i32, at[1] as i32);
        assert!(inland(&m, x, z), "moved to {at:?}");
        assert!((x - 300).abs().max((z - 400).abs()) <= 25);
    }

    #[test]
    fn only_dry_landings_count() {
        let mut m = flat();
        m.objects[(500 * SIZE + 500) as usize] = LANDING;
        m.objects[(600 * SIZE + 600) as usize] = LANDING;
        m.flags[(600 * SIZE + 600) as usize] |= WATER_ANY;
        assert_eq!(dry_landings(&m), vec![[500.5, 500.5]]);
    }

    #[test]
    fn the_map_edge_is_not_a_start() {
        let m = flat();
        assert!(!plain(&m, 2, 500));
    }
}
