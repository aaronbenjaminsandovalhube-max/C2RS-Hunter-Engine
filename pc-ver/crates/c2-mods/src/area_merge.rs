//! Area tables over a combined game (C5-C).
//!
//! The engine reads an `areatable` by position: its n-th block holds what
//! area n has (trees, snow, the survival spot; `mee::Tables::read`). Blocks
//! carry no name or number, so nothing but their place says which map they
//! belong to, and a block that lands at another place silently dresses
//! another map.
//!
//! In a combined game the base's areas come first, then each standalone's
//! kept areas in order (`standalone::Placed::areas`), so:
//! - a standalone's block for its area `n` is written at the combined
//!   index of the area it became ([`carry`]);
//! - an add-on was made for the base game's areas only: its block `i`
//!   belongs to its own map `i + 1`, which in a combined game is a
//!   standalone's map once `i` is past the base's areas, and is left out
//!   there ([`bound`]). Over a base alone, blocks past the base's areas are
//!   the add-on's own maps and are appended as ever.

use c2_formats::res_txt::{Block, ResTxt, Section};

use crate::res_merge::Change;

fn is_table(s: &Section) -> bool {
    s.name.eq_ignore_ascii_case("areatable")
}

/// The table the engine ends up reading: the last `areatable` section.
fn table(res: &ResTxt) -> Option<&Section> {
    res.sections.iter().rfind(|s| is_table(s))
}

/// The game's `areatable`, made ahead of the characters when there is none.
fn table_mut(res: &mut ResTxt) -> &mut Section {
    let at = match res.sections.iter().rposition(is_table) {
        Some(i) => i,
        None => {
            let at = res
                .sections
                .iter()
                .position(|s| s.name.eq_ignore_ascii_case("characters"))
                .unwrap_or(res.sections.len());
            res.sections.insert(
                at,
                Section {
                    name: "areatable".into(),
                    blocks: Vec::new(),
                    entries: Vec::new(),
                    subs: Vec::new(),
                },
            );
            at
        }
    };
    &mut res.sections[at]
}

/// Writes the blocks `own` (a standalone's `_RES.TXT`) gives its kept
/// areas `kept` (its own numbers, from 1) into `res` after the first `a0`
/// areas, in the order the areas were numbered. An area its table has no
/// block for gets an empty one (as the engine reads a missing block).
/// Returns a report line, empty when nothing was carried.
pub(crate) fn carry(res: &mut ResTxt, own: &ResTxt, kept: &[u32], a0: usize, name: &str) -> String {
    let Some(src) = table(own).map(|s| s.blocks.clone()) else {
        return String::new();
    };
    let blocks: Vec<Block> = kept
        .iter()
        .map(|&n| {
            (n as usize)
                .checked_sub(1)
                .and_then(|i| src.get(i))
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    let have = kept
        .iter()
        .filter(|&&n| (n as usize).checked_sub(1).is_some_and(|i| i < src.len()))
        .count();
    if have == 0 {
        return String::new();
    }
    let mut line = format!(
        "- **{name}**: area table: {have} block(s) written for areas {}–{}",
        a0 + 1,
        a0 + kept.len()
    );
    let t = table_mut(res);
    if t.blocks.len() > a0 {
        line += &format!(
            "; the {} block(s) the table already had past area {a0} named no area and were dropped",
            t.blocks.len() - a0
        );
        t.blocks.truncate(a0);
    }
    // Areas of earlier games with no block of their own keep their place.
    t.blocks.resize(a0, Block::default());
    t.blocks.extend(blocks);
    let left: Vec<String> = (1..=src.len() as u32)
        .filter(|n| !kept.contains(n))
        .map(|n| n.to_string())
        .collect();
    if !left.is_empty() {
        line += &format!(
            "; its blocks for areas {} are for maps the combined game does not have: left out",
            left.join(", ")
        );
    }
    line + "\n"
}

/// Drops an add-on's `areatable` changes that name a standalone's area:
/// `base_areas` is the number of areas the add-ons were made for, `None`
/// when the game is the base alone (every block is the add-on's own).
/// `vanilla` is the game the changes were read against.
pub(crate) fn bound(
    changes: &mut [(String, Vec<Change>)],
    vanilla: &ResTxt,
    base_areas: Option<usize>,
    notes: &mut Vec<String>,
) {
    let Some(base) = base_areas else { return };
    let have = table(vanilla).map_or(0, |s| s.blocks.len());
    for (m, cs) in changes.iter_mut() {
        let mut adds = 0;
        let mut left = Vec::new();
        cs.retain(|c| {
            let at = match c {
                Change::Modify { section, index, .. }
                    if section.eq_ignore_ascii_case("areatable") =>
                {
                    *index
                }
                Change::Add { section, .. } if section.eq_ignore_ascii_case("areatable") => {
                    adds += 1;
                    have + adds - 1
                }
                _ => return true,
            };
            if at < base {
                return true;
            }
            left.push(at + 1);
            false
        });
        if !left.is_empty() {
            let list: Vec<String> = left.iter().map(usize::to_string).collect();
            notes.push(format!(
                "`{m}`: `_RES.TXT` area table blocks for its areas {} left out: past the base game's {base} areas, those places are other games' maps here",
                list.join(", ")
            ));
        }
    }
}
