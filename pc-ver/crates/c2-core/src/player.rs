//! The hunter: `Hunt2.cpp: ProcessPlayerMovement`, `ProcessSlide` and the
//! Y-movement / swimming part of `ProcessControls`.
//!
//! Units follow the original: positions in world units, speeds in units per
//! millisecond (`VSpeed`, `SSpeed`), `YSpeed` in units per second, angles in
//! radians with `alpha` = yaw (forward is `(sin a, 0, -cos a)`) and `beta` =
//! pitch (positive looks down).

#[cfg(not(feature = "std"))]
#[cfg_attr(test, allow(unused_imports))]
use crate::portable_math::FloatMath;
use alloc::vec::Vec;

use crate::area::Area;
use crate::CELL;

mod fly;

/// Standing eye height (`HeadY`); crouching goes down to 110.
pub const HEAD_STAND: f32 = 220.0;
pub const HEAD_CROUCH: f32 = 110.0;

/// Scuba gear (not in the original): the top speed diving under water
/// (0.3 without it, as crouched) and swimming at the surface (0.25), in
/// units per millisecond. Running on land (0.7) stays the fastest.
pub const SCUBA_DIVE_SPEED: f32 = 0.5;
pub const SCUBA_SWIM_SPEED: f32 = 0.4;

/// One tick's controls, already mapped from keys/mouse.
#[derive(Debug, Clone, Copy, Default)]
pub struct Controls {
    pub forward: bool,
    pub backward: bool,
    pub strafe_left: bool,
    pub strafe_right: bool,
    pub turn_left: bool,
    pub turn_right: bool,
    /// `kfLookUp` / `kfLookDn` (keyboard pitch).
    pub look_up: bool,
    pub look_down: bool,
    pub crouch: bool,
    pub jump: bool,
    /// `RunMode` (toggled with the run key in the original).
    pub run: bool,
    /// Raw mouse motion in pixels since the last tick.
    pub mouse: (f32, f32),
    /// `OptMsSens`, 0..=255 (128 default).
    pub mouse_sens: f32,
}

/// Things that happened this tick, for sound and effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerEvent {
    Jump,
    Land,
    Step,
    StepWater,
    WaterIn,
    WaterOut,
}

#[derive(Debug, Clone)]
pub struct Player {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub alpha: f32,
    pub beta: f32,
    pub vspeed: f32,
    pub sspeed: f32,
    pub yspeed: f32,
    pub head_y: f32,
    /// Smoothed mouse velocity (`rav`, `rbv`).
    rav: f32,
    rbv: f32,
    /// Head bob (`stepdy`) and its last delta (`stepdd`).
    stepdy: f32,
    stepdd: f32,
    /// Recoil kick (`HeadBackR`): pushes the camera back and up, then settles.
    pub head_back_r: f32,
    pub swim: bool,
    /// Jump was held last tick (a jump needs a fresh press).
    jump_held: bool,
    pub underwater: bool,
    pub on_water: bool,
    /// Wears scuba gear ([`SCUBA_DIVE_SPEED`], [`SCUBA_SWIM_SPEED`]); set
    /// by the hunt from its options each tick.
    pub scuba: bool,
    /// Multiplayer session mode (NETWORK 3.8.1 movement and ground rule M).
    pub session: bool,
    /// Milliseconds since the hunt started (`RealTime`).
    pub time_ms: u32,
    /// Extra round obstacles `(x, z, radius)`: the trophy room's animals.
    pub obstacles: Vec<[f32; 3]>,
}

impl Player {
    /// `PlaceHunter`: on the ground at a landing cell.
    pub fn new(area: &Area, cell: (u16, u16)) -> Self {
        let (x, z) = (
            f32::from(cell.0) * CELL + 128.0,
            f32::from(cell.1) * CELL + 128.0,
        );
        let y = area.land_qh(x, z, f32::MAX);
        Self {
            x,
            y,
            z,
            alpha: 0.0,
            beta: 0.0,
            vspeed: 0.0,
            sspeed: 0.0,
            yspeed: 0.0,
            head_y: HEAD_STAND,
            rav: 0.0,
            rbv: 0.0,
            stepdy: 0.0,
            stepdd: 0.0,
            head_back_r: 0.0,
            swim: false,
            jump_held: false,
            underwater: false,
            on_water: false,
            scuba: false,
            session: false,
            time_ms: 0,
            obstacles: Vec::new(),
        }
    }

    /// Eye position (`CameraX/Y/Z`), including the recoil push-back.
    pub fn eye(&self) -> [f32; 3] {
        let (sa, ca) = self.alpha.sin_cos();
        [
            self.x - sa * self.head_back_r,
            self.y + self.head_y + self.stepdy,
            self.z + ca * self.head_back_r,
        ]
    }

    /// Camera yaw and pitch (`CameraAlpha/Beta`), including recoil tilt.
    pub fn camera_angles(&self) -> (f32, f32) {
        let a = self.alpha + self.head_back_r / 20000.0;
        let b = (self.beta - self.head_back_r / 10000.0).clamp(-1.26, 1.46);
        (a, b)
    }

    /// Advances `dt_ms` milliseconds.
    pub fn tick(&mut self, area: &Area, c: &Controls, dt_ms: u32, events: &mut Vec<PlayerEvent>) {
        let dt = dt_ms as f32;
        let delta_t = dt / 1000.0;
        self.time_ms = self.time_ms.wrapping_add(dt_ms);
        self.movement(area, c, dt, delta_t, events);
        self.vertical(area, c, delta_t, events);
    }

    fn movement(
        &mut self,
        area: &Area,
        c: &Controls,
        dt: f32,
        delta_t: f32,
        events: &mut Vec<PlayerEvent>,
    ) {
        // Mouse: accumulate, then decay (smoothing).
        let k = (c.mouse_sens + 64.0) / 600.0 / 192.0;
        self.rav += c.mouse.0 * k;
        self.rbv += c.mouse.1 * k;
        self.alpha += self.rav;
        self.beta += self.rbv;
        let decay = 2.0 + dt / 20.0;
        self.rav /= decay;
        self.rbv /= decay;

        // Acceleration and friction.
        if self.session {
            // NETWORK 3.8.1: pressed inputs start at once; released inputs fall
            // at 3000 units/s per second (`3.0` units/ms per second).
            let base = if self.swim {
                0.25
            } else if c.run && self.head_y == HEAD_STAND {
                0.7
            } else {
                0.3
            };
            let fwd_target = if c.forward && !c.backward {
                1.3 * base
            } else if c.backward && !c.forward {
                -base
            } else {
                0.0
            };
            let side_target = if c.strafe_right && !c.strafe_left {
                0.7 * base
            } else if c.strafe_left && !c.strafe_right {
                -0.7 * base
            } else {
                0.0
            };
            let approach = |v: f32, target: f32| {
                if target != 0.0 {
                    target
                } else if v > 0.0 {
                    (v - 3.0 * delta_t).max(0.0)
                } else {
                    (v + 3.0 * delta_t).min(0.0)
                }
            };
            self.vspeed = approach(self.vspeed, fwd_target);
            self.sspeed = approach(self.sspeed, side_target);
        } else {
            let toward = |v: f32| {
                if v > 0.0 {
                    (v - delta_t * 2.0).max(0.0)
                } else {
                    (v + delta_t * 2.0).min(0.0)
                }
            };
            if !(c.forward || c.backward) {
                self.vspeed = toward(self.vspeed);
            }
            if !(c.strafe_left || c.strafe_right) {
                self.sspeed = toward(self.sspeed);
            }
            let push = |v: &mut f32, pos: bool, neg: bool| {
                if pos {
                    *v += if *v > 0.0 { delta_t } else { delta_t * 4.0 };
                }
                if neg {
                    *v -= if *v < 0.0 { delta_t } else { delta_t * 4.0 };
                }
            };
            push(&mut self.vspeed, c.forward, c.backward);
            push(&mut self.sspeed, c.strafe_right, c.strafe_left);

            let max = if self.swim {
                if self.scuba {
                    SCUBA_SWIM_SPEED
                } else {
                    0.25
                }
            } else if self.underwater && self.scuba {
                SCUBA_DIVE_SPEED
            } else if c.run && self.head_y == HEAD_STAND {
                0.7
            } else {
                0.3
            };
            self.vspeed = self.vspeed.clamp(-max, max);
            self.sspeed = self.sspeed.clamp(-max, max);
        }

        // Deviation: the original jumps whenever the key is down and the
        // hunter stands, and stepping onto rising ground counts as landing,
        // so holding it climbs any slope in the air. A jump needs a press.
        let pressed = c.jump && !self.jump_held;
        self.jump_held = c.jump;
        if pressed && self.yspeed == 0.0 && !self.swim {
            self.yspeed = if self.session {
                800.0 + self.vspeed.abs() * 800.0
            } else {
                600.0 + self.vspeed.abs() * 600.0
            };
            events.push(PlayerEvent::Jump);
        }
        if c.turn_right {
            self.alpha += delta_t * 1.5;
        }
        if c.turn_left {
            self.alpha -= delta_t * 1.5;
        }
        if c.look_up {
            self.beta -= delta_t;
        }
        if c.look_down {
            self.beta += delta_t;
        }

        let (sa, ca) = self.alpha.sin_cos();
        // Underwater, forward follows the view pitch (`nv.y = -sin(beta)`).
        let (sb, cb) = self.beta.sin_cos();
        let (pitch_xz, fy) = if self.underwater {
            (cb, -sb * dt * self.vspeed)
        } else {
            (1.0, 0.0)
        };
        let (fx, fz) = (
            sa * pitch_xz * dt * self.vspeed,
            -ca * pitch_xz * dt * self.vspeed,
        );
        let (sx, sz) = (sa * dt * self.sspeed, -ca * dt * self.sspeed);
        // Sub-steps keep fast movement from tunnelling through objects.
        let mvi = 1 + dt_steps(dt);
        let n = mvi as f32;
        for _ in 0..mvi {
            self.x += fx / n;
            self.y += fy / n;
            self.z += fz / n;
            self.x -= sz / n;
            self.z += sx / n;
            area.check_collision(&mut self.x, &mut self.z, self.y);
            self.push_out_of_obstacles();
            if self.y <= area.land_qh_no_obj_with(self.x, self.z, self.session) + 16.0 {
                self.slide(area);
                self.slide(area);
            }
        }
        if self.y <= area.land_qh_no_obj_with(self.x, self.z, self.session) + 16.0 {
            self.slide(area);
            self.slide(area);
        }
    }

    /// Moves the hunter `d` units to his right (negative: left), stopped
    /// by what stops his walking (the hardcore hunt's dodge).
    pub fn shove(&mut self, area: &Area, d: f32) {
        let (sa, ca) = self.alpha.sin_cos();
        let n = 1 + (d.abs() / 32.0) as u32;
        for _ in 0..n {
            self.x += ca * d / n as f32;
            self.z += sa * d / n as f32;
            area.check_collision(&mut self.x, &mut self.z, self.y);
            self.push_out_of_obstacles();
        }
    }

    /// The tail of `CheckCollision` in the trophy room.
    fn push_out_of_obstacles(&mut self) {
        for &[ox, oz, cr] in &self.obstacles {
            let r = ((ox - self.x).powi(2) + (oz - self.z).powi(2)).sqrt();
            if r < cr && r > 0.0 {
                self.x -= (ox - self.x) * (cr - r) / r;
                self.z -= (oz - self.z) * (cr - r) / r;
            }
        }
    }

    /// `ProcessSlide`: slip toward lower ground on steep slopes.
    fn slide(&mut self, area: &Area) {
        if self.underwater {
            return;
        }
        let ch = area.land_qh_no_obj_with(self.x, self.z, self.session);
        const DIRS: [(f32, f32); 8] = [
            (-16.0, 0.0),
            (16.0, 0.0),
            (0.0, -16.0),
            (0.0, 16.0),
            (-12.0, -12.0),
            (12.0, -12.0),
            (-12.0, 12.0),
            (12.0, 12.0),
        ];
        let mut mh = ch;
        let mut sd = None;
        for (i, (dx, dz)) in DIRS.iter().enumerate() {
            let h = area.land_qh_no_obj_with(self.x + dx, self.z + dz, self.session);
            if h < mh {
                mh = h;
                sd = Some(i);
            }
        }
        let Some(i) = sd else { return };
        if mh >= ch - 16.0 {
            return;
        }
        let mut delta = (ch - mh) / 4.0;
        if i >= 4 {
            delta *= 0.7;
        }
        let (dx, dz) = DIRS[i];
        self.x += dx.signum() * delta * f32::from(u8::from(dx != 0.0));
        self.z += dz.signum() * delta * f32::from(u8::from(dz != 0.0));
    }

    fn vertical(&mut self, area: &Area, c: &Controls, delta_t: f32, events: &mut Vec<PlayerEvent>) {
        if self.head_back_r != 0.0 {
            self.head_back_r -= delta_t * (80.0 + (32.0 - (self.head_back_r - 32.0).abs()) * 4.0);
            if self.head_back_r <= 0.0 {
                self.head_back_r = 0.0;
            }
        }
        // Crouch / stand.
        if c.crouch || self.underwater {
            self.head_y = self.head_y.max(HEAD_CROUCH);
            self.head_y -= delta_t * (60.0 + (self.head_y - HEAD_CROUCH) * 5.0);
            self.head_y = self.head_y.max(HEAD_CROUCH);
        } else {
            self.head_y = self.head_y.min(HEAD_STAND);
            self.head_y += delta_t * (60.0 + (HEAD_STAND - self.head_y) * 5.0);
            self.head_y = self.head_y.min(HEAD_STAND);
        }

        let h = area.land_qh_with(self.x, self.z, self.y, self.session);
        let hu = area.land_ceil_h(self.x, self.z, self.y) - 64.0;

        // Gravity (in water: rise back up).
        if !self.underwater {
            if self.y > h {
                self.yspeed -= delta_t * 3000.0;
            }
        } else if self.yspeed < 0.0 {
            self.yspeed = (self.yspeed + delta_t * 4000.0).min(0.0);
        }
        self.y += self.yspeed * delta_t;

        // Ceiling.
        if self.y + self.head_y > hu {
            if self.yspeed > 0.0 {
                self.yspeed = -1.0;
            }
            self.y = hu - self.head_y;
            if self.y < h {
                self.y = h;
                self.head_y = (hu - self.y).max(HEAD_CROUCH);
            }
        }

        // Ground: ease up onto it, absorbing hard landings in the knees.
        if self.y < h {
            if self.yspeed < -800.0 {
                self.head_y += self.yspeed / 100.0;
            }
            self.y = self.y.max(h - 80.0);
            self.y = (self.y + (h - self.y + 32.0) * delta_t * 4.0).min(h);
            if self.yspeed < -600.0 {
                events.push(PlayerEvent::Land);
            }
            self.yspeed = 0.0;
        }

        // Swimming: holding jump in deep water floats at the surface.
        self.swim = false;
        if let Some(hwater) = area.water_surface_at(self.x, self.z) {
            if !self.underwater && c.jump && self.y < hwater - 148.0 {
                self.swim = true;
                self.y = hwater - 148.0;
                self.yspeed = 0.0;
            }
        }

        // Head bob and footsteps.
        let t = self.time_ms as f32;
        let prev = self.stepdy;
        self.stepdy = if self.swim {
            (t / 360.0).sin() * 20.0
        } else {
            (self.vspeed.abs() + self.sspeed.abs()).min(1.0) * (t / 80.0).sin() * 22.0
        };
        let d = self.stepdy - prev;
        if !self.underwater
            && self.y < h + 64.0
            && d < 0.0
            && self.stepdd >= 0.0
            && self.vspeed.abs() + self.sspeed.abs() > 0.0
        {
            events.push(if self.on_water {
                PlayerEvent::StepWater
            } else {
                PlayerEvent::Step
            });
        }
        self.stepdd = d;

        self.beta = self.beta.clamp(-1.26, 1.46);

        // Water state from the camera position.
        let [cx, cy, cz] = self.eye();
        let land_h = if self.session {
            area.land_height_m(cx, cz)
        } else {
            area.land_height(cx, cz)
        };
        let water_h = area.water_surface_at(cx, cz).filter(|&wl| wl > land_h);
        self.on_water = water_h.is_some_and(|wl| self.y <= wl);
        if self.underwater {
            self.underwater = water_h.is_some_and(|wl| wl - 4.0 >= cy);
            if !self.underwater {
                self.head_y += 20.0;
                events.push(PlayerEvent::WaterOut);
            }
        } else {
            self.underwater = water_h.is_some_and(|wl| wl + 28.0 >= cy);
            if self.underwater {
                self.head_y -= 20.0;
                events.push(PlayerEvent::WaterIn);
            }
        }
        if self.swim {
            // The original drifts swimmers slowly (+32 units/s on x and z).
            self.x += delta_t * 32.0;
            self.z += delta_t * 32.0;
        }
    }
}

/// `mvi = 1 + TimeDt / 16`.
fn dt_steps(dt: f32) -> u32 {
    (dt / 16.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(feature = "std"))]
    use alloc::vec;

    fn run(p: &mut Player, area: &Area, c: &Controls, ms: u32) -> Vec<PlayerEvent> {
        let mut ev = Vec::new();
        for _ in 0..ms / 10 {
            p.tick(area, c, 10, &mut ev);
        }
        ev
    }

    #[test]
    fn walks_at_capped_speed_on_flat_ground() {
        let area = Area::flat(10);
        let mut p = Player::new(&area, (500, 500));
        let ground = 10.0 * crate::H_SCALE;
        assert_eq!(p.y, ground);
        let (x0, z0) = (p.x, p.z);
        run(
            &mut p,
            &area,
            &Controls {
                forward: true,
                ..Default::default()
            },
            2000,
        );
        assert!((p.vspeed - 0.3).abs() < 1e-6, "walk cap");
        // alpha = 0 walks toward -z.
        assert!((p.x - x0).abs() < 1e-3);
        assert!(z0 - p.z > 400.0 && z0 - p.z < 600.0, "moved {}", z0 - p.z);
        assert_eq!(p.y, ground);
        run(
            &mut p,
            &area,
            &Controls {
                forward: true,
                run: true,
                ..Default::default()
            },
            2000,
        );
        assert!((p.vspeed - 0.7).abs() < 1e-6, "run cap");
    }

    #[test]
    fn jump_goes_up_and_lands() {
        let area = Area::flat(10);
        let mut p = Player::new(&area, (500, 500));
        let ground = p.y;
        let ev = run(
            &mut p,
            &area,
            &Controls {
                jump: true,
                ..Default::default()
            },
            100,
        );
        assert!(ev.contains(&PlayerEvent::Jump));
        assert!(p.y > ground + 40.0, "y {}", p.y);
        run(&mut p, &area, &Controls::default(), 2000);
        assert_eq!(p.y, ground);
        assert_eq!(p.yspeed, 0.0);
    }

    #[test]
    fn crouch_lowers_head_and_clamps_pitch() {
        let area = Area::flat(10);
        let mut p = Player::new(&area, (500, 500));
        run(
            &mut p,
            &area,
            &Controls {
                crouch: true,
                mouse: (0.0, 1e6),
                mouse_sens: 128.0,
                ..Default::default()
            },
            2000,
        );
        assert_eq!(p.head_y, HEAD_CROUCH);
        assert_eq!(p.beta, 1.46);
    }

    #[test]
    fn holding_jump_jumps_once() {
        let area = Area::flat(10);
        let mut p = Player::new(&area, (500, 500));
        let held = Controls {
            jump: true,
            ..Default::default()
        };
        let ev = run(&mut p, &area, &held, 3000);
        assert_eq!(ev.iter().filter(|e| **e == PlayerEvent::Jump).count(), 1);
        run(&mut p, &area, &Controls::default(), 100);
        let ev = run(&mut p, &area, &held, 100);
        assert!(ev.contains(&PlayerEvent::Jump), "a new press jumps again");
    }

    /// A flat area whose cells around the landing are under deep water.
    fn lake() -> Area {
        use c2_formats::map::MAP_SIZE;
        let mut area = Area::flat(2);
        area.rsc.waters = vec![c2_formats::rsc::Water {
            texture_index: 0,
            level: 40,
            transp: 1.0,
            fog_rgb: 0,
        }];
        for cz in 480..=520 {
            for cx in 480..=520 {
                let i = cz * MAP_SIZE + cx;
                area.map.flags[i] |= crate::area::cell_flags::WATER;
                area.map.water[i] = 0;
            }
        }
        area
    }

    #[test]
    fn scuba_gear_dives_and_swims_faster() {
        let area = lake();
        let forward = Controls {
            forward: true,
            ..Default::default()
        };
        for (scuba, dive) in [(false, 0.3), (true, SCUBA_DIVE_SPEED)] {
            let mut p = Player::new(&area, (500, 500));
            p.scuba = scuba;
            run(&mut p, &area, &forward, 2000);
            assert!(p.underwater, "scuba {scuba}");
            assert!(
                (p.vspeed - dive).abs() < 1e-6,
                "scuba {scuba}: {}",
                p.vspeed
            );
        }
        let swim = Controls {
            jump: true,
            ..forward
        };
        for (scuba, cap) in [(false, 0.25), (true, SCUBA_SWIM_SPEED)] {
            let mut p = Player::new(&area, (500, 500));
            p.scuba = scuba;
            run(&mut p, &area, &swim, 2000);
            assert!(p.swim && !p.underwater, "scuba {scuba}");
            assert!((p.vspeed - cap).abs() < 1e-6, "scuba {scuba}: {}", p.vspeed);
        }
    }

    #[test]
    fn scuba_gear_leaves_walking_and_running_alone() {
        let area = Area::flat(10);
        let mut p = Player::new(&area, (500, 500));
        p.scuba = true;
        let walk = Controls {
            forward: true,
            ..Default::default()
        };
        run(&mut p, &area, &walk, 2000);
        assert!((p.vspeed - 0.3).abs() < 1e-6, "walk cap");
        let sprint = Controls { run: true, ..walk };
        run(&mut p, &area, &sprint, 2000);
        assert!((p.vspeed - 0.7).abs() < 1e-6, "run cap");
    }

    #[test]
    fn session_381_movement_table() {
        struct Case {
            name: &'static str,
            forward: bool,
            backward: bool,
            strafe_left: bool,
            strafe_right: bool,
            run: bool,
            crouch: bool,
            exp_v: f32,
            exp_s: f32,
        }
        let area = Area::flat(10);
        let cases = [
            Case {
                name: "run forward",
                forward: true,
                backward: false,
                strafe_left: false,
                strafe_right: false,
                run: true,
                crouch: false,
                exp_v: 0.91,
                exp_s: 0.0,
            },
            Case {
                name: "run diagonal",
                forward: true,
                backward: false,
                strafe_left: false,
                strafe_right: true,
                run: true,
                crouch: false,
                exp_v: 0.91,
                exp_s: 0.49,
            },
            Case {
                name: "run backward",
                forward: false,
                backward: true,
                strafe_left: false,
                strafe_right: false,
                run: true,
                crouch: false,
                exp_v: -0.70,
                exp_s: 0.0,
            },
            Case {
                name: "run backward+left",
                forward: false,
                backward: true,
                strafe_left: true,
                strafe_right: false,
                run: true,
                crouch: false,
                exp_v: -0.70,
                exp_s: -0.49,
            },
            Case {
                name: "weapon out / walk forward",
                forward: true,
                backward: false,
                strafe_left: false,
                strafe_right: false,
                run: false,
                crouch: false,
                exp_v: 0.39,
                exp_s: 0.0,
            },
            Case {
                name: "weapon out / walk diagonal",
                forward: true,
                backward: false,
                strafe_left: false,
                strafe_right: true,
                run: false,
                crouch: false,
                exp_v: 0.39,
                exp_s: 0.21,
            },
            Case {
                name: "crouch forward",
                forward: true,
                backward: false,
                strafe_left: false,
                strafe_right: false,
                run: true,
                crouch: true,
                exp_v: 0.39,
                exp_s: 0.0,
            },
        ];
        for case in &cases {
            let mut p = Player::new(&area, (500, 500));
            p.session = true;
            let c = Controls {
                forward: case.forward,
                backward: case.backward,
                strafe_left: case.strafe_left,
                strafe_right: case.strafe_right,
                run: case.run,
                crouch: case.crouch,
                ..Default::default()
            };
            let mut ev = Vec::new();
            // 3.8.1 starts pressed inputs at once (after crouch settles).
            if case.crouch {
                run(&mut p, &area, &c, 2000);
            } else {
                p.tick(&area, &c, 16, &mut ev);
            }
            assert!(
                (p.vspeed - case.exp_v).abs() < 1e-5,
                "{}: vspeed {} != {}",
                case.name,
                p.vspeed,
                case.exp_v
            );
            assert!(
                (p.sspeed - case.exp_s).abs() < 1e-5,
                "{}: sspeed {} != {}",
                case.name,
                p.sspeed,
                case.exp_s
            );
        }

        // Diagonal run speed is ~1033.5 units/s, and release decays at 3000 units/s^2.
        let mut p = Player::new(&area, (500, 500));
        p.session = true;
        let mut ev = Vec::new();
        p.tick(
            &area,
            &Controls {
                forward: true,
                strafe_right: true,
                run: true,
                ..Default::default()
            },
            16,
            &mut ev,
        );
        let speed_units_s = p.vspeed.hypot(p.sspeed) * 1000.0;
        assert!(
            (speed_units_s - 1033.489).abs() < 0.5,
            "diagonal speed {speed_units_s}"
        );
        // Jump at full speed: 800 + 800 * 0.91 = 1528 units/s.
        p.tick(
            &area,
            &Controls {
                forward: true,
                run: true,
                jump: true,
                ..Default::default()
            },
            16,
            &mut ev,
        );
        assert!(ev.contains(&PlayerEvent::Jump));
        assert!(p.yspeed > 1400.0, "yspeed {}", p.yspeed);

        // Release: falls by 3.0 * 0.1 = 0.3 in 100 ms.
        p.tick(&area, &Controls::default(), 100, &mut ev);
        assert!((p.vspeed - 0.61).abs() < 1e-5, "decayed {}", p.vspeed);
    }

    #[test]
    fn session_381_swim_and_ground_rule_m() {
        let mut area = lake();
        // Twist cell (500, 500): Rule M gives 64.0 at centre, Rule P gives 0.0.
        area.map.height[500 * c2_formats::map::MAP_SIZE + 501] = 4;
        let mut p = Player::new(&area, (500, 500));
        p.session = true;
        let swim = Controls {
            forward: true,
            strafe_right: true,
            jump: true,
            ..Default::default()
        };
        run(&mut p, &area, &swim, 2000);
        assert!(p.swim && !p.underwater);
        assert!((p.vspeed - 0.325).abs() < 1e-5, "swim fwd {}", p.vspeed);
        assert!((p.sspeed - 0.175).abs() < 1e-5, "swim side {}", p.sspeed);
    }

    #[test]
    fn dry_mountain_with_stale_wmap_and_flags_does_not_trigger_water() {
        use crate::area::cell_flags;
        use c2_formats::map::MAP_SIZE;

        let mut area = Area::flat(50);
        area.rsc.waters = vec![c2_formats::rsc::Water {
            texture_index: 0,
            level: 40,
            transp: 1.0,
            fog_rgb: 0,
        }];
        // Sloped mountain tile with stale wmap = 0 and unrelated flags.
        let i = 500 * MAP_SIZE + 500;
        area.map.height[i + 1] = 60;
        area.map.water[i] = 0;
        area.map.flags[i] =
            cell_flags::REVERSE | cell_flags::NO_WAY | (3 << cell_flags::OBJ_DIR_SHIFT);

        let mut p = Player::new(&area, (500, 500));
        p.session = true;
        let walk = Controls {
            forward: true,
            ..Default::default()
        };
        let ev = run(&mut p, &area, &walk, 600);
        assert!(!p.on_water);
        assert!(!p.underwater);
        assert!(!ev.contains(&PlayerEvent::StepWater));

        // WATER2 tile where terrain height exceeds water_level.
        let j = 500 * MAP_SIZE + 502;
        area.map.water[j] = 0;
        area.map.flags[j] = cell_flags::WATER2;
        let mut p2 = Player::new(&area, (502, 500));
        p2.session = true;
        let ev2 = run(&mut p2, &area, &walk, 600);
        assert!(!p2.on_water);
        assert!(!ev2.contains(&PlayerEvent::StepWater));
    }

    #[test]
    fn hunter_elevated_above_water_level_is_not_on_water() {
        let area = lake();
        let mut p = Player::new(&area, (500, 500));
        p.y = area.water_level(500, 500).unwrap() + 100.0;
        let mut ev = Vec::new();
        p.tick(&area, &Controls::default(), 16, &mut ev);
        assert!(!p.on_water);
        assert!(!p.underwater);
        assert!(!ev.contains(&PlayerEvent::StepWater));
    }
}
