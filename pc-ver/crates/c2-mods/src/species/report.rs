//! The registry as a text report (`c2-pc mod species`): species, morphs,
//! evidence, candidates, and where today's name lookups pick another
//! character than the registry would. Ratios are shown as ratios, never as
//! percentages (D6).

use std::fmt::Write as _;

use super::{Candidate, Evidence, Grouping, Kind, LinkKind, Registry, SpeciesEntry, Support};
use crate::variants::canonical;

/// A menu entry whose name lookup (the first character with the menu name,
/// as the Field Guide model, preview, portrait fallback and score line
/// find it today) is not the registry's default variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupDiff {
    pub slot: usize,
    pub menu_name: String,
    /// The character today's lookup finds; `None`: none has the name.
    pub today: Option<usize>,
    pub registry: usize,
}

/// [`LookupDiff`]s inside the source alone (a combined game adds its own
/// renames; `c2-pc mod species --combined` checks those).
pub fn lookup_diffs(reg: &Registry) -> Vec<LookupDiff> {
    reg.species
        .iter()
        .filter_map(|s| {
            let Kind::Menu { slot } = s.kind else {
                return None;
            };
            let registry = s.default_variant()?.character;
            let name = canonical(&s.display_name);
            let today = reg
                .characters
                .iter()
                .position(|c| canonical(&c.name) == name);
            (today != Some(registry)).then(|| LookupDiff {
                slot,
                menu_name: s.display_name.clone(),
                today,
                registry,
            })
        })
        .collect()
}

fn evidence(e: &Evidence) -> String {
    match e {
        Evidence::MenuBinding { slot } => format!("S1 slot {slot}"),
        Evidence::SlotCondition { slot } => format!("S2 char{slot}"),
        Evidence::SharedSelection {
            kind,
            group,
            condition,
        } => {
            let what = match kind {
                LinkKind::Pack => "pack group",
                _ => "spawn group",
            };
            if condition.is_empty() {
                format!("S3 {what} {group}")
            } else {
                format!("S3 {what} {group} [{condition}]")
            }
        }
        Evidence::NameOnly => "name only".into(),
    }
}

fn support(s: &[Support]) -> String {
    s.iter()
        .map(|s| match s {
            Support::SameRulesApartFromSkin => "same rules apart from skin",
            Support::FilePattern => "file pattern",
            Support::RareRadar => "purple radar",
            Support::SameRig => "same rig",
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn number(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{v:.0}")
    } else {
        format!("{v}")
    }
}

fn links(v: &super::VariantEntry) -> String {
    v.rules
        .iter()
        .map(|l| {
            let what = match (l.kind, l.group) {
                (LinkKind::Spawn, Some(g)) => format!("spawn g{g} ratio {}", l.ratio),
                (LinkKind::Pack, Some(g)) => format!("pack g{g} ratio {}", l.ratio),
                (LinkKind::InlineSpawn, _) => "own spawn group".into(),
                (LinkKind::InlinePack, _) => "own pack group".into(),
                (_, None) => format!("{:?} without a group", l.kind),
            };
            if l.condition.is_empty() {
                what
            } else {
                format!("[{}] {what}", l.condition)
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The source's own spawn tables for one variant. `pick`: the menu slot
/// that picks its species (its own, or a category's, see
/// `SpeciesEntry::category`); without one there is nothing to pick, so no
/// "picked" count is given. Describes the original mod, not the game a
/// recipe builds (answers and placements do not enter it).
fn cells(v: &super::VariantEntry, pick: Option<usize>) -> String {
    match &v.eligible {
        None => "source spawn tables: none (placed the original way)".into(),
        Some(c) => {
            let un = c.iter().filter(|c| c.unpicked).count();
            let n = c.len();
            match pick {
                Some(k) => {
                    let pk = c.iter().filter(|c| c.picked).count();
                    format!(
                        "source spawn tables active in {un}/{n} area-times unpicked, \
                         {pk}/{n} with menu slot {k} picked"
                    )
                }
                None => format!(
                    "source spawn tables active in {un}/{n} area-times (no menu slot picks it)"
                ),
            }
        }
    }
}

fn species(out: &mut String, s: &SpeciesEntry) {
    let kind = match s.kind {
        Kind::Menu { slot } => format!("menu slot {slot}"),
        Kind::Roaming => "roaming".into(),
        Kind::Wild(w) => w.word().into(),
    };
    let pick = match s.kind {
        Kind::Menu { slot } => Some(slot),
        _ => s.category,
    };
    let grouping = match &s.grouping {
        Grouping::Single => "single".to_string(),
        Grouping::Confirmed { evidence: e } => {
            format!(
                "confirmed ({})",
                e.iter().map(evidence).collect::<Vec<_>>().join(", ")
            )
        }
    };
    let _ = writeln!(
        out,
        "  {} — '{}', {kind}, ai {}, {grouping}",
        s.id, s.display_name, s.ai
    );
    let _ = writeln!(out, "    default {}", s.default);
    for m in &s.morphs {
        let from = match m.key_from {
            super::KeyFrom::FilePattern => "file-name suggestion",
            super::KeyFrom::VariantId => "model stem",
        };
        let _ = writeln!(out, "    morph '{}' ({from})", m.display());
        for v in &m.subvariants {
            let sex = match v.sex {
                Some(super::Sex::Female) => " F",
                Some(super::Sex::Male) => " M",
                None => "",
            };
            let weak = if v.weak_id { " WEAK-ID" } else { "" };
            let _ = writeln!(
                out,
                "      #{} {}{sex}{weak} '{}'",
                v.character, v.id, v.name
            );
            if !v.binding.is_empty() {
                let b: Vec<String> = v.binding.iter().map(evidence).collect();
                let _ = writeln!(out, "        bound by {}", b.join(", "));
            }
            if !v.support.is_empty() {
                let _ = writeln!(out, "        supporting: {}", support(&v.support));
            }
            let sc = &v.score;
            let picked = sc
                .picked
                .map_or(String::new(), |p| format!(", picked {}", number(p)));
            let _ = writeln!(
                out,
                "        score {} (unpicked {}{picked})",
                number(sc.base),
                number(sc.unpicked)
            );
            if !v.rules.is_empty() {
                let _ = writeln!(out, "        links {}", links(v));
            }
            let _ = writeln!(out, "        {}", cells(v, pick));
        }
    }
}

/// The whole report for one source.
pub fn text(reg: &Registry) -> String {
    let mut out = String::new();
    let hunt = reg.characters.iter().filter(|c| c.huntable).count();
    let grouped = reg
        .species
        .iter()
        .filter(|s| matches!(s.grouping, Grouping::Confirmed { .. }))
        .count();
    let weak = reg.characters.iter().filter(|c| c.weak_id).count();
    let _ = writeln!(
        out,
        "source {}: {} characters, {hunt} huntable, {} species ({grouped} grouped), {} candidates, {weak} weak IDs{}",
        reg.source,
        reg.characters.len(),
        reg.species.len(),
        reg.candidates.len(),
        if reg.dialect { ", dialect" } else { "" }
    );
    for s in &reg.species {
        species(&mut out, s);
    }
    if !reg.candidates.is_empty() {
        let _ = writeln!(out, "  candidates (not grouped; need confirmation):");
        for c in &reg.candidates {
            match c {
                Candidate::Probable {
                    species,
                    variant,
                    support: s,
                } => {
                    let s = if s.is_empty() {
                        "none".into()
                    } else {
                        support(s)
                    };
                    let _ = writeln!(
                        out,
                        "    probable {variant} for {species} (supporting: {s})"
                    );
                }
                Candidate::ModelOnly { file } => {
                    let _ = writeln!(out, "    model only {file}");
                }
            }
        }
    }
    for (slot, name) in &reg.unbound_menu {
        let _ = writeln!(out, "  menu slot {slot} '{name}': no character binds it");
    }
    let diffs = lookup_diffs(reg);
    if !diffs.is_empty() {
        let _ = writeln!(out, "  name lookups that differ from the registry:");
        for d in diffs {
            let today = d.today.map_or("none".into(), |i| format!("#{i}"));
            let _ = writeln!(
                out,
                "    slot {} '{}': today {today}, registry #{}",
                d.slot, d.menu_name, d.registry
            );
        }
    }
    out
}
