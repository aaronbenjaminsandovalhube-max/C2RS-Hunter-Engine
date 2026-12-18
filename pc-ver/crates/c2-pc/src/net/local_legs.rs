//! The local hunter's own legs, seen in first person when looking down.
//!
//! The legs are the leg faces of the same hunter model remote hunters use
//! (see [`super::hunter_figures`]), posed from the local player's stance and
//! speed through the shared clip table, so they walk, run and crouch as other
//! players see them.

use c2_core::model::PreparedModel;
use c2_core::player::Player;
use c2_multiplayer::hnet_proto::figure::{
    select, FigureClip, FigureInput, FigurePose, FIGURE_LENGTHS,
};
use c2_multiplayer::hnet_proto::types::{Gear, HunterFlags, Life, Stance, WeaponState};

/// Pitch (`beta`, radians, positive looks down) at which the legs start to
/// fade in, and where they are solid.
const FADE_FROM: f32 = 0.35;
const SOLID_AT: f32 = 0.5;
/// How far behind the camera the figure stands, so the camera is in front of
/// the hips and not inside them (world units).
pub const BACK_NUDGE: f32 = 16.0;
/// Speed (units a second) above which the legs run.
const RUN_FLAG_SPEED: f32 = 350.0;

/// The model reduced to the faces whose three vertices are in `keep`.
/// `None` when none remain. The vertices stay, so the full pose applies.
pub fn legs_model(whole: &PreparedModel, keep: &[bool]) -> Option<PreparedModel> {
    let faces: Vec<_> = whole
        .faces
        .iter()
        .filter(|f| {
            f.v.iter()
                .all(|&i| keep.get(i as usize).copied().unwrap_or(false))
        })
        .copied()
        .collect();
    (!faces.is_empty()).then(|| PreparedModel {
        positions: whole.positions.clone(),
        faces,
        texture_rgba: whole.texture_rgba.clone(),
    })
}

/// The screen-door fade (`Instance::dither`: 0 solid, 1 gone) for a pitch;
/// `None` when the legs are not shown.
pub fn dither(beta: f32) -> Option<f32> {
    (beta > FADE_FROM).then(|| (1.0 - (beta - FADE_FROM) / (SOLID_AT - FADE_FROM)).clamp(0.0, 1.0))
}

/// Which clip the legs play and since when.
#[derive(Default)]
pub struct LegClock {
    clip: Option<(FigureClip, u32)>,
}

impl LegClock {
    /// The legs' clip for the local player at `now_ms`. Only the stance and
    /// the speed decide it: the arms are not drawn.
    pub fn pose(&mut self, p: &Player, stance: Stance, now_ms: u32) -> FigurePose {
        let speed = p.vspeed.hypot(p.sspeed) * 1000.0;
        let mut flags = HunterFlags::default();
        if speed > RUN_FLAG_SPEED {
            flags.0 |= HunterFlags::RUNNING;
        }
        let input = FigureInput {
            flags,
            life: Life::Alive,
            stance,
            speed: speed as u32,
            weapon_state: WeaponState::None,
            gear: Gear::default(),
            last_shot: None,
        };
        let clip = select(&input, now_ms).unwrap_or(FigureClip::Idle);
        let started = match self.clip {
            Some((c, t)) if c == clip => t,
            _ => {
                self.clip = Some((clip, now_ms));
                now_ms
            }
        };
        let length = u32::from(FIGURE_LENGTHS[clip as usize].max(1));
        let elapsed = now_ms.wrapping_sub(started);
        let time = if clip.holds() {
            elapsed.min(length)
        } else {
            elapsed % length
        };
        FigurePose {
            clip,
            time: time as u16,
        }
    }
}

#[cfg(test)]
mod tests {
    use c2_core::model::PreparedFace;

    use super::*;

    fn model() -> PreparedModel {
        let face = |v| PreparedFace {
            v,
            uv: [[0.0; 2]; 3],
            flags: 0,
        };
        PreparedModel {
            positions: vec![[0.0; 3]; 5],
            faces: vec![face([0, 1, 2]), face([1, 2, 3]), face([2, 3, 9])],
            texture_rgba: vec![0; 4],
        }
    }

    #[test]
    fn only_faces_wholly_in_the_legs_stay() {
        let keep = [true, true, true, false, false];
        let m = legs_model(&model(), &keep).unwrap();
        assert_eq!(m.faces.len(), 1);
        assert_eq!(m.faces[0].v, [0, 1, 2]);
        assert_eq!(m.positions.len(), 5);
        assert!(legs_model(&model(), &[false; 5]).is_none());
    }

    #[test]
    fn the_legs_fade_in_as_the_view_tips_down() {
        assert_eq!(dither(0.0), None);
        assert_eq!(dither(FADE_FROM), None);
        let mid = dither((FADE_FROM + SOLID_AT) / 2.0).unwrap();
        assert!(mid > 0.4 && mid < 0.6);
        assert_eq!(dither(1.2), Some(0.0));
    }
}
