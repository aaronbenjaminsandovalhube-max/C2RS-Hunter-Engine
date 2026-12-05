//! The Field Guide's ambient wildlife and aquatic animals
//! (docs/SPECIES-VARIANTS.md P12): every character of AI 1 to 9 or 30 to
//! 34, by name, with the kind of find it is (`guide::Find`) and the areas
//! it may turn up on. Shared by the PC game and the consoles.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use c2_formats::bits::Bits;
use c2_formats::mee::{has_spawns, Hunt, Tables};
use c2_formats::res_txt::{c_atof, c_atoi, ResTxt};

use super::guide::{Find, Unlisted};

/// One ambient or aquatic character of a game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Animal {
    /// Its place in the game's `characters`.
    pub index: usize,
    pub name: String,
    pub kind: Find,
    /// The areas it may turn up on.
    pub areas: Vec<usize>,
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches('\'').trim().to_string()
}

/// `res`'s ambient and aquatic species, each name once, in game order.
/// `areas`: the game's areas (the catalog's order), each by its map
/// number when it has one. A dialect game's spawn tables decide where each
/// may turn up (any time of day, nothing picked); one its tables never
/// spawn, and every animal of an original game, may turn up anywhere. An
/// aquatic animal is an aquatic dinosaur when it is worth points anywhere,
/// else an aquatic ambient.
pub fn wildlife(res: &ResTxt, areas: &[Option<u32>]) -> Vec<Unlisted> {
    by_name(animals(res, areas))
}

/// [`wildlife`] before its names are joined: one entry per character, with
/// its own kind and areas.
pub fn animals(res: &ResTxt, areas: &[Option<u32>]) -> Vec<Animal> {
    let raw = res.section("characters").map_or(&[][..], |s| &s.blocks[..]);
    let dialect = c2_formats::mee::is_dialect(res);
    let tables: Vec<Vec<Tables>> = if dialect {
        areas
            .iter()
            .map(|a| {
                (0..3u8)
                    .map(|time| {
                        Tables::read(
                            res,
                            &Hunt {
                                area: *a,
                                time,
                                picked: Bits::NONE,
                            },
                        )
                    })
                    .collect()
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut out: Vec<Animal> = Vec::new();
    for (i, b) in raw.iter().enumerate() {
        let ai = b.get(&["ai"]).map_or(0, c_atoi);
        let name = unquote(b.get(&["name"]).unwrap_or_default());
        if name.is_empty() || !matches!(ai, 1..=9 | 30..=34) || (!dialect && ai > 9) {
            continue;
        }
        let mut score = b.get(&["basescore"]).map_or(0.0, c_atof);
        let here: Vec<usize> = if !dialect || !has_spawns(b) {
            (0..areas.len()).collect()
        } else {
            (0..areas.len())
                .filter(|&a| {
                    tables[a].iter().any(|t| {
                        let Some(c) = t.characters.get(i) else {
                            return false;
                        };
                        score = score.max(c.block.get(&["basescore"]).map_or(0.0, c_atof));
                        let group = |g: usize| t.spawn_groups.get(g).is_some_and(|g| g.max > 0);
                        c.spawn.iter().any(|l| l.ratio > 0.0 && group(l.group))
                            || c.packs.iter().any(|l| {
                                l.ratio > 0.0
                                    && t.pack_groups.get(l.group).is_some_and(|p| {
                                        p.max > 0 && p.spawn.iter().any(|s| group(s.group))
                                    })
                            })
                    })
                })
                .collect()
        };
        let Some(kind) = Find::of_wild(ai, score) else {
            continue;
        };
        out.push(Animal {
            index: i,
            name,
            kind,
            areas: here,
        });
    }
    out
}

/// `animals` as the guide lists them: each name once, in their order.
pub fn by_name(animals: Vec<Animal>) -> Vec<Unlisted> {
    let mut out: Vec<Unlisted> = Vec::new();
    for a in animals {
        match out
            .iter_mut()
            .find(|u| u.name.eq_ignore_ascii_case(&a.name))
        {
            Some(u) => {
                for area in a.areas {
                    if !u.areas.contains(&area) {
                        u.areas.push(area);
                    }
                }
                // Worth points as any of its entries: an aquatic dinosaur.
                if a.kind == Find::Aquatic {
                    u.kind = Find::Aquatic;
                }
            }
            None => out.push(Unlisted {
                name: a.name,
                areas: a.areas,
                kind: a.kind,
            }),
        }
    }
    for u in &mut out {
        u.areas.sort_unstable();
    }
    out
}
