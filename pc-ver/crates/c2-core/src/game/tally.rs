//! What a hunt counts for the hunter's record beyond its kills (the DHC OS
//! Field Guide, `record::tally`): the rounds each weapon fired, how many
//! of them hit a living animal, the species that killed the hunter, and
//! the species identified through the binoculars. Nothing here touches the
//! simulation or its random numbers.

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

/// The hunt's tallies.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tally {
    /// Per weapon (`_RES.TXT` index): rounds fired, and those that hit.
    fired: Vec<u32>,
    hits: Vec<u32>,
    /// The last round's number (each trigger pull is one, whatever its
    /// pellets or flying rounds), and per weapon the last that hit.
    serial: u32,
    last_hit: Vec<u32>,
    /// The species (`ctype`) that killed the hunter (none: alive, or not
    /// killed by an animal).
    pub killed_by: Option<usize>,
    /// The species (`ctype`) identified through the binoculars, each once,
    /// in the order they were.
    scanned: Vec<usize>,
}

fn grow(v: &mut Vec<u32>, w: usize) -> &mut u32 {
    if v.len() <= w {
        v.resize(w + 1, 0);
    }
    &mut v[w]
}

impl Tally {
    /// Weapon `w` fires a round: its number, for [`hit`](Self::hit).
    pub fn fire(&mut self, w: usize) -> u32 {
        *grow(&mut self.fired, w) += 1;
        self.serial = self.serial.wrapping_add(1).max(1);
        self.serial
    }

    /// The last round fired.
    pub fn last(&self) -> u32 {
        self.serial
    }

    /// Round `shot` of weapon `w` hit a living animal. A round counts once
    /// however many of its pellets hit; a round older than one already
    /// counted (a slow bolt landing after a later round hit) is not.
    pub fn hit(&mut self, w: usize, shot: u32) {
        let last = grow(&mut self.last_hit, w);
        if shot > *last {
            *last = shot;
            *grow(&mut self.hits, w) += 1;
        }
    }

    /// Species `ct` was identified through the binoculars.
    pub fn scan(&mut self, ct: usize) {
        if !self.scanned.contains(&ct) {
            self.scanned.push(ct);
        }
    }

    /// The species identified through the binoculars, in order.
    pub fn scanned(&self) -> &[usize] {
        &self.scanned
    }

    /// Per weapon that fired: `(weapon, fired, hits)`.
    pub fn shots(&self) -> impl Iterator<Item = (usize, u32, u32)> + '_ {
        self.fired
            .iter()
            .enumerate()
            .filter(|(_, &f)| f > 0)
            .map(|(w, &f)| (w, f, self.hits.get(w).copied().unwrap_or(0).min(f)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(feature = "std"))]
    use alloc::vec;

    #[test]
    fn rounds_count_once_per_pull_and_hit() {
        let mut t = Tally::default();
        let a = t.fire(2);
        // Two pellets of one round hit: one hit.
        t.hit(2, a);
        t.hit(2, a);
        let b = t.fire(2);
        let c = t.fire(0);
        t.hit(0, c);
        // An older round of weapon 2 landing late does not count again.
        t.hit(2, a);
        assert_eq!(t.last(), c);
        let _ = b;
        let v: Vec<_> = t.shots().collect();
        assert_eq!(v, vec![(0, 1, 1), (2, 2, 1)]);
        assert_eq!(Tally::default().shots().count(), 0);
        t.scan(4);
        t.scan(1);
        t.scan(4);
        assert_eq!(t.scanned(), [4, 1]);
    }
}
