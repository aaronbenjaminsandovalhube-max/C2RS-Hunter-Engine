//! The gun in the hand (GAMEPLAN "Hands-on hunting"): holding the grip
//! button on the dominant hand draws the carried weapon and puts it in that
//! hand; letting go puts it away. The dominant trigger fires from the gun's
//! muzzle the way the gun points; the other hand's trigger, with the gun
//! put away, takes the next weapon carried. A shot buzzes the hand.
//!
//! Without tracked controllers (a gamepad only, as the PS VR2 under Monado
//! has been) the gun floats in front of the head and aims with it: the
//! pad's draw button takes it out or puts it away, fire fires and next
//! weapon changes it.
//!
//! The gun is drawn at the controller's grip, turned as its aim pose
//! (prepared models face -Z, y up, as OpenXR poses do), at its real size
//! (`guns::scales`). No recoil, sway, reloading or sights yet.

use c2_core::game::{Aim, HuntInput, WeaponState, Weapons};
use glam::{Quat, Vec3};

use crate::guns::HeldGun;
use crate::scene::{Buzz, Frame, Pose};

/// Where the gun floats without controllers, from the head (metres: right,
/// up, forward is -z).
const FLOAT: Vec3 = Vec3::new(0.18, -0.22, -0.42);
/// A shot's buzz.
const SHOT_BUZZ: Buzz = Buzz {
    amplitude: 0.8,
    seconds: 0.08,
};

/// The hands' part in the hunt.
#[derive(Debug, Default)]
pub struct Holster {
    /// The hand that holds the gun: 1 right (the default), 0 left.
    pub dominant: usize,
    /// The gamepad's draw button: out.
    pad_out: bool,
    /// Shots made so far (`Hunt::shots_made`), for the buzz.
    shots: u32,
    buzz: [Option<Buzz>; 2],
}

/// The gun drawn this frame: which weapon, and where (world units).
#[derive(Debug, Clone, Copy)]
pub struct Shown {
    pub weapon: usize,
    pub place: Place,
}

/// Puts a gun's points (prepared units) in the world: its grip at `pos`,
/// turned by `rot`, `scale` world units to a prepared one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: f32,
    /// The gun's own grip (prepared units).
    pub grip: Vec3,
}

impl Place {
    pub fn point(&self, p: Vec3) -> Vec3 {
        self.pos + self.rot * ((p - self.grip) * self.scale)
    }

    /// Where a shot from `gun` held so starts and goes.
    pub fn aim(&self, gun: &HeldGun) -> Aim {
        let muzzle = gun.muzzle.map_or(self.pos, |m| self.point(m));
        Aim {
            origin: muzzle.to_array(),
            dir: (self.rot * Vec3::NEG_Z).to_array(),
        }
    }
}

/// What the hands ask of the weapons this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ask {
    /// The gun held (drawn) or not.
    pub out: bool,
    pub fire: bool,
    /// The next weapon carried (with the gun put away).
    pub next: bool,
}

/// The weapons' input for `ask`: draw or put away only from rest (ready or
/// hidden), fire only while held.
pub fn input(ask: Ask, w: &Weapons) -> HuntInput {
    let toggle = match w.state {
        WeaponState::Hidden => ask.out,
        WeaponState::Ready => !ask.out,
        _ => false,
    };
    HuntInput {
        toggle_weapon: toggle,
        fire: ask.out && ask.fire,
        ..Default::default()
    }
}

/// The carried weapon after `w.current`, round to the first (itself when
/// it's the only one).
pub fn next_carried(w: &Weapons) -> Option<usize> {
    let n = w.info.len();
    (1..=n)
        .map(|k| (w.current + k) % n)
        .find(|&i| w.carried(i) && w.rounds(i) > 0)
}

impl Holster {
    pub fn new(left_handed: bool) -> Self {
        Self {
            dominant: if left_handed { 0 } else { 1 },
            ..Default::default()
        }
    }

    /// This frame's ask and the gun's pose (tracking space), from the
    /// controllers or, without them, the pad and the head.
    pub fn read(&mut self, f: &Frame) -> (Ask, Pose) {
        use c2_pad::Action as Pad;
        let (d, o) = (self.dominant, 1 - self.dominant);
        let i = &f.input;
        match (i.grip[d], i.pointer[d]) {
            (Some(grip), Some(point)) => (
                Ask {
                    out: i.grab[d],
                    fire: i.trigger[d],
                    next: i.select[o] && !i.grab[d],
                },
                Pose {
                    pos: grip.pos,
                    rot: point.rot,
                },
            ),
            _ => {
                if i.pad.pressed(Pad::Draw) {
                    self.pad_out = !self.pad_out;
                }
                let rot = f.eyes[0].rot;
                (
                    Ask {
                        out: self.pad_out,
                        fire: i.pad.held(Pad::Fire),
                        next: i.pad.pressed(Pad::NextWeapon) && !self.pad_out,
                    },
                    Pose {
                        pos: f.head() + rot * FLOAT,
                        rot,
                    },
                )
            }
        }
    }

    /// After the hunt's step: a shot made buzzes the gun hand.
    pub fn after(&mut self, shots_made: u32) {
        if shots_made > self.shots {
            self.buzz[self.dominant] = Some(SHOT_BUZZ);
        }
        self.shots = shots_made;
    }

    /// The buzz to start (once).
    pub fn take_buzz(&mut self) -> [Option<Buzz>; 2] {
        std::mem::take(&mut self.buzz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_core::game::{WeaponAnims, WeaponInfo};
    use c2_formats::bits::Bits;

    fn weapons(carried: &[usize]) -> Weapons {
        let info = WeaponInfo::from_def(&c2_formats::res_txt::WeaponDef {
            shots: Some(5),
            ..Default::default()
        });
        let mut b = Bits::NONE;
        for &c in carried {
            b.set(c);
        }
        Weapons::new(vec![info; 4], vec![WeaponAnims::uniform(100); 4], b, false)
    }

    #[test]
    fn the_grip_draws_and_puts_away_from_rest() {
        let mut w = weapons(&[1]);
        let held = Ask {
            out: true,
            fire: true,
            next: false,
        };
        assert!(input(held, &w).toggle_weapon, "hidden: drawn");
        w.state = WeaponState::Drawing;
        assert!(!input(held, &w).toggle_weapon, "not again while drawing");
        w.state = WeaponState::Ready;
        let i = input(held, &w);
        assert!(!i.toggle_weapon && i.fire);
        let let_go = Ask {
            fire: true,
            ..Ask::default()
        };
        let i = input(let_go, &w);
        assert!(i.toggle_weapon && !i.fire, "let go: put away, no shot");
    }

    #[test]
    fn the_next_weapon_is_the_next_carried() {
        let mut w = weapons(&[0, 2]);
        assert_eq!(w.current, 0);
        assert_eq!(next_carried(&w), Some(2));
        w.current = 2;
        assert_eq!(next_carried(&w), Some(0));
        let w = weapons(&[3]);
        assert_eq!(next_carried(&w), Some(3), "the only one");
        assert_eq!(next_carried(&weapons(&[])), None);
    }

    #[test]
    fn a_held_gun_points_and_shoots_its_way() {
        let place = Place {
            pos: Vec3::new(100.0, 50.0, 0.0),
            rot: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            scale: 2.0,
            grip: Vec3::new(0.0, -1.0, 0.0),
        };
        // The grip lands at the hand.
        assert!(place.point(place.grip).distance(place.pos) < 1e-4);
        // A quarter turn left: the model's -z (forward) points to -x.
        let p = place.point(Vec3::new(0.0, -1.0, -10.0));
        assert!(p.distance(Vec3::new(80.0, 50.0, 0.0)) < 1e-3, "{p}");
        let mut h = Holster::new(false);
        h.after(0);
        assert_eq!(h.take_buzz(), [None, None]);
        h.after(1);
        assert_eq!(h.take_buzz(), [None, Some(SHOT_BUZZ)]);
        assert_eq!(h.take_buzz(), [None, None], "once");
        assert_eq!(Holster::new(true).dominant, 0);
    }
}
