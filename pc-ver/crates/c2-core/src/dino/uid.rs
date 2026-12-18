//! Character numbers issued by the herd.
//!
//! A [`Character::uid`] names a character for frontends (script mods, a
//! multiplayer session) as its index in [`Herd::chars`] cannot: indices move
//! when a character is removed. The herd issues them from one counter that
//! only goes up, so a number is never given twice and a removal leaves every
//! other number as it was. Nothing in the simulation reads them, and nothing
//! issues one unless a frontend asks (single-player hunts never do).
//!
//! A cloned character carries its original's number; [`Herd::assign_uids`]
//! keeps it on the first holder and gives the later copies new ones.
//!
//! Puppets (characters another machine drives) have a namespace of their
//! own: [`Herd::set_puppet_uid`] tags a peer's number with [`PUPPET_UID`],
//! so it never equals a number this herd issues (those stay below the
//! tag) and [`Herd::assign_uids`] leaves it alone.

#[cfg(not(feature = "std"))]
use alloc::collections::BTreeSet as Set;
#[cfg(feature = "std")]
use std::collections::HashSet as Set;

use super::{predation, Herd};

/// A character number, or the last one a herd issued. The number inside
/// can only be set by the herd ([`Herd::uid_of`], [`Herd::assign_uids`],
/// [`Herd::set_puppet_uid`]), so a frontend cannot write one that collides
/// with another; 0 is none. The same size as a `u32`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Uid(u32);

impl Uid {
    /// The number (0: none).
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// The bit that marks a puppet's number: the numbers the herd issues are
/// all below it.
pub const PUPPET_UID: u32 = 0x8000_0000;

/// Whether `uid` is in the puppets' namespace.
pub const fn is_puppet_uid(uid: u32) -> bool {
    uid & PUPPET_UID != 0
}

impl Herd {
    /// A new, never used number (1 or more; 0, none, if the numbers below
    /// [`PUPPET_UID`] have run out).
    pub fn new_uid(&mut self) -> u32 {
        match self
            .next_uid
            .0
            .checked_add(1)
            .filter(|&n| !is_puppet_uid(n))
        {
            Some(n) => {
                self.next_uid = Uid(n);
                n
            }
            None => 0,
        }
    }

    /// The last number issued.
    pub fn last_uid(&self) -> u32 {
        self.next_uid.0
    }

    /// Continues the numbers after `last` if it is past the last issued
    /// (a frontend that numbers across hunts).
    pub fn seed_uids(&mut self, last: u32) {
        self.next_uid = Uid(self.next_uid.0.max(last.min(PUPPET_UID - 1)));
    }

    /// Makes character `index` a puppet numbered `peer_uid` (the number its
    /// owning machine's wire gives it, 1 to `0x7fff_ffff`), in the puppets'
    /// namespace. Returns the number it now has, `None` for a 0 or a
    /// number with the tag bit set.
    ///
    /// A live animal can be converted in place: its predation state is
    /// reset ([`predation::run::Predators::release`]), so no predator
    /// keeps hunting, charging or scavenging it and no animal flees it
    /// from a distance. Its health and pose are left as they are, for
    /// the owning machine to set.
    pub fn set_puppet_uid(&mut self, index: usize, peer_uid: u32) -> Option<u32> {
        if peer_uid == 0 || is_puppet_uid(peer_uid) {
            return None;
        }
        let c = self.chars.get_mut(index)?;
        c.puppet = true;
        c.uid = Uid(peer_uid | PUPPET_UID);
        let uid = c.uid.0;
        predation::run::Predators::release(&mut self.chars, index);
        Some(uid)
    }

    /// Whether any character is a puppet (a session is under way).
    pub fn has_puppets(&self) -> bool {
        self.chars.iter().any(|c| c.puppet)
    }

    /// Character `index`'s number, issued now if it has none.
    pub fn uid_of(&mut self, index: usize) -> u32 {
        if self.chars[index].uid.0 == 0 {
            self.chars[index].uid = Uid(self.new_uid());
        }
        self.chars[index].uid.0
    }

    /// Numbers every character that has none, and renumbers a character
    /// whose number an earlier one already holds (a clone).
    pub fn assign_uids(&mut self) {
        let mut seen = Set::new();
        for i in 0..self.chars.len() {
            let uid = self.chars[i].uid.0;
            if is_puppet_uid(uid) {
                // The peer's number: the adapter keeps it unique.
                continue;
            }
            if uid == 0 || !seen.insert(uid) {
                let fresh = self.new_uid();
                self.chars[i].uid = Uid(fresh);
                seen.insert(fresh);
            }
        }
    }

    /// Where the character numbered `uid` is now (`None`: it is gone, or
    /// the number is 0).
    pub fn index_of_uid(&self, uid: u32) -> Option<usize> {
        if uid == 0 {
            return None;
        }
        self.chars.iter().position(|c| c.uid.0 == uid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dino::Character;
    #[cfg(not(feature = "std"))]
    use alloc::vec::Vec;

    fn herd(n: usize) -> Herd {
        let mut h = Herd::default();
        h.chars.resize_with(n, Character::default);
        h
    }

    #[test]
    fn numbers_are_issued_from_one_and_only_on_request() {
        let mut h = herd(3);
        assert!(h.chars.iter().all(|c| c.uid.0 == 0));
        assert_eq!(h.uid_of(1), 1);
        assert_eq!(h.uid_of(1), 1, "it keeps its number");
        h.assign_uids();
        assert_eq!(
            h.chars.iter().map(|c| c.uid.0).collect::<Vec<_>>(),
            [2, 1, 3]
        );
    }

    #[test]
    fn a_number_survives_removals_and_is_never_given_again() {
        let mut h = herd(4);
        h.assign_uids();
        let third = h.chars[2].uid.0;
        h.chars.remove(0);
        h.forget(0);
        assert_eq!(h.index_of_uid(third), Some(1));
        let gone = 1;
        assert_eq!(h.index_of_uid(gone), None);
        h.chars.push(Character::default());
        h.assign_uids();
        let last = h.chars.last().map(|c| c.uid.0);
        assert_eq!(last, Some(5), "not the removed one's number");
        h.chars.remove(h.chars.len() - 1);
        h.chars.push(Character::default());
        assert_eq!(h.uid_of(h.chars.len() - 1), 6);
    }

    #[test]
    fn a_wire_id_is_the_uid_not_the_slot_plus_one() {
        let mut h = herd(3);
        h.assign_uids();
        let wire = h.chars[2].uid();
        h.chars.remove(0);
        h.forget(0);
        // Slot 1 now; `wire - 1` would name slot 2, which is past the end.
        assert_eq!(h.index_of_uid(wire), Some(1));
        assert!(h.chars.get(wire as usize - 1).is_none());
    }

    #[test]
    fn a_clone_gets_a_number_of_its_own() {
        let mut h = herd(2);
        h.assign_uids();
        let copy = h.chars[0].clone();
        h.chars.push(copy);
        assert_eq!(h.chars[2].uid, h.chars[0].uid);
        h.assign_uids();
        let uids: Vec<u32> = h.chars.iter().map(|c| c.uid.0).collect();
        assert_eq!(uids, [1, 2, 3], "the first holder keeps it");
        assert_eq!(h.index_of_uid(1), Some(0));
        assert_eq!(h.index_of_uid(0), None);
    }

    #[test]
    fn a_puppet_number_cannot_meet_one_the_herd_issues() {
        let mut h = herd(3);
        // The peer's 1 and 2 are the numbers this herd issues first.
        assert_eq!(h.set_puppet_uid(0, 1), Some(PUPPET_UID | 1));
        assert!(h.chars[0].puppet);
        assert_eq!(h.set_puppet_uid(1, PUPPET_UID | 1), None);
        assert_eq!(h.set_puppet_uid(1, 0), None);
        assert_eq!(h.set_puppet_uid(9, 1), None);
        h.assign_uids();
        assert_eq!(h.chars[0].uid(), PUPPET_UID | 1, "not renumbered");
        assert_eq!((h.chars[1].uid(), h.chars[2].uid()), (1, 2));
        assert_eq!(h.index_of_uid(1), Some(1));
        assert_eq!(h.index_of_uid(PUPPET_UID | 1), Some(0));
    }

    #[test]
    fn issued_numbers_stop_below_the_puppet_tag() {
        let mut h = herd(1);
        h.seed_uids(u32::MAX);
        assert_eq!(h.last_uid(), PUPPET_UID - 1);
        assert_eq!(h.new_uid(), 0, "none left, never a tagged number");
        assert_eq!(h.last_uid(), PUPPET_UID - 1);
    }
}
