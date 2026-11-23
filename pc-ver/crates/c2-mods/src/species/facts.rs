//! What the registry reads of a variant's own block: its spawn and pack
//! links as the source writes them, where its tables can spawn it, and its
//! scores per context. Read only; nothing here is written back.

use std::collections::HashMap;

use c2_formats::bits::Bits;
use c2_formats::mee::{resolve, Hunt, Tables};
use c2_formats::res_txt::{c_atof, c_atoi, Block, ResTxt};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LinkKind {
    /// `spawninfo { spawngroup ratio }`: a global spawn group.
    Spawn,
    /// `packinfo { group ratio }`: a global pack group.
    Pack,
    /// A `spawngroup { }` of the character's own.
    InlineSpawn,
    /// A `packgroup { }` of the character's own.
    InlinePack,
}

/// One link as the source writes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SourceLink {
    /// The enclosing conditional headers (`overwrite char4`), joined by
    /// ` / `; empty when unconditioned.
    pub condition: String,
    pub kind: LinkKind,
    /// The global group's number; `None` for inline groups.
    pub group: Option<usize>,
    pub ratio: f32,
}

/// The links of a raw `characters` block, at any depth.
pub fn links(b: &Block) -> Vec<SourceLink> {
    let mut out = Vec::new();
    walk(b, "", &mut out);
    out
}

/// Whether every link of a character applies only on areas the game lacks
/// (`overwrite area9` in a game of 7 areas): it can never spawn. A
/// character without links is not inert; zero spawn eligibility alone says
/// nothing.
pub fn only_on_missing_areas(links: &[SourceLink], areas: &[u32]) -> bool {
    let dead = |condition: &str| {
        condition.split(" / ").any(|part| {
            let n: Vec<u32> = part
                .split_whitespace()
                .filter_map(|t| t.to_ascii_lowercase().strip_prefix("area")?.parse().ok())
                .collect();
            !n.is_empty() && n.iter().all(|a| !areas.contains(a))
        })
    };
    !areas.is_empty() && !links.is_empty() && links.iter().all(|l| dead(&l.condition))
}

fn walk(b: &Block, condition: &str, out: &mut Vec<SourceLink>) {
    for s in &b.subs {
        let name = s.name.trim().to_ascii_lowercase();
        let get_i = |k: &str| s.block.get(&[k]).map(c_atoi);
        let get_f = |k: &str| s.block.get(&[k]).map(c_atof);
        let link = match name.as_str() {
            "spawninfo" => Some(SourceLink {
                condition: condition.into(),
                kind: LinkKind::Spawn,
                group: get_i("spawngroup").and_then(|g| usize::try_from(g).ok()),
                ratio: get_f("spawnratio").unwrap_or(0.0),
            }),
            "packinfo" => Some(SourceLink {
                condition: condition.into(),
                kind: LinkKind::Pack,
                group: get_i("group").and_then(|g| usize::try_from(g).ok()),
                ratio: get_f("ratio").unwrap_or(0.0),
            }),
            "spawngroup" => Some(SourceLink {
                condition: condition.into(),
                kind: LinkKind::InlineSpawn,
                group: None,
                ratio: 1.0,
            }),
            "packgroup" => Some(SourceLink {
                condition: condition.into(),
                kind: LinkKind::InlinePack,
                group: None,
                ratio: 1.0,
            }),
            _ => None,
        };
        if let Some(l) = link {
            out.push(l);
        } else if s.name.contains("overwrite") || s.name.contains("addition") {
            let header = s.name.trim();
            let inner = if condition.is_empty() {
                header.to_string()
            } else {
                format!("{condition} / {header}")
            };
            walk(&s.block, &inner, out);
        }
    }
}

/// A hunt in which no area or time condition applies; `picked` decides the
/// slot conditions.
fn general(picked: Bits) -> Hunt {
    // Area 0 matches no `area` condition and time 255 no `time` one
    // (`mee::applies`).
    Hunt {
        area: Some(0),
        time: u8::MAX,
        picked,
    }
}

/// The block with nothing picked, and with `slot` picked (menu species).
pub(crate) fn contexts(raw: &Block, slot: Option<usize>) -> (Block, Option<Block>) {
    let unpicked = resolve(raw, &general(Bits::NONE));
    let picked = slot
        .filter(|&k| k < Bits::LEN)
        .map(|k| resolve(raw, &general(Bits::bit(k))));
    (unpicked, picked)
}

/// A variant's scores as the source has them (§3.7).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ScoreFacts {
    /// The top-level `basescore` (`S_v`).
    pub base: f64,
    /// Resolved with nothing picked.
    pub unpicked: f64,
    /// Resolved with its species' slot picked.
    pub picked: Option<f64>,
    /// Every conditional block's own `basescore`: `(header, score)`.
    pub conditional: Vec<(String, f64)>,
}

impl ScoreFacts {
    pub(crate) fn read(raw: &Block, unpicked: &Block, picked: Option<&Block>) -> Self {
        let score = |b: &Block| b.get(&["basescore"]).map_or(0.0, |v| f64::from(c_atof(v)));
        let mut conditional = Vec::new();
        conditional_scores(raw, "", &mut conditional);
        Self {
            base: score(raw),
            unpicked: score(unpicked),
            picked: picked.map(score),
            conditional,
        }
    }

    /// Picked and unpicked differ (both should be shown).
    pub fn differs(&self) -> bool {
        self.picked.is_some_and(|p| p != self.unpicked)
    }
}

fn conditional_scores(b: &Block, condition: &str, out: &mut Vec<(String, f64)>) {
    for s in &b.subs {
        if !(s.name.contains("overwrite") || s.name.contains("addition")) {
            continue;
        }
        let header = if condition.is_empty() {
            s.name.trim().to_string()
        } else {
            format!("{condition} / {}", s.name.trim())
        };
        if let Some(v) = s.block.get(&["basescore"]) {
            out.push((header.clone(), f64::from(c_atof(v))));
        }
        conditional_scores(&s.block, &header, out);
    }
}

/// One area and time of day, and whether the source's tables spawn the
/// variant there with nothing picked and with its slot picked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    pub area: u32,
    /// 0 dawn, 1 day, 2 night.
    pub time: u8,
    pub unpicked: bool,
    pub picked: bool,
}

/// Reads the dialect's tables once per hunt context.
pub(crate) struct Eligibility<'a> {
    res: &'a ResTxt,
    areas: &'a [u32],
    dialect: bool,
    cache: HashMap<(u32, u8, Option<usize>), Tables>,
}

impl<'a> Eligibility<'a> {
    pub fn new(res: &'a ResTxt, areas: &'a [u32], dialect: bool) -> Self {
        Self {
            res,
            areas,
            dialect,
            cache: HashMap::new(),
        }
    }

    fn active(&mut self, area: u32, time: u8, slot: Option<usize>, index: usize) -> bool {
        let res = self.res;
        let t = self.cache.entry((area, time, slot)).or_insert_with(|| {
            Tables::read(
                res,
                &Hunt {
                    area: Some(area),
                    time,
                    picked: slot
                        .filter(|&k| k < Bits::LEN)
                        .map_or(Bits::NONE, Bits::bit),
                },
            )
        });
        spawns(t, index)
    }

    /// `None` for a game without spawn tables or a character without links
    /// (both placed the original way, on any map).
    pub fn cells(&mut self, index: usize, raw: &Block, slot: Option<usize>) -> Option<Vec<Cell>> {
        if !self.dialect || !c2_formats::mee::has_spawns(raw) {
            return None;
        }
        let mut out = Vec::new();
        for &area in self.areas {
            for time in 0..3u8 {
                let unpicked = self.active(area, time, None, index);
                let picked = slot.is_some_and(|k| self.active(area, time, Some(k), index));
                out.push(Cell {
                    area,
                    time,
                    unpicked,
                    picked,
                });
            }
        }
        Some(out)
    }
}

/// Whether character `i` has a live link in `t`, as `Herd::place_mee`
/// places: a positive ratio to a spawn group that can spawn something, or a
/// pack type that can, where it is the leader (a pack type's first member,
/// whatever its ratio) or a member with a positive ratio.
fn spawns(t: &Tables, i: usize) -> bool {
    let Some(c) = t.characters.get(i) else {
        return false;
    };
    let group_live = |g: usize| t.spawn_groups.get(g).is_some_and(|g| g.max.max(g.min) > 0);
    let leader = |group: usize| {
        t.characters
            .iter()
            .position(|o| o.packs.iter().any(|p| p.group == group))
    };
    c.spawn.iter().any(|l| l.ratio > 0.0 && group_live(l.group))
        || c.packs.iter().any(|p| {
            (p.ratio > 0.0 || leader(p.group) == Some(i))
                && t.pack_groups.get(p.group).is_some_and(|pg| {
                    pg.max.max(pg.min) > 0
                        && pg
                            .spawn
                            .iter()
                            .any(|l| l.ratio > 0.0 && group_live(l.group))
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(text: &str) -> Block {
        let res = ResTxt::parse(&format!("characters {{\n{{\n{text}\n}}\n}}\n"))
            .unwrap_or_else(|e| panic!("{e}"));
        res.section("characters")
            .and_then(|s| s.blocks.first().cloned())
            .unwrap_or_default()
    }

    #[test]
    fn links_keep_their_conditions() {
        let b = block(
            " ai = 10\n spawninfo{\n spawngroup = 6\n spawnratio = 1\n }\n\
             overwrite char4 {\n basescore = 20\n packinfo{\n group = 2\n ratio = 0.5\n }\n }\n",
        );
        let l = links(&b);
        assert_eq!(l.len(), 2);
        assert_eq!(
            (l[0].kind, l[0].group, l[0].condition.as_str()),
            (LinkKind::Spawn, Some(6), "")
        );
        assert_eq!(
            (l[1].kind, l[1].group, l[1].condition.as_str(), l[1].ratio),
            (LinkKind::Pack, Some(2), "overwrite char4", 0.5)
        );
    }

    #[test]
    fn scores_per_context() {
        let b = block(
            " ai = 10\n callNo = 4\n basescore = 14\n overwrite char4 {\n basescore = 20\n }\n\
             overwrite area2 {\n basescore = 99\n }\n",
        );
        let (u, p) = contexts(&b, Some(4));
        let s = ScoreFacts::read(&b, &u, p.as_ref());
        assert_eq!((s.base, s.unpicked, s.picked), (14.0, 14.0, Some(20.0)));
        assert!(s.differs());
        assert_eq!(
            s.conditional,
            [
                ("overwrite char4".to_string(), 20.0),
                ("overwrite area2".to_string(), 99.0)
            ]
        );
    }
}
