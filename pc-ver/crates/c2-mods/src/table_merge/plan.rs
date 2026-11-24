//! The per-add-on group maps and what they append and replace.

use c2_formats::res_txt::{Block, ResTxt, Sub};

use super::{
    append_groups, conflict, groups, links, own_res, replace_group, rewrite, same_block,
    table_sections, Layout, Link, View, LINKS,
};
use crate::pack::ModSource;
use crate::res_merge::{Change, Conflict};

/// One link of an add-on's character: the number its own file gave and the
/// combined game's (`None`: omitted).
pub(crate) type LinkRec = (Link, i64, Option<usize>);

/// What is known of one add-on's tables.
pub(crate) struct ModTables {
    /// Its own `_RES.TXT`: what its numbers mean.
    pub own: ResTxt,
}

/// The tables of the add-ons over one game.
pub(crate) struct Plan {
    /// The add-ons' ids, in order.
    pub ids: Vec<String>,
    /// Parallel to the add-ons; `None` for one with no `_RES.TXT` of its own
    /// to read (loose, imported).
    pub mods: Vec<Option<ModTables>>,
    /// Appended groups per kind in order, with the add-on that brought each;
    /// the first is at combined index `combined[kind]`.
    pub appended: [Vec<(Sub, usize)>; 3],
    /// Base groups an add-on changes: kind, index, group, add-on. One entry
    /// per group; a later add-on's replaces an earlier one's.
    pub modified: Vec<(Link, usize, Sub, usize)>,
    /// Groups of the game before the add-ons (the base's, each standalone's),
    /// plus the empty ones reserved (`pad`).
    pub combined: [usize; 3],
    /// Empty trophy groups kept ahead of the add-ons' (see [`Plan::new`]).
    pub pad: usize,
    /// Each add-on character block as written into the changes, with its
    /// links.
    pub translated: Vec<(usize, Block, Vec<LinkRec>)>,
    pub conflicts: Vec<Conflict>,
    /// Pack group links omitted from appended or changed groups.
    pub notes: Vec<String>,
}

impl Plan {
    /// Reads each add-on's tables against the base game's first
    /// `layout.base` groups of `game` and translates its characters' links.
    pub(crate) fn new(mods: &mut [ModSource], game: &ResTxt, layout: &Layout) -> Plan {
        let view = View::of(game);
        let mut plan = Plan {
            ids: mods.iter().map(|m| m.manifest.info.id.clone()).collect(),
            mods: Vec::new(),
            appended: [Vec::new(), Vec::new(), Vec::new()],
            modified: Vec::new(),
            combined: LINKS.map(|l| view.len(l)),
            pad: 0,
            translated: Vec::new(),
            conflicts: Vec::new(),
            notes: Vec::new(),
        };
        // A combined standalone's `tropgroup` numbers are its own (its
        // trophy table is not carried: C5-B), so they point past the
        // game's groups. Groups appended there would be taken for theirs:
        // empty groups (no spot, as a missing one) hold those numbers.
        let reserve = game
            .section("characters")
            .into_iter()
            .flat_map(|s| &s.blocks)
            .flat_map(links)
            .filter(|(l, _)| *l == Link::Trophy)
            .filter_map(|(_, v)| usize::try_from(v).ok())
            .max()
            .map_or(0, |m| m + 1);
        let mut padded = false;
        for (mi, m) in mods.iter_mut().enumerate() {
            let Some(own) = own_res(m) else {
                plan.mods.push(None);
                continue;
            };
            let mut map: [Vec<Option<usize>>; 3] = [Vec::new(), Vec::new(), Vec::new()];
            for l in LINKS {
                let nb = layout.base[l.idx()].min(view.len(l));
                if table_sections(&own, l).is_empty() {
                    // No table of its own: its numbers are the base's.
                    map[l.idx()] = (0..nb).map(Some).collect();
                    continue;
                }
                let mut this: Vec<Option<usize>> = Vec::new();
                for (j, og) in groups(&own, l).into_iter().enumerate() {
                    let mut sub = og.clone();
                    // A pack group's spawn links follow the spawn map.
                    rewrite(&mut sub.block, &mut |k, v| match k {
                        Link::Spawn => {
                            let to = usize::try_from(v)
                                .ok()
                                .and_then(|v| map[Link::Spawn.idx()].get(v).copied().flatten());
                            if to.is_none() {
                                plan.notes.push(format!(
                                    "`{}`: its {} {j} links to spawn group {v}, which its game does not have: link omitted",
                                    plan.ids[mi],
                                    l.table().1
                                ));
                            }
                            to
                        }
                        _ => usize::try_from(v).ok(),
                    });
                    if j < nb {
                        if !same_block(&sub.block, &view.0[l.idx()][j].block) {
                            plan.modify(l, j, sub, mi);
                        }
                        this.push(Some(j));
                    } else {
                        if l == Link::Trophy && !padded {
                            padded = true;
                            plan.pad = reserve.saturating_sub(plan.combined[l.idx()]);
                            plan.combined[l.idx()] += plan.pad;
                        }
                        let at = plan.combined[l.idx()] + plan.appended[l.idx()].len();
                        plan.appended[l.idx()].push((sub, mi));
                        this.push(Some(at));
                    }
                }
                map[l.idx()] = this;
            }
            for c in &mut m.res_changes {
                let (Change::Add { section, block } | Change::Modify { section, block, .. }) = c
                else {
                    continue;
                };
                if !section.eq_ignore_ascii_case("characters") {
                    continue;
                }
                let mut recs: Vec<LinkRec> = Vec::new();
                rewrite(block, &mut |l, v| {
                    let to = usize::try_from(v)
                        .ok()
                        .and_then(|v| map[l.idx()].get(v).copied().flatten());
                    recs.push((l, v, to));
                    to
                });
                plan.translated.push((mi, block.clone(), recs));
            }
            plan.mods.push(Some(ModTables { own }));
        }
        plan
    }

    /// Records that add-on `mi` changes base group `j`: a different change
    /// by an earlier add-on is a conflict and the later one wins.
    fn modify(&mut self, l: Link, j: usize, sub: Sub, mi: usize) {
        let Some(p) = self
            .modified
            .iter_mut()
            .find(|(k, g, _, _)| *k == l && *g == j)
        else {
            self.modified.push((l, j, sub, mi));
            return;
        };
        if p.3 != mi && !same_block(&p.2.block, &sub.block) {
            let (prev, now) = (self.ids[p.3].clone(), self.ids[mi].clone());
            let c = conflict(l, j, &prev, &now);
            match self
                .conflicts
                .iter_mut()
                .find(|k| k.section == c.section && k.what == c.what)
            {
                Some(k) => {
                    if !k.mods.contains(&now) {
                        k.mods.push(now);
                    }
                }
                None => self.conflicts.push(c),
            }
        }
        p.2 = sub;
        p.3 = mi;
    }

    /// Writes the changed and appended groups into the merged game.
    pub(crate) fn apply(&self, res: &mut ResTxt) {
        for (l, j, sub, _) in &self.modified {
            replace_group(res, *l, *j, sub);
        }
        for l in LINKS {
            let empty = if l == Link::Trophy { self.pad } else { 0 };
            let add = (0..empty)
                .map(|_| Sub {
                    name: "trophygroup".into(),
                    at: 0,
                    block: Block::default(),
                })
                .chain(self.appended[l.idx()].iter().map(|(s, _)| s.clone()))
                .collect();
            append_groups(res, l, add);
        }
    }
}
