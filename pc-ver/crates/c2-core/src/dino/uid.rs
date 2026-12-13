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

#[cfg(not(feature = "std"))]
use alloc::collections::BTreeSet as Set;
#[cfg(feature = "std")]
use std::collections::HashSet as Set;

use super::Herd;

impl Herd {
    /// A new, never used number (1 or more).
    pub fn new_uid(&mut self) -> u32 {
        self.next_uid += 1;
        self.next_uid
    }

    /// Character `index`'s number, issued now if it has none.
    pub fn uid_of(&mut self, index: usize) -> u32 {
        if self.chars[index].uid == 0 {
            self.chars[index].uid = self.new_uid();
        }
        self.chars[index].uid
    }

    /// Numbers every character that has none, and renumbers a character
    /// whose number an earlier one already holds (a clone).
    pub fn assign_uids(&mut self) {
        let mut seen = Set::new();
        for i in 0..self.chars.len() {
            let uid = self.chars[i].uid;
            if uid == 0 || !seen.insert(uid) {
                let fresh = self.new_uid();
                self.chars[i].uid = fresh;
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
        self.chars.iter().position(|c| c.uid == uid)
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
        assert!(h.chars.iter().all(|c| c.uid == 0));
        assert_eq!(h.uid_of(1), 1);
        assert_eq!(h.uid_of(1), 1, "it keeps its number");
        h.assign_uids();
        assert_eq!(h.chars.iter().map(|c| c.uid).collect::<Vec<_>>(), [2, 1, 3]);
    }

    #[test]
    fn a_number_survives_removals_and_is_never_given_again() {
        let mut h = herd(4);
        h.assign_uids();
        let third = h.chars[2].uid;
        h.chars.remove(0);
        h.forget(0);
        assert_eq!(h.index_of_uid(third), Some(1));
        let gone = 1;
        assert_eq!(h.index_of_uid(gone), None);
        h.chars.push(Character::default());
        h.assign_uids();
        let last = h.chars.last().map(|c| c.uid);
        assert_eq!(last, Some(5), "not the removed one's number");
        h.chars.remove(h.chars.len() - 1);
        h.chars.push(Character::default());
        assert_eq!(h.uid_of(h.chars.len() - 1), 6);
    }

    #[test]
    fn a_clone_gets_a_number_of_its_own() {
        let mut h = herd(2);
        h.assign_uids();
        let copy = h.chars[0].clone();
        h.chars.push(copy);
        assert_eq!(h.chars[2].uid, h.chars[0].uid);
        h.assign_uids();
        let uids: Vec<u32> = h.chars.iter().map(|c| c.uid).collect();
        assert_eq!(uids, [1, 2, 3], "the first holder keeps it");
        assert_eq!(h.index_of_uid(1), Some(0));
        assert_eq!(h.index_of_uid(0), None);
    }
}
