//! The pose of a hunter whose weapon is out.
//!
//! The shared selection table (NETWORK 8.10) gives `aim` only for the
//! `Aiming` weapon state, which a client sends while looking through the
//! scope. A weapon that is drawn and ready (`Ready`) falls to `idle`, so
//! the figure would lower its arms the moment `draw` (a one-shot clip)
//! ends, with the gun still in hand. The figure is drawn from the table's
//! clip, so the adapter keeps the raised pose while a weapon is out.

use hnet_proto::figure::{FigureClip, FigurePose};
use hnet_proto::types::WeaponState;

/// `pose` with the raised weapon arms in place of `idle` while the weapon
/// is out and ready. Moving, crouching, swimming, calling, the binoculars
/// and every one-shot clip keep the table's clip.
pub fn holding_weapon(pose: Option<FigurePose>, weapon: WeaponState) -> Option<FigurePose> {
    pose.map(|p| match (p.clip, weapon) {
        (FigureClip::Idle, WeaponState::Ready | WeaponState::Aiming) => FigurePose {
            clip: FigureClip::Aim,
            time: p.time,
        },
        _ => p,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(clip: FigureClip) -> Option<FigurePose> {
        Some(FigurePose { clip, time: 40 })
    }

    #[test]
    fn a_ready_weapon_keeps_the_raised_arms_instead_of_idle() {
        for w in [WeaponState::Ready, WeaponState::Aiming] {
            assert_eq!(holding_weapon(at(FigureClip::Idle), w), at(FigureClip::Aim));
        }
    }

    #[test]
    fn without_a_weapon_idle_stays_idle() {
        assert_eq!(
            holding_weapon(at(FigureClip::Idle), WeaponState::None),
            at(FigureClip::Idle)
        );
    }

    #[test]
    fn the_end_of_draw_does_not_lower_the_arms() {
        // `draw` holds its last frame (the raised arms) and the table then
        // gives idle with the state Ready: the pose must stay raised.
        use hnet_proto::figure::FIGURE_LENGTHS;
        let end = FIGURE_LENGTHS[FigureClip::Draw as usize];
        let drawn = super::super::clips::motion(FigureClip::Draw, end, end);
        let held = super::super::clips::motion(FigureClip::Aim, 0, 2000);
        assert_eq!(drawn.joints, held.joints);
    }

    #[test]
    fn other_clips_are_untouched() {
        for clip in FigureClip::ALL {
            if clip == FigureClip::Idle {
                continue;
            }
            for w in [
                WeaponState::None,
                WeaponState::Drawing,
                WeaponState::Ready,
                WeaponState::Aiming,
                WeaponState::Reloading,
                WeaponState::Holstering,
            ] {
                assert_eq!(holding_weapon(at(clip), w), at(clip), "{clip:?} {w:?}");
            }
        }
        assert_eq!(holding_weapon(None, WeaponState::Ready), None);
    }
}
