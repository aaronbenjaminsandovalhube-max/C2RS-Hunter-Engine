//! Add-on weapons over a combined game (C2).
//!
//! An add-on is written against the base game (ADDON-FULLRES, C1): its
//! `_RES.TXT` weapon `k` (from 0) is the base's weapon `k` where the base has
//! one, and its `MENU/PICS/WEAPON<k+1>.TGA` and `MENU/TXT/WEAPON<k+1>.TXT`
//! were drawn for it. A combined game appends each standalone's weapons
//! after the base's, so past the base those numbers are another source's
//! weapons. Diffed against the combined `_RES.TXT`, Map Ambient Demo 2's
//! Speargun (its weapon 7) replaced Fallen Kings' Camo Pistol, or Genesis
//! Redux's Rifle, by position, and its weapon 7 menu files were laid over
//! that weapon's.
//!
//! What identifies a weapon where:
//! - `_RES.TXT` weapon `k` (from 0) is what a hunt loads, and menu weapon `k`
//!   (`_MENU.TXT`'s `k`-th `weapons` block and `k`-th `weapon` price) picks
//!   it: the two lists stay in step.
//! - `MENU/PICS/WEAPON<n>.TGA` and `MENU/TXT/WEAPON<n>.TXT` are menu weapon
//!   `n - 1`'s picture and text (numbered from 1).
//! - Everything else is named by the block: `file` (the model, its
//!   animations and sounds), `pic` / `pic1` (the `BULLETn.TGA` ammunition
//!   icon: its number is part of a name, not a weapon index), `picc`,
//!   `bModel`. A standalone's weapon files are under its slug in the
//!   combined game (`<slug>_bullet6.tga`), so an add-on's can only meet the
//!   base's (its own intended replacements) or another add-on's (a file
//!   conflict, in the merge report).
//!
//! So an add-on's weapons are diffed against the base game's own weapons
//! only, the first `base` of the merged game (`BuildOptions::base_weapons`):
//! - a weapon with a base weapon's name, or in a base position it does not
//!   name elsewhere, changes that base weapon, as before;
//! - any other is an addition, appended: never a positional replacement of
//!   a standalone's weapon, whatever its name. Two add-ons' additions of one
//!   name are one weapon, as for characters (the later wins, reported);
//! - the add-on's numbered menu weapon files past the base follow its
//!   additions to where the merge appends them, or are left out (reported);
//! - its menu entry is appended by C1 (`crate::menu_merge`) at that same
//!   position, only when its own `_MENU.TXT` lists it.
//!
//! A condition of an add-on's weapon that names a map past the base game's
//! is made inert over standalones, as their maps follow the base's (as for
//! the area table, C5-C).
//!
//! Weapons are not renamed: combined games already hold same-named weapons
//! (Genesis Redux's Rifle beside the base's), which recipes tell apart as
//! `Name #2`; an addition comes after them, so no existing `#n` moves.

use c2_formats::res_txt::{Block, ResTxt, Section};
use c2_vfs::{key, Vfs};

use crate::pack::ModSource;
use crate::res_merge::{block_changes, block_id, Change, Merged};
use crate::standalone::bound_conditions;

fn is_weapons(section: &str) -> bool {
    section.eq_ignore_ascii_case("weapons")
}

fn weapon_change(c: &Change) -> bool {
    matches!(c, Change::Add { section, .. } | Change::Modify { section, .. } if is_weapons(section))
}

/// A block's name as written, for notes.
fn label(b: &Block) -> String {
    b.get(&["name"])
        .map(|v| v.trim().trim_matches('\'').trim().to_string())
        .unwrap_or_default()
}

/// The `weapons` section of the add-on's own `_RES.TXT`.
fn own_weapons(m: &ModSource) -> Option<Section> {
    let dir = crate::pack::open_root(&m.root).ok()?;
    let f = dir
        .files()
        .into_iter()
        .find(|f| key(f) == crate::detect::RES_TXT)?;
    let res = crate::detect::read_res(&dir.read(&f).ok()?).ok()?;
    res.sections.into_iter().find(|s| is_weapons(&s.name))
}

/// [`reread`], then the conditions of what `m` adds or changes kept to the
/// base game's maps when other games' come after them (`areas`: the base's
/// count; `None`: every map is the add-on's to name).
pub(crate) fn bound(
    m: &mut ModSource,
    merged: &ResTxt,
    base: usize,
    areas: Option<usize>,
    notes: &mut Vec<String>,
) {
    reread(m, merged, base, notes);
    let Some(areas) = areas.and_then(|a| u32::try_from(a).ok()) else {
        return;
    };
    let id = &m.manifest.info.id;
    for c in &mut m.res_changes {
        let (Change::Add { section, block } | Change::Modify { section, block, .. }) = c else {
            continue;
        };
        if !is_weapons(section) {
            continue;
        }
        let stray = bound_conditions(block, areas, None);
        if !stray.is_empty() {
            notes.push(format!(
                "`{id}`: weapon '{}' has conditions for {}, past the base game's {areas} areas, which are other games' maps here: made inert",
                label(block),
                stray.join(", ")
            ));
        }
    }
    // The additions are found again by their blocks ([`placements`]).
    for (b, _) in &mut m.weapon_own {
        bound_conditions(b, areas, None);
    }
}

/// Re-reads add-on `m`'s weapon changes against the base game's own
/// weapons, the first `base` of `merged` (the game the add-ons go over), and
/// records each addition's index in the add-on ([`ModSource::weapon_own`]).
/// Without its own `_RES.TXT` (a loose add-on), a change to a weapon past
/// the base becomes an addition and its index stays unknown.
fn reread(m: &mut ModSource, merged: &ResTxt, base: usize, notes: &mut Vec<String>) {
    let at: Vec<usize> = m
        .res_changes
        .iter()
        .enumerate()
        .filter(|(_, c)| weapon_change(c))
        .map(|(i, _)| i)
        .collect();
    let Some(&first) = at.first() else {
        return;
    };
    let section = merged.sections.iter().find(|s| is_weapons(&s.name));
    let combined: &[Block] = section.map_or(&[], |s| &s.blocks);
    let base = base.min(combined.len());
    let id = m.manifest.info.id.clone();
    let says = |b: &Block, k: usize| {
        combined.get(k).filter(|_| k >= base).map(|there| {
            format!(
                "`{id}`: weapon '{}' (its weapon {}) is added as a new weapon, not over weapon {} here ('{}', another source's)",
                label(b),
                k + 1,
                k + 1,
                label(there)
            )
        })
    };
    // Its own weapons, if they are what its changes were read from.
    let own = (!m.is_loose())
        .then(|| own_weapons(m))
        .flatten()
        .filter(|s| {
            at.iter().all(|&i| match &m.res_changes[i] {
                Change::Add { block, .. } | Change::Modify { block, .. } => {
                    s.blocks.contains(block)
                }
                Change::Entry { .. } => true,
            })
        });
    let Some(ms) = own else {
        for &i in &at {
            if let Change::Modify {
                section,
                index,
                block,
                ..
            } = &m.res_changes[i]
            {
                if *index >= base {
                    notes.extend(says(block, *index));
                    m.res_changes[i] = Change::Add {
                        section: section.clone(),
                        block: block.clone(),
                    };
                }
            }
        }
        return;
    };
    let vs = Section {
        name: section.map_or_else(|| "weapons".into(), |s| s.name.clone()),
        blocks: combined[..base].to_vec(),
        entries: Vec::new(),
        subs: Vec::new(),
    };
    let new = block_changes(&vs, &ms);
    m.weapon_own.clear();
    for (k, c) in &new {
        if let Change::Add { block, .. } = c {
            notes.extend(says(block, *k));
            m.weapon_own.push((block.clone(), *k));
        }
    }
    let mut out = Vec::with_capacity(m.res_changes.len());
    for (i, c) in std::mem::take(&mut m.res_changes).into_iter().enumerate() {
        if i == first {
            out.extend(new.iter().map(|(_, c)| c.clone()));
        }
        if !weapon_change(&c) {
            out.push(c);
        }
    }
    m.res_changes = out;
}

/// Where one weapon addition went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Placed {
    /// The add-on.
    pub id: String,
    /// Its index in the add-on's own `_RES.TXT`, if known.
    pub own: Option<usize>,
    /// Its index in the merged game.
    pub at: usize,
}

/// Each weapon addition of `merged` (the merge of `mods`' changes), with
/// its index in its add-on. An addition two add-ons share is listed for
/// both, at one index.
pub(crate) fn placements(merged: &Merged, mods: &[ModSource]) -> Vec<Placed> {
    let mut used: Vec<Vec<bool>> = mods
        .iter()
        .map(|m| vec![false; m.weapon_own.len()])
        .collect();
    let mut out = Vec::new();
    for ((id, c), at) in merged.applied.iter().zip(&merged.placed) {
        let (Change::Add { section, block }, Some(at)) = (c, at) else {
            continue;
        };
        if !is_weapons(section) {
            continue;
        }
        let own = mods
            .iter()
            .position(|m| &m.manifest.info.id == id)
            .and_then(|mi| {
                let j = mods[mi]
                    .weapon_own
                    .iter()
                    .enumerate()
                    .position(|(j, (b, _))| !used[mi][j] && b == block)?;
                used[mi][j] = true;
                Some(mods[mi].weapon_own[j].1)
            });
        out.push(Placed {
            id: id.clone(),
            own,
            at: *at,
        });
    }
    out
}

/// Where add-on `id`'s weapon `own` (its index) went, if it was added.
pub(crate) fn placed_at(places: &[Placed], id: &str, own: usize) -> Option<usize> {
    places
        .iter()
        .find(|p| p.id == id && p.own == Some(own))
        .map(|p| p.at)
}

/// A menu weapon file's number: `MENU/PICS/WEAPON7.TGA` -> 7.
fn menu_weapon_number(path: &str) -> Option<usize> {
    if !key(path).starts_with("huntdat/menu/") {
        return None;
    }
    let name = path.rsplit('/').next()?;
    match crate::loose::numbered(name)? {
        (p, n) if p.eq_ignore_ascii_case("weapon") && n >= 1 => Some(n),
        _ => None,
    }
}

/// Moves each add-on's numbered menu weapon files past the base's `base`
/// weapons to the number its weapon of that number has in the merged game,
/// or leaves them out when it added none: they would show over another
/// source's weapon. Loose add-ons are numbered by `pack::assign_slots`.
pub(crate) fn place_files(
    mods: &mut [ModSource],
    places: &[Placed],
    base: usize,
    notes: &mut Vec<String>,
) {
    for m in mods.iter_mut().filter(|m| !m.is_loose()) {
        let id = m.manifest.info.id.clone();
        let mut keep = Vec::with_capacity(m.files.len());
        for f in std::mem::take(&mut m.files) {
            let Some(n) = menu_weapon_number(&f).filter(|&n| n > base) else {
                keep.push(f);
                continue;
            };
            let (dir, name) = f.rsplit_once('/').unwrap_or(("", f.as_str()));
            let to = placed_at(places, &id, n - 1)
                .filter(|&p| p + 1 != n)
                .and_then(|p| crate::pack::renumber(name, &["weapon"], n, p + 1).map(|r| (p, r)));
            match (placed_at(places, &id, n - 1), to) {
                (Some(_), None) => keep.push(f),
                (Some(_), Some((p, new))) => {
                    let to = if dir.is_empty() {
                        new
                    } else {
                        format!("{dir}/{new}")
                    };
                    notes.push(format!(
                        "`{id}`: `{f}` is `{to}` (its weapon {n} is weapon {} here)",
                        p + 1
                    ));
                    m.moved.push((to.clone(), f.clone()));
                    keep.push(to);
                }
                (None, _) => notes.push(format!(
                    "`{id}`: `{f}` left out: its weapon {n} is not added as a new weapon, and weapon {n} here is another's"
                )),
            }
        }
        m.files = keep;
    }
}

/// Keys of a weapon block that name a file in `HUNTDAT/WEAPONS`.
const FILE_KEYS: [&str; 5] = ["file", "pic", "pic1", "picc", "bmodel"];

fn files_of(b: &Block, out: &mut Vec<(String, String)>) {
    for e in &b.entries {
        let k = e.key.to_ascii_lowercase();
        if FILE_KEYS.contains(&k.as_str()) {
            let v = e.value.trim().trim_matches('\'').trim().replace('\\', "/");
            if !v.is_empty() && !out.iter().any(|(_, f)| f.eq_ignore_ascii_case(&v)) {
                out.push((e.key.clone(), v));
            }
        }
    }
    for s in &b.subs {
        files_of(&s.block, out);
    }
}

/// After the merge: each add-on weapon (added or changed) whose files are
/// in neither the game nor an add-on, and each added weapon whose menu
/// entry (`menu`: the merged menu, when the game has one) is not that
/// weapon.
pub(crate) fn check(merged: &Merged, menu: Option<&ResTxt>, vfs: &Vfs, notes: &mut Vec<String>) {
    let weapons: &[Block] = merged
        .res
        .sections
        .iter()
        .find(|s| is_weapons(&s.name))
        .map_or(&[], |s| &s.blocks);
    let listed: &[Block] = menu
        .and_then(|m| m.sections.iter().find(|s| is_weapons(&s.name)))
        .map_or(&[], |s| &s.blocks);
    let mut seen = Vec::new();
    for ((id, c), at) in merged.applied.iter().zip(&merged.placed) {
        let (Change::Add { section, .. } | Change::Modify { section, .. }, Some(at)) = (c, at)
        else {
            continue;
        };
        if !is_weapons(section) || seen.contains(at) {
            continue;
        }
        seen.push(*at);
        // The block that won there (a later add-on may have replaced it).
        let Some(b) = weapons.get(*at) else { continue };
        let mut files = Vec::new();
        files_of(b, &mut files);
        for (k, f) in files {
            if vfs.resolve(&key(&format!("HUNTDAT/WEAPONS/{f}"))).is_none() {
                notes.push(format!(
                    "weapon {} '{}' (`{id}`): its `{k}` file `{f}` is in neither the game nor an add-on",
                    at + 1,
                    label(b)
                ));
            }
        }
        if matches!(c, Change::Add { .. }) {
            if let Some(entry) = listed.get(*at) {
                if block_id(entry) != block_id(b) {
                    notes.push(format!(
                        "weapon {}: the menu lists '{}' where `_RES.TXT` has '{}' (`{id}`'s addition)",
                        at + 1,
                        label(entry),
                        label(b)
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "weapon_merge_tests.rs"]
mod tests;
