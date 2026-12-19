//! What the pre-hunt mission checks (`crate::mission::check`) need from a
//! built game's map data: whether a point is dry and walkable, and which
//! species an area's spawn tables place. Read once per area the missions
//! use ([`crate::validate::Names::load_maps`]); a game without the data
//! (or an area whose map cannot be read) is simply not checked.

use c2_formats::bits::Bits;
use c2_formats::map::{self, MAP_SIZE};
use c2_formats::mee::{self, Hunt, Tables};
use c2_formats::res_txt::ResTxt;
use c2_vfs::Vfs;

/// `FMap`'s water bit (the map file's own; the engine adds the shore's at load).
const WATER: u16 = 0x0080;

/// A height step between neighbouring cells at which ground is too steep to
/// stand on: `H_SCALE` (64 units) per step against the 256-unit cell, so
/// 4 steps is 45 degrees, where the player's slide (`ProcessSlide`: ground
/// 16 units lower within 16) begins.
pub const STEEP_STEP: i32 = 4;

/// A map's height and water grids (row-major, `[y][x]`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Terrain {
    height: Vec<u8>,
    wet: Vec<bool>,
}

/// Why a point is a bad place to start or finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bad {
    Water,
    Steep,
}

impl Terrain {
    pub fn from_map(m: &map::Map) -> Self {
        Terrain {
            height: m.height.clone(),
            wet: m.flags.iter().map(|f| f & WATER != 0).collect(),
        }
    }

    #[cfg(test)]
    pub(crate) fn flat(h: u8) -> Self {
        Terrain {
            height: vec![h; map::CELLS],
            wet: vec![false; map::CELLS],
        }
    }

    #[cfg(test)]
    pub(crate) fn set_wet(&mut self, x: usize, y: usize) {
        self.wet[y * MAP_SIZE + x] = true;
    }

    /// `at`: a point in cells, `[x, y]`. Off the map or on no data: fine.
    pub fn problem(&self, at: [f64; 2]) -> Option<Bad> {
        let side = MAP_SIZE as i64;
        let (x, y) = (at[0].floor() as i64, at[1].floor() as i64);
        if !(0..side).contains(&x) || !(0..side).contains(&y) {
            return None;
        }
        let cell = |x: i64, y: i64| (y * side + x) as usize;
        let i = cell(x, y);
        if self.wet.get(i).copied().unwrap_or(false) {
            return Some(Bad::Water);
        }
        let h = |x: i64, y: i64| {
            let (x, y) = (x.clamp(0, side - 1), y.clamp(0, side - 1));
            self.height.get(cell(x, y)).map(|v| i32::from(*v))
        };
        let here = h(x, y)?;
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .filter_map(|(dx, dy)| h(x + dx, y + dy))
            .any(|n| (n - here).abs() >= STEEP_STEP)
            .then_some(Bad::Steep)
    }
}

/// One area's facts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AreaFacts {
    /// The area's name, as the game lists it.
    pub area: String,
    pub terrain: Option<Terrain>,
    /// The species (lower case) the area's spawn tables place; none: the
    /// game has no spawn tables, so every animal is placed by the pick.
    pub spawning: Option<Vec<String>>,
}

impl AreaFacts {
    /// Whether `species` can appear there (true when that is not known).
    pub fn spawns(&self, species: &str) -> bool {
        let s = species.trim().to_lowercase();
        self.spawning.as_ref().is_none_or(|l| l.contains(&s))
    }
}

/// The facts of the area `name` whose map is `map_name` (`area3`).
pub fn read(vfs: &Vfs, name: &str, map_name: &str) -> AreaFacts {
    let terrain = vfs
        .read(&format!("HUNTDAT/AREAS/{map_name}.MAP"))
        .ok()
        .and_then(|d| map::parse_lean(&d, Some(1)).ok())
        .map(|m| Terrain::from_map(&m));
    let spawning = vfs
        .read("HUNTDAT/_RES.TXT")
        .ok()
        .and_then(|d| ResTxt::parse(&String::from_utf8_lossy(&d)).ok())
        .and_then(|res| spawning(&res, mee::area_of(map_name)));
    AreaFacts {
        area: name.into(),
        terrain,
        spawning,
    }
}

/// The species a dialect game's tables place on area `area` at any time of
/// day with every menu slot picked (a species no table ever places is
/// left out; one with no spawn tables of its own is placed some other way,
/// so it stays in). `None` for the original's `_RES.TXT`.
pub fn spawning(res: &ResTxt, area: Option<u32>) -> Option<Vec<String>> {
    if !mee::is_dialect(res) {
        return None;
    }
    let raw = res.section("characters").map_or(&[][..], |s| &s.blocks[..]);
    let tables: Vec<Tables> = (0..3u8)
        .map(|time| {
            Tables::read(
                res,
                &Hunt {
                    area,
                    time,
                    picked: Bits::ALL,
                },
            )
        })
        .collect();
    let mut out = Vec::new();
    for (i, b) in raw.iter().enumerate() {
        let name = b
            .get(&["name"])
            .unwrap_or_default()
            .trim()
            .trim_matches('"');
        if name.is_empty() {
            continue;
        }
        let places = !mee::has_spawns(b)
            || tables.iter().any(|t| {
                let Some(c) = t.characters.get(i) else {
                    return false;
                };
                let group = |g: usize| t.spawn_groups.get(g).is_some_and(|g| g.max > 0);
                c.spawn.iter().any(|l| l.ratio > 0.0 && group(l.group))
                    || c.packs.iter().any(|l| {
                        l.ratio > 0.0
                            && t.pack_groups.get(l.group).is_some_and(|p| {
                                p.max > 0 && p.spawn.iter().any(|s| group(s.group))
                            })
                    })
            });
        if places {
            out.push(name.to_lowercase());
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> Terrain {
        Terrain {
            height: vec![10; map::CELLS],
            wet: vec![false; map::CELLS],
        }
    }

    #[test]
    fn a_point_on_water_is_bad_and_dry_ground_is_not() {
        let mut t = flat();
        t.wet[100 * MAP_SIZE + 200] = true;
        assert_eq!(t.problem([200.5, 100.5]), Some(Bad::Water));
        assert_eq!(t.problem([300.0, 300.0]), None);
        assert_eq!(t.problem([-5.0, 3.0]), None, "off the map is not judged");
    }

    #[test]
    fn a_cliff_is_too_steep_and_a_gentle_slope_is_not() {
        let mut t = flat();
        t.height[50 * MAP_SIZE + 51] = 10 + STEEP_STEP as u8;
        assert_eq!(t.problem([50.0, 50.0]), Some(Bad::Steep));
        t.height[50 * MAP_SIZE + 51] = 10 + STEEP_STEP as u8 - 1;
        assert_eq!(t.problem([50.0, 50.0]), None);
    }

    #[test]
    fn an_original_game_has_no_spawn_tables_to_check() {
        let res = ResTxt::parse("characters\n{\n}\n").expect("parse");
        assert_eq!(spawning(&res, Some(1)), None);
        let facts = AreaFacts::default();
        assert!(facts.spawns("anything"));
    }
}
