//! A short hold on the `fall` clip.
//!
//! The shared selection table (NETWORK 8.10) gives `fall` for any sample
//! whose stance is airborne, so one airborne sample while walking over
//! uneven ground flings both arms out for a frame. A real fall lasts
//! longer than [`FALL_HOLD_MS`]; until the stance has been airborne that
//! long the figure keeps the clip it had, running on.

use std::collections::BTreeMap;

use hnet_proto::figure::{FigureClip, FigurePose};
use hnet_proto::types::Time32;

/// How long the airborne stance must last before the figure falls, ms.
pub const FALL_HOLD_MS: Time32 = 250;

#[derive(Clone, Copy)]
struct Last {
    pose: FigurePose,
    at: Time32,
}

#[derive(Default)]
pub struct FigureSteady {
    /// Per player: the last pose that was not a fall.
    last: BTreeMap<u8, Last>,
    /// Per player: when the falling began.
    falling: BTreeMap<u8, Time32>,
}

impl FigureSteady {
    /// `pose` at render time `now`, with a fall of less than
    /// [`FALL_HOLD_MS`] replaced by the clip before it.
    pub fn filter(
        &mut self,
        player: u8,
        now: Time32,
        pose: Option<FigurePose>,
    ) -> Option<FigurePose> {
        let Some(p) = pose else {
            self.last.remove(&player);
            self.falling.remove(&player);
            return None;
        };
        if p.clip != FigureClip::Fall {
            self.falling.remove(&player);
            self.last.insert(player, Last { pose: p, at: now });
            return pose;
        }
        let since = *self.falling.entry(player).or_insert(now);
        if now.wrapping_sub(since) >= FALL_HOLD_MS {
            return pose;
        }
        match self.last.get(&player) {
            Some(l) => Some(FigurePose {
                clip: l.pose.clip,
                time: l
                    .pose
                    .time
                    .wrapping_add(now.wrapping_sub(l.at).min(1000) as u16),
            }),
            None => pose,
        }
    }

    /// Forgets the players not in `keep`.
    pub fn retain(&mut self, keep: &[u8]) {
        self.last.retain(|p, _| keep.contains(p));
        self.falling.retain(|p, _| keep.contains(p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(clip: FigureClip, time: u16) -> Option<FigurePose> {
        Some(FigurePose { clip, time })
    }

    #[test]
    fn one_airborne_frame_does_not_fall() {
        let mut s = FigureSteady::default();
        assert_eq!(
            s.filter(1, 1000, at(FigureClip::Walk, 100)),
            at(FigureClip::Walk, 100)
        );
        let got = s.filter(1, 1033, at(FigureClip::Fall, 0));
        assert_eq!(got, at(FigureClip::Walk, 133));
        assert_eq!(
            s.filter(1, 1066, at(FigureClip::Walk, 166)),
            at(FigureClip::Walk, 166)
        );
        // The hold starts over for the next hop.
        assert_eq!(
            s.filter(1, 1100, at(FigureClip::Fall, 0)),
            at(FigureClip::Walk, 200)
        );
    }

    #[test]
    fn a_real_fall_shows_after_the_hold() {
        let mut s = FigureSteady::default();
        s.filter(1, 1000, at(FigureClip::Idle, 0));
        assert_eq!(
            s.filter(1, 1100, at(FigureClip::Fall, 0)),
            at(FigureClip::Idle, 100)
        );
        assert_eq!(
            s.filter(1, 1100 + FALL_HOLD_MS, at(FigureClip::Fall, 300)),
            at(FigureClip::Fall, 300)
        );
    }

    #[test]
    fn a_fall_with_nothing_before_it_shows_at_once() {
        let mut s = FigureSteady::default();
        assert_eq!(
            s.filter(2, 5, at(FigureClip::Fall, 0)),
            at(FigureClip::Fall, 0)
        );
        assert_eq!(s.filter(2, 6, None), None);
    }
}
