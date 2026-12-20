//! A set of picked animals or weapons: one bit per list position, up to
//! [`PICKS`] (the 3DS menu's limit), laid out for C (`uint64_t[8]`).
use alloc::{format, string::String, vec::Vec};

/// Positions a mask holds.
pub const PICKS: usize = 512;
const WORDS: usize = PICKS / 64;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct PickMask(pub [u64; WORDS]);

impl PickMask {
    pub const NONE: Self = Self([0; WORDS]);
    pub const ALL: Self = Self([u64::MAX; WORDS]);

    /// Just position `i` (none past [`PICKS`]).
    pub fn bit(i: usize) -> Self {
        let mut m = Self::NONE;
        m.set(i, true);
        m
    }
    /// Positions 0..64 from the bits of `v` (the first word).
    pub fn from_u64(v: u64) -> Self {
        let mut m = Self::NONE;
        m.0[0] = v;
        m
    }
    /// The first `n` positions.
    pub fn first(n: usize) -> Self {
        let mut m = Self::NONE;
        (0..n.min(PICKS)).for_each(|i| m.set(i, true));
        m
    }
    pub fn has(&self, i: usize) -> bool {
        i < PICKS && self.0[i / 64] & (1 << (i % 64)) != 0
    }
    pub fn set(&mut self, i: usize, on: bool) {
        if i < PICKS {
            let bit = 1u64 << (i % 64);
            if on {
                self.0[i / 64] |= bit;
            } else {
                self.0[i / 64] &= !bit;
            }
        }
    }
    pub fn toggle(&mut self, i: usize) {
        self.set(i, !self.has(i));
    }
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|&w| w == 0)
    }
    pub fn count(&self) -> u32 {
        self.0.iter().map(|w| w.count_ones()).sum()
    }
    pub fn and(mut self, o: Self) -> Self {
        self.0.iter_mut().zip(o.0).for_each(|(a, b)| *a &= b);
        self
    }

    /// Settings-file form: the words, low first, joined by `:`.
    pub fn to_text(self) -> String {
        let w: Vec<String> = self.0.iter().map(|w| format!("{w}")).collect();
        w.join(":")
    }
    /// Reads [`Self::to_text`], or an older file's single number (the
    /// first 64 positions). `None` if any word is not a number.
    pub fn from_text(s: &str) -> Option<Self> {
        let mut m = Self::NONE;
        for (slot, w) in m.0.iter_mut().zip(s.trim().split(':')) {
            *slot = w.trim().parse().ok()?;
        }
        Some(m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bits_span_all_positions() {
        let mut m = PickMask::NONE;
        for i in [0, 63, 64, 300, PICKS - 1] {
            m.set(i, true);
            assert!(m.has(i));
        }
        assert_eq!(m.count(), 5);
        m.set(PICKS, true);
        assert!(!m.has(PICKS));
        m.toggle(300);
        assert!(!m.has(300));
        assert_eq!(PickMask::first(70).count(), 70);
    }

    #[test]
    fn text_round_trips_and_reads_old_files() {
        let mut m = PickMask::bit(0);
        m.set(511, true);
        assert_eq!(PickMask::from_text(&m.to_text()), Some(m));
        assert_eq!(
            PickMask::from_text("5"),
            Some(PickMask([5, 0, 0, 0, 0, 0, 0, 0]))
        );
        assert_eq!(PickMask::from_text("x"), None);
    }
}
