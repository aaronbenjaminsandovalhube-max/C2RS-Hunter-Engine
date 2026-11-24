//! The reference check: where every group link of the merged game points,
//! against where its source meant it to.

use std::collections::BTreeMap;

use c2_formats::res_txt::ResTxt;

use super::plan::Plan;
use super::{links, placed_by, table_sections, Layout, Link, Owner, View, LINKS};
use crate::pack::ModSource;
use crate::res_merge::{block_id, Merged};

/// What one link turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    /// Its target is what its source meant.
    Valid,
    /// There is no such group (out of range, or omitted for lack of one).
    Dangling,
    /// A group exists at that number, but it is another source's.
    CrossSource,
    /// Nothing says whose the character is or what it meant.
    Ambiguous,
}

/// A link that is not valid.
#[derive(Debug, Clone)]
pub struct Finding {
    /// Whose character it is (`base`, a combined game's source ID, an
    /// add-on's ID).
    pub source: String,
    pub character: String,
    pub link: Link,
    /// The number the source wrote.
    pub own: i64,
    /// The number in the combined game, if any.
    pub to: Option<usize>,
    pub class: Class,
    /// Whose group it points at (cross-source) or why.
    pub detail: String,
}

/// Every link of the merged game's characters, classified.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub valid: usize,
    pub findings: Vec<Finding>,
}

impl Report {
    pub fn count(&self, c: Class) -> usize {
        if c == Class::Valid {
            return self.valid;
        }
        self.findings.iter().filter(|f| f.class == c).count()
    }

    fn add(&mut self, f: Option<Finding>) {
        match f {
            None => self.valid += 1,
            Some(f) => self.findings.push(f),
        }
    }

    /// One note per source, kind of link and class, with a few examples.
    pub fn notes(&self) -> Vec<String> {
        let mut by: BTreeMap<(String, usize, Class), Vec<&Finding>> = BTreeMap::new();
        for f in &self.findings {
            by.entry((f.source.clone(), f.link.idx(), f.class))
                .or_default()
                .push(f);
        }
        by.into_iter()
            .map(|((source, _, class), fs)| {
                let link = fs[0].link.word();
                let what = match class {
                    Class::Dangling => "point at no group".to_string(),
                    Class::CrossSource => {
                        let mut whose: Vec<&str> = fs.iter().map(|f| f.detail.as_str()).collect();
                        whose.sort_unstable();
                        whose.dedup();
                        format!("point at another source's group ({})", whose.join(", "))
                    }
                    _ => "cannot be attributed to a source (no provenance)".into(),
                };
                let ex: Vec<String> = fs
                    .iter()
                    .take(3)
                    .map(|f| match f.to {
                        Some(to) if to as i64 != f.own => {
                            format!("'{}' {} -> {to}", f.character, f.own)
                        }
                        _ => format!("'{}' {}", f.character, f.own),
                    })
                    .collect();
                format!(
                    "`{source}`: {} `{link}` link(s) {what}, e.g. {}",
                    fs.len(),
                    ex.join(", ")
                )
            })
            .collect()
    }
}

impl Plan {
    /// Classifies every group link of `res`'s characters (the merged game,
    /// tables as built), `game` being the game before the add-ons.
    pub(crate) fn check(
        &self,
        res: &ResTxt,
        game: &ResTxt,
        merged: &Merged,
        mods: &[ModSource],
        layout: &Layout,
    ) -> Report {
        let fin = View::of(res);
        let base = View::of(game);
        let appended: [Vec<(usize, usize)>; 3] = LINKS.map(|l| {
            self.appended[l.idx()]
                .iter()
                .enumerate()
                .map(|(k, (_, mi))| (self.combined[l.idx()] + k, *mi))
                .collect()
        });
        let label = |o: Owner| match o {
            Owner::Base => "base".to_string(),
            Owner::Game(i) => layout.games[i].source.clone(),
            Owner::AddOn(m) => self.ids[m].clone(),
            Owner::Unknown => "unknown".to_string(),
        };
        let by_mod = placed_by(merged, mods);
        let mut out = Report::default();
        let chars: &[_] = res.section("characters").map_or(&[], |s| &s.blocks);
        for (i, b) in chars.iter().enumerate() {
            let name = block_id(b).unwrap_or_else(|| format!("#{i}"));
            let finding = |source: &str, l, own, to, class, detail: String| {
                Some(Finding {
                    source: source.to_string(),
                    character: name.clone(),
                    link: l,
                    own,
                    to,
                    class,
                    detail,
                })
            };
            if let Some(&mi) = by_mod.get(&i) {
                let recs = self
                    .translated
                    .iter()
                    .find(|(m, blk, _)| *m == mi && blk == b)
                    .map(|(_, _, r)| r);
                let (Some(recs), Some(mt)) = (recs, self.mods[mi].as_ref()) else {
                    for (l, v) in links(b) {
                        out.add(finding(
                            &self.ids[mi],
                            l,
                            v,
                            usize::try_from(v).ok(),
                            Class::Ambiguous,
                            "no tables of its own to read".into(),
                        ));
                    }
                    continue;
                };
                let own = View::of(&mt.own);
                for &(l, v, to) in recs {
                    let intended = if table_sections(&mt.own, l).is_empty() {
                        base.canon(l, v)
                            .filter(|_| (v as usize) < layout.base[l.idx()])
                    } else {
                        own.canon(l, v)
                    };
                    let f = match (intended, to) {
                        (None, _) => finding(
                            &self.ids[mi],
                            l,
                            v,
                            to,
                            Class::Dangling,
                            "its own game has no such group".into(),
                        ),
                        (_, None) => {
                            finding(&self.ids[mi], l, v, None, Class::Dangling, "omitted".into())
                        }
                        (Some(want), Some(k)) => match fin.canon(l, k as i64) {
                            None => finding(
                                &self.ids[mi],
                                l,
                                v,
                                to,
                                Class::Dangling,
                                "no such group in the combined game".into(),
                            ),
                            Some(got) if got == want => None,
                            Some(_) => {
                                let o = layout.owner(l, k, &appended[l.idx()]);
                                let changed = self
                                    .modified
                                    .iter()
                                    .any(|(ml, mj, _, _)| *ml == l && *mj == k);
                                if o == Owner::Base && changed {
                                    None
                                } else {
                                    finding(&self.ids[mi], l, v, to, Class::CrossSource, label(o))
                                }
                            }
                        },
                    };
                    out.add(f);
                }
                continue;
            }
            let owner = if i < layout.base_chars {
                Owner::Base
            } else {
                layout
                    .games
                    .iter()
                    .position(|g| g.chars.contains(&i))
                    .map_or(Owner::Unknown, Owner::Game)
            };
            for (l, v) in links(b) {
                let to = usize::try_from(v).ok();
                let f = if owner == Owner::Unknown {
                    finding(
                        "unknown",
                        l,
                        v,
                        to,
                        Class::Ambiguous,
                        "not in the base or a combined game".into(),
                    )
                } else if to.is_none_or(|t| t >= fin.len(l)) {
                    finding(
                        &label(owner),
                        l,
                        v,
                        to,
                        Class::Dangling,
                        "out of range".into(),
                    )
                } else {
                    let o = layout.owner(l, v as usize, &appended[l.idx()]);
                    if o == Owner::Unknown {
                        // An empty group kept for it (`Plan::pad`).
                        finding(
                            &label(owner),
                            l,
                            v,
                            to,
                            Class::Dangling,
                            "its table is not carried".into(),
                        )
                    } else {
                        (o != owner)
                            .then(|| finding(&label(owner), l, v, to, Class::CrossSource, label(o)))
                            .flatten()
                    }
                };
                out.add(f);
            }
        }
        out
    }
}
