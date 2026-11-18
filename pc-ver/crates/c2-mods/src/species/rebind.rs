//! Rebind proposals after a mod update (docs/SPECIES-VARIANTS.md §3.2).
//!
//! A variant ID is lost only when its model file moves (or its qualifier
//! changes). The registry then proposes a new ID from the same source with
//! the same name and AI, and shows the evidence. A proposal is never
//! applied here: the user confirms it, and the old ID is then kept as an
//! alias. Until then nothing is bound.

use serde::{Deserialize, Serialize};

use super::{Registry, VariantId};
use crate::variants::canonical;

/// What a previous registry (an earlier build's `SPECIES.TOML`) knew of
/// one variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Known {
    pub id: VariantId,
    pub name: String,
    pub ai: i32,
    pub fingerprint: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rig: Option<u64>,
}

/// A lost ID and what may replace it.
#[derive(Debug, Clone, PartialEq)]
pub struct Rebind {
    pub old: Known,
    /// New IDs of the same source with the same name and AI that no earlier
    /// variant had, best first. Empty: nothing to propose.
    pub proposals: Vec<Proposal>,
}

impl Rebind {
    /// One clear proposal (the user still confirms it).
    pub fn single(&self) -> Option<&Proposal> {
        match self.proposals.as_slice() {
            [only] => Some(only),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub id: VariantId,
    /// Same model topology (supporting only).
    pub same_rig: bool,
    /// Same block and model bytes: only the path moved.
    pub same_content: bool,
}

/// The rebinds `current` needs against `previous` (same source only).
/// Every one is unresolved: none is applied without the user.
pub fn proposals(previous: &[Known], current: &Registry) -> Vec<Rebind> {
    let now: std::collections::BTreeSet<&VariantId> =
        current.characters.iter().map(|c| &c.id).collect();
    let before: std::collections::BTreeSet<&VariantId> = previous.iter().map(|k| &k.id).collect();
    previous
        .iter()
        .filter(|k| k.id.source() == current.source && !now.contains(&k.id))
        .map(|k| {
            let mut proposals: Vec<Proposal> = current
                .characters
                .iter()
                .filter(|c| {
                    !before.contains(&c.id)
                        && c.ai == k.ai
                        && canonical(&c.name) == canonical(&k.name)
                })
                .map(|c| Proposal {
                    id: c.id.clone(),
                    same_rig: k.rig.is_some() && c.rig == k.rig,
                    same_content: c.fingerprint == k.fingerprint,
                })
                .collect();
            proposals.sort_by_key(|p| (!p.same_content, !p.same_rig));
            Rebind {
                old: k.clone(),
                proposals,
            }
        })
        .collect()
}

/// `current` as [`Known`] variants, for the next build to compare with.
pub fn known(current: &Registry) -> Vec<Known> {
    current
        .characters
        .iter()
        .filter(|c| c.huntable)
        .map(|c| Known {
            id: c.id.clone(),
            name: c.name.clone(),
            ai: c.ai,
            fingerprint: c.fingerprint,
            rig: c.rig,
        })
        .collect()
}
