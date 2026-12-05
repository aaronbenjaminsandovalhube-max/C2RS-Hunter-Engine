//! Menu entries the recipe's answers leave without an animal (D53): a skin
//! moved to another species, left out, or given another menu identity.

use std::collections::BTreeSet;

use c2_formats::item_keys::key_at;
use c2_formats::mee::MenuIdentity;

use super::{Disabled, Identity, Resolution, Resolved};

/// Whether menu slot `k` still picks `e` as the build writes the game.
fn holds(e: &Resolved, k: usize) -> bool {
    e.index.is_some()
        && match e.identity {
            Identity::Selectable { slot } | Identity::Disabled(Disabled::Hidden { slot }) => {
                slot == k
            }
            Identity::Unresolved(_) => e.today == Some(MenuIdentity::Slot(k)),
            _ => false,
        }
}

impl Resolution {
    /// The keys ([`key_at`]) of the entries of `menu` (the combined hunt
    /// menu in slot order) that had an animal the recipe's answers took
    /// away and now pick none, for the build to hide. A slot the registry
    /// empties by its own rules is left as it is.
    pub fn emptied_menu_names(&self, menu: &[String]) -> Vec<String> {
        let left: BTreeSet<usize> = self
            .entries
            .iter()
            .filter(|e| e.by_user)
            .filter_map(|e| match e.today {
                Some(MenuIdentity::Slot(k)) => Some(k),
                _ => None,
            })
            .collect();
        left.into_iter()
            .filter(|&k| k < menu.len() && !self.entries.iter().any(|e| holds(e, k)))
            .map(|k| key_at(menu, k))
            .collect()
    }
}
