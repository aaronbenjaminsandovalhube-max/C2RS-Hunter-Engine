//! Fixed-tick hunt scheduling and player effects.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

use super::{GameEvent, Harm, Hook, Hunt, HuntInput, WeaponState};
use crate::area::Area;
use crate::dino::{hunt, Ctx, DinoEvent, HunterView, PI};
use crate::player::PlayerEvent;
use crate::ship::ShipEvent;
use c2_formats::car::Car;

impl Hunt {
    /// Advances one tick of `dt` ms.
    pub fn tick(
        &mut self,
        area: &Area,
        cars: &[Option<&Car>],
        input: &HuntInput,
        dt: i32,
        out: &mut Vec<GameEvent>,
    ) {
        self.tick_with_others(area, cars, input, dt, &[], out);
    }

    /// Advances one tick of `dt` ms with remote hunters visible to the AI.
    pub fn tick_with_others(
        &mut self,
        area: &Area,
        cars: &[Option<&Car>],
        input: &HuntInput,
        dt: i32,
        others: &[HunterView],
        out: &mut Vec<GameEvent>,
    ) {
        if self.opts.session {
            self.paused = false;
            self.opts.dynamic_night = None;
            self.hooks = None;
        }
        self.shield_ms = (self.shield_ms - dt).max(0);
        if !self.queued.is_empty() {
            out.append(&mut self.queued);
        }
        // The main loop skips processing while paused, unless dead (or in a
        // multiplayer session, which never pauses).
        if self.paused && self.health > 0 && !self.opts.session {
            return;
        }
        // Hardcore hunt: nothing moves until the zones are picked.
        if self.deploying().is_some() {
            // The exit prompt still leaves.
            self.exit_step(dt);
            return;
        }
        if self.time_stopped && self.free_observer() && self.health > 0 && !self.opts.session {
            self.stopped_tick(area, input, dt, out);
            return;
        }
        self.prof.start();
        self.real_time += dt;
        self.takt = self.takt.wrapping_add(1);
        // ProcessSyncro: health recovers 4 per ms while alive.
        if self.health > 0 {
            let full = self.rules.max_health;
            let regen = dt * super::scuba::HEALTH_REGEN;
            self.health = self.health.saturating_add(regen).min(full);
        }

        if let Some(d) = self.death {
            self.death_cam(area, d, dt);
        } else {
            if self.opts.trophy {
                let sp = &self.herd.species;
                self.player.obstacles.clear();
                self.player
                    .obstacles
                    .extend(self.herd.chars.iter().map(|c| {
                        [
                            c.pos[0],
                            c.pos[2],
                            sp.get(c.ctype).map_or(0.0, |s| s.info.radius),
                        ]
                    }));
            }
            let mut pev = Vec::new();
            // Hunt2.cpp: running only with the weapon away (the dialect's
            // `canRun` weapons too).
            let mut controls = input.controls;
            controls.run &= self.weapons.state == WeaponState::Hidden
                || self.weapons.mee().is_some_and(|m| m.can_run);
            // Classic survival has no jumping.
            controls.jump &= !self.classic_hunter();
            // The hunter relationship: running is a threat near an animal.
            if let Some(t) = self.herd.trust.as_deref_mut() {
                let moving = controls.forward
                    || controls.backward
                    || controls.strafe_left
                    || controls.strafe_right;
                t.running = controls.run && moving;
            }
            // Kept on the hunter across teleports and respawns.
            self.player.scuba = self.opts.scuba;
            self.player.session = self.opts.session;
            if !self.fly_step(area, input, dt) {
                self.player.tick(area, &controls, dt as u32, &mut pev);
            }
            self.apply_recoil(dt);
            self.prof.mark(0);
            self.player_effects(area, &pev);
            #[cfg(feature = "hunt-diagnostics")]
            self.prof.mark(0);
            out.extend(pev.into_iter().map(GameEvent::Player));
            #[cfg(feature = "hunt-diagnostics")]
            self.prof.mark(0);
            if self.player.underwater && self.health > 0 {
                // Drowning (slower with scuba gear's oxygen tank).
                let loss = self.harm(area, dt * self.drown_rate(), Harm::Drowning);
                self.health -= loss.unwrap_or(0);
                if self.health <= 0 {
                    self.kill_hunter(area, None, hunt::BREATH, true, out);
                }
            }
            self.poison_fog(area, dt, out);
            // Before the shot, which the held breath steadies.
            self.breath
                .tick(input.hold_breath && self.opts.rifle_sway, dt);
            self.weapon_input(area, cars, input, out);
            #[cfg(feature = "hunt-diagnostics")]
            self.prof.mark(0);
            self.ambience(area, dt, out);
            #[cfg(feature = "hunt-diagnostics")]
            self.prof.mark(0);
            self.binoculars(input, dt);
            self.note_scan(area);
            #[cfg(feature = "hunt-diagnostics")]
            self.prof.mark(0);
            self.calls(area, input, dt, out);
            #[cfg(feature = "hunt-diagnostics")]
            self.prof.mark(0);
            self.map_input(input, out);
            if self.weapons.state != WeaponState::Hidden || self.bin_mode {
                self.map_mode = false;
            }
            if !self.opts.trophy {
                self.path += dt as f32 * self.player.vspeed / 128.0;
                self.time_s += dt as f32 / 1000.0;
            }
        }
        self.weapon_step(dt, out);
        #[cfg(feature = "hunt-diagnostics")]
        self.prof.mark(0);
        self.animate_bullets(area, cars, dt, out);
        #[cfg(feature = "hunt-diagnostics")]
        self.prof.mark(0);
        self.track_step(dt);
        #[cfg(feature = "hunt-diagnostics")]
        self.prof.mark(0);
        self.prof.mark(1);

        let mut dev = Vec::new();
        let hv = self.hunter_view();
        // Predation's strikes wait for the hooks when they may change
        // them (`land_strikes`); else they land at once, and the hooks
        // hear of the kills after the herd's step.
        let hold = self.hooked("creature_damage");
        let tell = !hold && self.hooked("creature_kill");
        if let Some(p) = self.herd.predation.as_deref_mut() {
            p.held = hold.then(Vec::new);
            p.landed = tell.then(Vec::new);
        }
        let mut ctx = Ctx {
            area,
            rng: &mut self.rng,
            dt,
            real_time: self.real_time,
            hunter: hv,
            others,
            target: Default::default(),
            struck: None,
            opt_agres: self.opts.opt_agres,
            tranq: self.opts.tranq,
            view_r: self.opts.view_r,
            render_r: self.opts.render_r.max(self.opts.view_r),
            run_k: self.opts.dino_run_k,
            flee: None,
            eco: None,
            events: &mut dev,
        };
        if !self.opts.trophy && !self.frozen {
            self.herd.step_scheduled(&mut ctx, self.opts.distant_every);
            self.retry_replacements(area, dt);
        }
        if !self.frozen {
            self.step_aquatics(area, dt);
        }
        self.prof.mark(2);
        for e in dev {
            match e {
                DinoEvent::KillHunter {
                    index,
                    kind,
                    victim: Some(other),
                    ..
                } => {
                    if self.spared(index) {
                        continue;
                    }
                    out.push(GameEvent::RemoteHunterKilled {
                        other,
                        killer: index,
                        kind,
                    });
                }
                DinoEvent::KillHunter {
                    index,
                    kind,
                    scream,
                    victim: None,
                } => {
                    self.strike_hunter(area, index, kind, scream, out);
                }
                DinoEvent::BloodTrail { pos } if self.opts.blood => {
                    self.effects.blood_trail(area, &mut self.rng, pos);
                }
                DinoEvent::BloodTrail { .. } => {}
                DinoEvent::Splash { pos } => {
                    // AnimateDimorDead hitting the water: five rings.
                    for sc in [2.0, 2.5, 3.0, 3.5, 3.0] {
                        let (x, z) = (
                            pos[0] + self.rng.si_rand(128) as f32,
                            pos[2] + self.rng.si_rand(128) as f32,
                        );
                        self.effects.ring(area, x, z, sc);
                    }
                }
                DinoEvent::WaterSpray {
                    pos,
                    alpha,
                    scale,
                    spray,
                } => {
                    self.effects
                        .water_spray(area, &mut self.rng, pos, alpha, scale, &spray);
                }
                DinoEvent::Spray { pos } => {
                    let a = self.camera().1;
                    for _ in 0..3 {
                        let p = [
                            pos[0] + self.rng.si_rand(128) as f32,
                            pos[1],
                            pos[2] + self.rng.si_rand(128) as f32,
                        ];
                        self.effects.add(
                            area,
                            &mut self.rng,
                            p,
                            crate::effects::Part::Bubble,
                            10,
                            a,
                        );
                    }
                }
                _ => {}
            }
            out.push(GameEvent::Dino(e));
        }
        self.land_strikes(area);
        self.sync_killed_body(area);
        self.prof.mark(3);
        // AnimateProcesses: now and then, bubbles rise in deep water ahead.
        if self.takt & 63 == 0 {
            let (cam, a, _) = self.camera();
            let al = a + self.rng.si_rand(60) as f32 * PI / 180.0;
            let l = (1024 + self.rng.r_rand(3120)) as f32;
            let (x, z) = (cam[0] + al.sin() * l, cam[2] - al.cos() * l);
            if area.land_up_h(x, z) > area.land_height(x, z) + 256.0 {
                let n = 6 + self.rng.r_rand(6);
                self.effects.add(
                    area,
                    &mut self.rng,
                    [x, area.land_height(x, z), z],
                    crate::effects::Part::Bubble,
                    n,
                    a,
                );
            }
        }
        self.effects.step(area, dt, self.takt);
        if let Some(s) = &mut self.effects.snow {
            let wind = (self.wind.nv(), self.wind.speed);
            let at = (self.player.x, self.player.z);
            s.step(
                area,
                &mut self.rng,
                at,
                wind,
                self.player.alpha,
                self.real_time,
                dt,
            );
        }
        self.prof.mark(4);

        // AnimateProcesses: wind drifts every other frame.
        if self.takt & 1 != 0 {
            let turn = self.rng.si_rand(16) as f32 / 4096.0;
            let gust = self.rng.si_rand(400) as f32 / 6400.0;
            if !self.wind.locked {
                self.wind.alpha += turn;
                self.wind.speed += gust;
            }
        }
        if !self.wind.locked {
            self.wind.speed = self.wind.speed.clamp(4.0, 18.0);
        }
        let every = self.opts.afraid_every.max(1);
        if self.takt.is_multiple_of(every) {
            self.check_afraid_with(area, dt * every as i32, others);
        }
        self.prof.mark(5);
        if self.opts.trophy {
            self.process_trophy();
        } else if self.trophy_time > 0 {
            self.trophy_time -= dt;
            if self.trophy_time <= 0 {
                self.trophy_time = 0;
                self.trophy_body = None;
            }
        }
        self.exit_step(dt);
        self.survival_step(area, dt, out);
        self.teleport_step(area, dt, out);
        self.hardcore_step(area, dt, out);
        self.mission_step(dt, out);
        if (self.opts.observer || self.opts.trophy) && self.health > 0 {
            self.health = self.rules.max_health;
        }

        let mut sev = Vec::new();
        let player = [self.player.x, self.player.y, self.player.z];
        let (view_r, rt, anim) = (self.opts.view_r, self.real_time, self.ship_anim_ms);
        // While extraction flies the ship, trophy pickups wait.
        if !self.extraction_flies_ship() {
            self.ship
                .step(area, &mut self.herd, player, view_r, rt, dt, anim, &mut sev);
        }
        for e in sev {
            if let ShipEvent::Removed { index } = e {
                self.remove_character(index);
            }
            out.push(GameEvent::Ship(e));
        }
        self.prof.mark(6);
        self.prof.end();
    }

    /// Ripples from the hunter: wading, diving in or out, swimming.
    /// `Hunt2.cpp`: with the camera in a poisonous fog zone (above water),
    /// health is capped at 100000 and drains 64 per ms; death is
    /// `HUNT_EAT`, with the scream. Gameplay, so independent of whether the
    /// renderer draws the zones.
    pub(super) fn poison_fog(&mut self, area: &Area, dt: i32, out: &mut Vec<GameEvent>) {
        if self.health <= 0 || self.player.underwater {
            return;
        }
        // The fog volumes as scripts gave them, else the map's.
        let given = self
            .fogs
            .as_deref()
            .map(|g| crate::fog::with_given(&area.rsc.fogs, g));
        let zones = crate::fog::Zones::new(&area.map, given.as_deref().unwrap_or(&area.rsc.fogs));
        let Some(zone) = zones.camera_zone(self.player.eye()) else {
            return;
        };
        if !zones.is_mortal(zone) {
            return;
        }
        let Some(loss) = self.harm(area, dt * 64, Harm::Fog) else {
            return;
        };
        self.health = self.health.min(100_000) - loss;
        if self.health <= 0 {
            self.kill_hunter(area, None, hunt::EAT, true, out);
        }
    }

    /// The health the hunter loses to `cause` this tick, `amount` unless a
    /// hook changes it; `None` when a hook spares him.
    fn harm(&mut self, area: &Area, amount: i32, cause: Harm) -> Option<i32> {
        if !self.hooked("player_damage") {
            return Some(amount);
        }
        let mut hook = Hook::PlayerDamage { amount, cause };
        if self.hook(area, &mut hook) {
            return None;
        }
        match hook {
            Hook::PlayerDamage { amount, .. } => Some(amount.max(0)),
            _ => Some(amount),
        }
    }

    fn player_effects(&mut self, area: &Area, events: &[PlayerEvent]) {
        let [cx, _, cz] = self.player.eye();
        if !area
            .water_surface_at(cx, cz)
            .is_some_and(|wl| self.player.y <= wl)
        {
            return;
        }
        for e in events {
            match e {
                PlayerEvent::StepWater => self.effects.ring(area, cx, cz, 1.2),
                PlayerEvent::WaterIn | PlayerEvent::WaterOut => {
                    self.effects.ring(area, cx, cz, 2.0)
                }
                _ => {}
            }
        }
        if self.player.swim && self.takt & 31 == 0 {
            self.effects.ring(area, cx, cz, 1.5);
        }
    }
}

impl Hunt {
    /// The map key: the map on or off with the weapon put away (the
    /// original's rule); with `map_holsters`, pressed with a weapon out it
    /// puts the weapon away and opens once it is.
    fn map_input(&mut self, input: &HuntInput, out: &mut Vec<GameEvent>) {
        let can = !self.opts.trophy && self.health > 0 && !self.bin_mode;
        // Taking a weapon out (again) forgets the map asked for.
        if !can || input.toggle_weapon || input.select_weapon.is_some() {
            self.map_pending = false;
        }
        if input.toggle_map && can {
            if self.weapons.state == WeaponState::Hidden {
                self.map_mode = !self.map_mode;
                self.map_pending = false;
            } else if self.opts.map_holsters {
                self.map_pending = !self.map_pending;
            }
        }
        if self.map_pending {
            match self.weapons.state {
                WeaponState::Hidden => {
                    self.map_mode = true;
                    self.map_pending = false;
                }
                WeaponState::Ready if self.weapons.ftime == 0 => self.hide_weapon(out),
                _ => {}
            }
        }
    }
}
