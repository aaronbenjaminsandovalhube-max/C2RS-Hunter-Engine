//! Add-on spawn, pack and trophy tables over a combined game (C5-A).
//!
//! `spawntable { spawngroup { .. } }`, `packtable { packgroup { .. } }` and
//! `trophytable { trophygroup { .. } }` are nameless nested blocks
//! (`Section::subs`), numbered by position. Characters point at them by
//! number: `spawninfo { spawngroup = n }`, `packinfo { group = n }`,
//! `tropgroup = n`, and a pack group holds `spawninfo` links of its own.
//! [`crate::res_merge::diff`] reads blocks and entries only, so an add-on's
//! tables were dropped while its characters kept their numbers: a valid
//! index into another source's group (Map Ambient Demo 2's Velociraptor
//! pack became a Fallen Kings or Genesis Redux pack).
//!
//! An add-on is written against the base game, so its group `j` is the
//! base's group `j` where the base has one. Over a combined game the first
//! groups are the base's and each standalone's follow (spawn and pack:
//! [`Layout`]); past the base those numbers belong to another source. So,
//! per add-on and kind of group:
//! - a group equal to the base's keeps its index;
//! - a group that differs from the base's replaces it (an intended change,
//!   whole-group: two add-ons changing one group differently conflict and
//!   the later wins, reported);
//! - a group past the base's is appended after every group the combine and
//!   earlier add-ons made, and its characters' links are translated by an
//!   explicit own-index to combined-index map; nested `spawninfo` links of
//!   pack groups likewise;
//! - a link to a group its own game does not have is omitted (the engine
//!   ignores it as well), with a note: never left to land on another
//!   source's group.
//!
//! Only group numbers move. Conditional headers (`overwrite char2 area1`),
//! `callNo`, `fearCall`, `dontFear`, `charN` and `menuSlot` are not
//! group references and are never touched. Trophy tables of standalones
//! are not carried by the combine (C5-B) and area tables stay keyed
//! as before (C5-C): this module changes neither.
//!
//! [`Plan::check`] classifies every link of the merged game: valid (its
//! target is what its source meant), dangling, pointing at another source's
//! group, or ambiguous (no provenance to say).

use std::collections::HashMap;
use std::ops::Range;

use c2_formats::res_txt::{c_atoi, Block, ResTxt, Section, Sub};

use crate::pack::ModSource;
use crate::res_merge::{Change, Conflict, Merged};

/// One kind of group link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Link {
    /// `spawninfo { spawngroup = n }`.
    Spawn,
    /// `packinfo { group = n }`.
    Pack,
    /// `tropgroup = n`.
    Trophy,
}

pub(crate) const LINKS: [Link; 3] = [Link::Spawn, Link::Pack, Link::Trophy];

impl Link {
    pub(crate) fn idx(self) -> usize {
        self as usize
    }

    /// The section and the nested block that make one group.
    fn table(self) -> (&'static str, &'static str) {
        match self {
            Link::Spawn => ("spawntable", "spawngroup"),
            Link::Pack => ("packtable", "packgroup"),
            Link::Trophy => ("trophytable", "trophygroup"),
        }
    }

    /// How a note names the link.
    pub fn word(self) -> &'static str {
        match self {
            Link::Spawn => "spawninfo spawngroup",
            Link::Pack => "packinfo group",
            Link::Trophy => "tropgroup",
        }
    }
}

/// Where the groups of the game being built over come from: the base
/// game's first, then each combined standalone's (C5 needs it to say whose
/// a group is).
#[derive(Debug, Clone, Default)]
pub struct Layout {
    /// Groups of the base game per [`Link`] (`idx`): the rest of the game's
    /// tables came from standalones or add-ons.
    pub base: [usize; 3],
    /// Characters of the base game.
    pub base_chars: usize,
    /// The combined standalones, in order.
    pub games: Vec<GameLayout>,
}

/// One combined standalone's place in the tables.
#[derive(Debug, Clone, Default)]
pub struct GameLayout {
    /// Its recipe source ID (or a placeholder).
    pub source: String,
    /// Its spawn and pack groups in the combined game.
    pub groups: [Range<usize>; 2],
    /// Its characters' indices in the combined game.
    pub chars: Vec<usize>,
}

impl Layout {
    /// A game with no standalones: everything is the base's.
    pub fn of(res: &ResTxt) -> Layout {
        Layout {
            base: LINKS.map(|l| groups(res, l).len()),
            base_chars: res.section("characters").map_or(0, |s| s.blocks.len()),
            games: Vec::new(),
        }
    }

    fn owner(&self, l: Link, g: usize, appended: &[(usize, usize)]) -> Owner {
        if g < self.base[l.idx()] {
            return Owner::Base;
        }
        if l != Link::Trophy {
            if let Some(i) = self
                .games
                .iter()
                .position(|x| x.groups[l.idx()].contains(&g))
            {
                return Owner::Game(i);
            }
        }
        match appended.iter().find(|(at, _)| *at == g) {
            Some(&(_, m)) => Owner::AddOn(m),
            None => Owner::Unknown,
        }
    }
}

/// Whose a character or a group is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Owner {
    Base,
    Game(usize),
    AddOn(usize),
    Unknown,
}

// ---- reading and writing tables ---------------------------------------

/// The sections of `res` that hold `l`'s groups, as the engine reads them
/// (`mee::Tables::read`): spawn and pack groups are those of the last such
/// section, trophy groups those of all.
fn table_sections(res: &ResTxt, l: Link) -> Vec<usize> {
    let (table, _) = l.table();
    let all: Vec<usize> = res
        .sections
        .iter()
        .enumerate()
        .filter(|(_, s)| s.name.to_ascii_lowercase().contains(table))
        .map(|(i, _)| i)
        .collect();
    match l {
        Link::Trophy => all,
        _ => all.last().copied().into_iter().collect(),
    }
}

/// `l`'s groups, in number order.
pub(crate) fn groups(res: &ResTxt, l: Link) -> Vec<&Sub> {
    let (_, sub) = l.table();
    table_sections(res, l)
        .into_iter()
        .flat_map(|i| res.sections[i].subs.iter())
        .filter(|s| s.name.to_ascii_lowercase().contains(sub))
        .collect()
}

/// Replaces group `idx` of `l`; false when there is none.
fn replace_group(res: &mut ResTxt, l: Link, idx: usize, new: &Sub) -> bool {
    let (_, sub) = l.table();
    let mut n = 0;
    for i in table_sections(res, l) {
        for s in &mut res.sections[i].subs {
            if s.name.to_ascii_lowercase().contains(sub) {
                if n == idx {
                    s.block = new.block.clone();
                    return true;
                }
                n += 1;
            }
        }
    }
    false
}

/// Appends groups to `l`'s table, making it when the game has none.
fn append_groups(res: &mut ResTxt, l: Link, add: Vec<Sub>) {
    if add.is_empty() {
        return;
    }
    let i = match table_sections(res, l).last() {
        Some(&i) => i,
        None => {
            let sec = Section {
                name: l.table().0.to_string(),
                blocks: Vec::new(),
                entries: Vec::new(),
                subs: Vec::new(),
            };
            // The engine binds `tropgroup` only to the groups read before
            // the character (`mee::Tables::read`), so a new trophy table
            // goes ahead of the characters. Spawn and pack tables are read
            // first whatever their place.
            let at = match l {
                Link::Trophy => res
                    .sections
                    .iter()
                    .position(|s| s.name.to_ascii_lowercase().contains("characters")),
                _ => None,
            }
            .unwrap_or(res.sections.len());
            res.sections.insert(at, sec);
            at
        }
    };
    let sec = &mut res.sections[i];
    let at = sec.entries.len();
    sec.subs.extend(add.into_iter().map(|mut s| {
        s.at = at;
        s
    }));
}

// ---- walking links -----------------------------------------------------

/// Visits every group link under `b`, at any depth (character, conditional
/// override, inline pack group, pack group's own spawn links). `f` gets the
/// kind and the number written (as C `atoi` reads it) and answers the
/// number to write, or `None` to omit the link. Links that carry no group
/// number (an old `spawninfo` that is a group of its own) are not visited.
pub(crate) fn rewrite(b: &mut Block, f: &mut dyn FnMut(Link, i64) -> Option<usize>) {
    let mut e = 0;
    while e < b.entries.len() {
        if b.entries[e].key.eq_ignore_ascii_case("tropgroup") {
            let v = i64::from(c_atoi(&b.entries[e].value));
            match f(Link::Trophy, v) {
                Some(k) => {
                    if k as i64 != v {
                        b.entries[e].value = k.to_string();
                    }
                }
                None => {
                    b.entries.remove(e);
                    for s in &mut b.subs {
                        if s.at > e {
                            s.at -= 1;
                        }
                    }
                    continue;
                }
            }
        }
        e += 1;
    }
    let mut s = 0;
    while s < b.subs.len() {
        let name = b.subs[s].name.trim().to_ascii_lowercase();
        let (link, key) = match name.as_str() {
            "spawninfo" => (Link::Spawn, "spawngroup"),
            "packinfo" => (Link::Pack, "group"),
            _ => {
                rewrite(&mut b.subs[s].block, f);
                s += 1;
                continue;
            }
        };
        let blk = &mut b.subs[s].block;
        let Some(ei) = blk
            .entries
            .iter()
            .rposition(|e| e.key.eq_ignore_ascii_case(key))
        else {
            s += 1;
            continue;
        };
        let v = i64::from(c_atoi(&blk.entries[ei].value));
        match f(link, v) {
            Some(k) => {
                if k as i64 != v {
                    blk.entries[ei].value = k.to_string();
                }
                s += 1;
            }
            None => {
                b.subs.remove(s);
            }
        }
    }
}

/// Every group link under `b`, in walk order.
pub fn links(b: &Block) -> Vec<(Link, i64)> {
    let mut out = Vec::new();
    let mut c = b.clone();
    rewrite(&mut c, &mut |l, v| {
        out.push((l, v));
        usize::try_from(v).ok()
    });
    out
}

// ---- comparing groups --------------------------------------------------

/// The groups a game's links resolve in, by kind.
pub struct View<'a>(pub(crate) [Vec<&'a Sub>; 3]);

impl<'a> View<'a> {
    pub fn of(res: &'a ResTxt) -> View<'a> {
        View(LINKS.map(|l| groups(res, l)))
    }

    pub(crate) fn len(&self, l: Link) -> usize {
        self.0[l.idx()].len()
    }

    /// A group's content with its own links replaced by what they point
    /// at, so groups of two games compare by meaning, not by number.
    pub fn canon(&self, l: Link, g: i64) -> Option<String> {
        self.canon_at(l, g, 0)
    }

    fn canon_at(&self, l: Link, g: i64, depth: u8) -> Option<String> {
        let sub = self.0[l.idx()].get(usize::try_from(g).ok()?)?;
        let mut s = String::new();
        self.block(&sub.block, depth, &mut s);
        Some(s)
    }

    fn block(&self, b: &Block, depth: u8, out: &mut String) {
        for e in &b.entries {
            out.push_str(&format!(
                "{}={};",
                e.key.to_ascii_lowercase(),
                e.value.trim()
            ));
        }
        for s in &b.subs {
            let name = s.name.trim().to_ascii_lowercase();
            let (link, key) = match name.as_str() {
                "spawninfo" => (Some(Link::Spawn), "spawngroup"),
                "packinfo" => (Some(Link::Pack), "group"),
                _ => (None, ""),
            };
            out.push_str(&format!("{name}{{"));
            match link {
                Some(l)
                    if s.block
                        .entries
                        .iter()
                        .any(|e| e.key.eq_ignore_ascii_case(key)) =>
                {
                    for e in &s.block.entries {
                        if !e.key.eq_ignore_ascii_case(key) {
                            out.push_str(&format!(
                                "{}={};",
                                e.key.to_ascii_lowercase(),
                                e.value.trim()
                            ));
                        }
                    }
                    let g = s.block.get(&[key]).map_or(0, |v| i64::from(c_atoi(v)));
                    match (depth < 4)
                        .then(|| self.canon_at(l, g, depth + 1))
                        .flatten()
                    {
                        Some(c) => out.push_str(&format!("->[{c}]")),
                        None => out.push_str("->dangling"),
                    }
                }
                _ => self.block(&s.block, depth, out),
            }
            out.push('}');
        }
    }
}

/// Whether two groups are the same, links aside (they are compared by
/// what they point at, not here).
fn same_block(a: &Block, b: &Block) -> bool {
    let norm = |b: &Block| -> Vec<(String, String)> {
        b.entries
            .iter()
            .map(|e| (e.key.to_ascii_lowercase(), e.value.trim().to_string()))
            .collect()
    };
    norm(a) == norm(b)
        && a.subs.len() == b.subs.len()
        && a.subs.iter().zip(&b.subs).all(|(x, y)| {
            x.name.trim().eq_ignore_ascii_case(y.name.trim()) && same_block(&x.block, &y.block)
        })
}

// ---- what an add-on's own game has --------------------------------------

/// An add-on's own `_RES.TXT`, when it has one.
pub(crate) fn own_res(m: &ModSource) -> Option<ResTxt> {
    if m.is_loose() {
        return None;
    }
    let dir = crate::pack::open_root(&m.root).ok()?;
    let f = dir
        .files()
        .into_iter()
        .find(|f| c2_vfs::key(f) == crate::detect::RES_TXT)?;
    crate::detect::read_res(&dir.read(&f).ok()?).ok()
}

mod check;
mod plan;
pub use check::{Class, Finding, Report};
pub(crate) use plan::Plan;

/// Which merged characters an add-on placed, by merged index.
pub(crate) fn placed_by(merged: &Merged, mods: &[ModSource]) -> HashMap<usize, usize> {
    merged
        .applied
        .iter()
        .zip(&merged.placed)
        .filter_map(|((id, c), at)| match c {
            Change::Add { section, .. } | Change::Modify { section, .. }
                if section.eq_ignore_ascii_case("characters") =>
            {
                let m = mods.iter().position(|m| &m.manifest.info.id == id)?;
                Some(((*at)?, m))
            }
            _ => None,
        })
        .collect()
}

/// Recorded for the report and the tests: a conflict between add-ons over
/// one group.
pub(crate) fn conflict(l: Link, g: usize, a: &str, b: &str) -> Conflict {
    Conflict {
        section: l.table().0.to_string(),
        what: format!("#{g}"),
        mods: vec![a.to_string(), b.to_string()],
    }
}
