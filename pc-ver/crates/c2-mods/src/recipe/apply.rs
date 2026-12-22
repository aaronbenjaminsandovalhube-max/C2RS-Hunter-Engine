//! A recipe's settings put over the merged game, the one way for every
//! build: `c2-pc recipe build` and `c2-cook --recipe` must make the same
//! files, or their content fingerprints differ (`crate::fingerprint`).

use super::Recipe;
use crate::variants::Resident;
use crate::{ModError, Pack};

/// Leaves out the base game's skipped parts, then adds the files the
/// recipe's settings write. `residents`: the base and each combined
/// standalone's parts (empty without standalones), for the DHC OS rules'
/// map groups.
pub fn apply_settings(pack: &mut Pack, r: &Recipe, residents: &[Resident]) -> Result<(), ModError> {
    // They come first in the combined game, so the skip's numbers hold with
    // standalones and add-ons after them. The maps after a left-out one are
    // renumbered, so the residents' stems move with them.
    crate::standalone::leave_out::push(&mut pack.vfs, &r.recipe.skip)?;
    let residents = crate::standalone::leave_out::residents(&r.recipe.skip, residents);
    let s = &r.settings;
    if s.predation.as_ref().is_some_and(|p| p.push(&mut pack.vfs)) {
        pack.notes.push("predation settings applied".into());
    }
    if s.flee.as_ref().is_some_and(|f| f.push(&mut pack.vfs)) {
        pack.notes.push("flee limits applied".into());
    }
    if s.behavior.as_ref().is_some_and(|b| b.push(&mut pack.vfs)) {
        pack.notes.push("behavior settings applied".into());
    }
    if let Some(d) = &s.dhc {
        if d.push(&mut pack.vfs, &residents)? {
            pack.notes.push("DHC terminal rules applied".into());
        }
    }
    if let Some(w) = &s.world {
        if w.push(&mut pack.vfs)? {
            pack.notes.push("world zones applied".into());
        }
    }
    crate::weapon_rules::push(&mut pack.vfs, &s.weapon_restrictions)?;
    if crate::hands::push(&mut pack.vfs, &s.hands)? {
        pack.notes.push("weapon hand rules applied".into());
    }
    if s.push_rules(&mut pack.vfs)? {
        pack.notes.push("instance rules applied".into());
    }
    Ok(())
}
