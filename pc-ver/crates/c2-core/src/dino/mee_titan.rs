//! The Modder's Edition Engine's AI 28, a flyer that hunts
//! (`Characters.cpp: AnimateTitan`; it dies as the other flyers do,
//! `AnimateIcthDead`, [`super::mee_flyer::animate_dead`]).
//!
//! It is placed on the ground, where it walks, idles and runs like a hunter.
//! It takes off now and then while calm, and when alarmed by a hunter beyond
//! `flydist` or far above or below it. A calm or fleeing one flaps up, glides
//! and in time lands (never on water). An attacking one climbs, flaps, glides
//! or dives (`divspd`) by its height over the hunter, and kills when about
//! level with him.
//!
//! Kept from the original: alarmed on the ground beyond `flydist`, the
//! airborne flag is set one step and cleared the next (it is still on the
//! ground), so it takes off only if an animation ends on a step that has it
//! set.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;

use super::huntable::{calm_phase, end_phase, try_kill, wander, water_flag, World};
use super::mee::{ai_info, AiInfo, MeeInfo};
use super::{
    corrected_alpha, delta_func, find_vector_alpha, flee, sgn, wrap_angle, Character, Ctx, Species,
    CS_ON_WATER, PI,
};

/// `goto TBEGIN` limit, as in [`super::huntable`].
const MAX_RETHINK: usize = 16;

/// A flyer lower than this over dry ground has landed.
const TOUCHDOWN: f32 = 50.0;
/// Heights above the ground or water of a calm or fleeing flight: flapping
/// ends above `CEILING`; a glide turns back to flapping below `CRUISE_FLOOR`,
/// or, once it wants to land, lands below `APPROACH`; a take-off ends above
/// `CLIMBED`.
const CEILING: f32 = 5800.0;
const CRUISE_FLOOR: f32 = 3800.0;
const APPROACH: f32 = 1200.0;
const CLIMBED: f32 = 1024.0;

/// What the thinking part of a step leaves for the rest of it.
struct Thought {
    target: (f32, f32),
    pdist: f32,
    fleeing: bool,
}

pub fn animate(
    c: &mut Character,
    index: usize,
    sp: &Species,
    m: &MeeInfo,
    ctx: &mut Ctx<'_>,
    w: &mut World<'_>,
) {
    let a = ai_info(c.ai);
    let dt = ctx.dt;
    let old_phase = c.phase;
    let old_ftime = c.ftime;
    let kill = m.kill(c.kill_type);
    let eating = |c: &Character| kill.is_some_and(|k| c.phase == k.anim);

    let alert_init =
        c.state == 2 || (c.state == 0 && w.pack.as_ref().is_some_and(|p| p.alert_prev));
    if alert_init {
        c.state = 1;
        c.phase = if c.gliding { m.fly } else { m.run };
    }

    let thought = think(c, index, sp, m, ctx, w, &a);
    let on_water = c.state_f & CS_ON_WATER != 0;
    steer(c, m, ctx, w, &a, &thought);

    c.process_prev_phase(sp, dt);
    let mut new_phase = false;
    c.ftime += dt;
    if c.ftime >= sp.time(c.phase) {
        c.ftime %= sp.time(c.phase);
        if eating(c) && kill.is_some_and(|k| k.dont_loop) {
            c.phase = m.walk;
            c.state = 0;
        }
        new_phase = true;
    }
    if !eating(c) {
        let fly_dist = ctx
            .view_r
            .saturating_mul(m.fly_dist)
            .saturating_add(ctx.opt_agres / a.agress_multi.max(1)) as f32
            * if alert_init { 1.0 } else { 1.5 };
        take_off_or_touch_down(c, m, ctx, thought.pdist, fly_dist);
        select_phase(c, m, ctx, &thought, new_phase, on_water);
    }

    // ENDPSELECT. In the air the gait time is not carried over.
    if c.gliding {
        if old_phase != c.phase || new_phase {
            c.activate_fx(index, sp, ctx);
        }
        if old_phase != c.phase {
            if !new_phase {
                c.ftime = 0;
            }
            if c.pp_morph_time > 128 {
                c.prev_phase = old_phase;
                c.prev_pf_time = old_ftime;
                c.pp_morph_time = 0;
            }
        }
        c.ftime %= sp.time(c.phase);
    } else {
        end_phase(c, index, sp, m, ctx, old_phase, old_ftime, new_phase);
    }

    let eats = eating(c);
    let drspd = if eats || c.idle_group.is_some() {
        heading_error(c)
    } else {
        turn(c, m, dt, &a, on_water)
    };
    advance(c, m, ctx, w, &a, drspd, eats, on_water);
}

/// From `TBEGIN` to `NOTHINK`: attack or flee, kill, or roam.
fn think(
    c: &mut Character,
    index: usize,
    sp: &Species,
    m: &MeeInfo,
    ctx: &mut Ctx<'_>,
    w: &mut World<'_>,
    a: &AiInfo,
) -> Thought {
    let mut rethink = 0;
    loop {
        rethink += 1;
        let target = (c.tgx - c.pos[0], c.tgz - c.pos[2]);
        let tdist = (target.0 * target.0 + target.1 * target.1).sqrt();
        // Distance from the head.
        let playerdx = ctx.target.view.x - c.pos[0] - c.lookx * 108.0;
        let playerdz = ctx.target.view.z - c.pos[2] - c.lookz * 108.0;
        let pdist = (playerdx * playerdx + playerdz * playerdz).sqrt();
        let mut done = Thought {
            target,
            pdist,
            fleeing: false,
        };
        let on_water = water_flag(c, m, ctx);
        if m.kill(c.kill_type).is_some_and(|k| c.phase == k.anim) {
            return done;
        }
        if !ctx.target.view.alive {
            c.state = 0;
        }

        if c.state != 0 {
            c.idle_group = None;
            let mut a_dist =
                ctx.view_r
                    .saturating_mul(m.aggress)
                    .saturating_add(ctx.opt_agres / a.agress_multi.max(1)) as f32;
            if c.gliding {
                a_dist *= 2.0;
            }
            // In the air it also gives up on a hunter far above it. A
            // survival wave's never backs off (ours).
            let mut fleeing = c.wave == 0
                && (pdist > a_dist
                    || (c.gliding && ctx.target.view.y - c.pos[1] > pdist)
                    || m.aggress <= 0
                    || !ctx.target.aware
                    || (m.defensive && !c.damaged)
                    || (m.fear_shot && c.damaged)
                    || (m.fear_hear_shot && ctx.target.heard_shot));
            if !fleeing {
                if let Some(p) = w.pack.as_deref_mut() {
                    p.attack = true;
                }
            }
            if w.pack.as_ref().is_some_and(|p| p.attack_prev) {
                fleeing = false;
            }
            done.fleeing = fleeing;
            if fleeing {
                flee_from(c, ctx, w, (playerdx, playerdz), pdist);
            } else {
                c.tgx = ctx.target.view.x;
                c.tgz = ctx.target.view.z;
                c.tgtime = 0;
                if let Some(p) = w.pack.as_deref_mut() {
                    p.alert = true;
                }
            }
            try_kill(c, index, m, ctx, pdist, on_water);
        }

        if rethink < MAX_RETHINK
            && pdist > ((ctx.render_r + 20) * 256) as f32
            && c.replace_forward_in(sp, ctx, w.group)
        {
            continue;
        }

        if c.state == 0 {
            c.afraid_time = 0;
            let reached = if c.gliding { 1024.0 } else { 456.0 };
            if rethink < MAX_RETHINK && wander(c, sp, w, ctx, tdist, reached, a.target_distance) {
                continue;
            }
        }
        return done;
    }
}

/// Heads away from the hunter until the fright runs out (and the pack's
/// alarm with it). With bounded fleeing, within its limits.
fn flee_from(
    c: &mut Character,
    ctx: &mut Ctx<'_>,
    w: &mut World<'_>,
    (playerdx, playerdz): (f32, f32),
    pdist: f32,
) {
    let l = pdist.max(1e-6);
    if let Some(lim) = ctx.flee {
        let away = (-playerdx / l, -playerdz / l);
        let aware = ctx.target.aware;
        let habitat = if c.gliding {
            flee::Habitat {
                group: w.group,
                medium: flee::Medium::Air,
            }
        } else {
            flee::Habitat::land(w.group)
        };
        match flee::step(c, ctx, lim, habitat, away, pdist, aware) {
            Some((tx, tz)) => (c.tgx, c.tgz) = (tx, tz),
            None => c.afraid_time = 0,
        }
    } else {
        c.tgx = c.pos[0] - playerdx / l * 2048.0;
        c.tgz = c.pos[2] - playerdz / l * 2048.0;
    }
    c.tgtime = 0;
    c.afraid_time -= ctx.dt;
    let calm = match w.pack.as_deref_mut() {
        Some(p) if c.afraid_time > 0 => {
            p.alert = true;
            false
        }
        Some(p) => !p.alert_prev,
        None => c.afraid_time <= 0,
    };
    if calm {
        c.afraid_time = 0;
        c.state = 0;
    }
}

/// `NOTHINK`: the heading wanted, weaving while alarmed; on the ground also
/// around obstacles.
fn steer(
    c: &mut Character,
    m: &MeeInfo,
    ctx: &mut Ctx<'_>,
    w: &World<'_>,
    a: &AiInfo,
    t: &Thought,
) {
    if t.pdist < a.pw_min && !c.gliding {
        c.no_find_cnt = 0;
    }
    if c.no_find_cnt != 0 && !c.gliding {
        c.no_find_cnt -= 1;
    } else {
        c.tgalpha = corrected_alpha(find_vector_alpha(t.target.0, t.target.1), c.alpha);
        let weave_range = m.weave_range * if c.gliding { 3.0 } else { 1.0 };
        if c.state != 0 && t.pdist > weave_range && !m.dont_weave {
            c.tgalpha +=
                (c.tgalpha_offset + ctx.real_time as f32 / 824.0).sin() / a.tga_increment.max(1e-3);
            wrap_angle(&mut c.tgalpha);
        }
    }
    if !c.gliding {
        let avoid = w.group.map_or(&[][..], |g| &g.avoid);
        c.look_for_a_way_avoid(ctx.area, !m.can_swim, true, avoid);
        if c.no_way_cnt > a.no_way_cnt_min {
            c.no_way_cnt = 0;
            c.no_find_cnt = a.no_find_way_med + ctx.rng.r_rand(a.no_find_way_range);
        }
    }
    wrap_angle(&mut c.tgalpha);
}

/// Alarmed by a hunter beyond `fly_dist`, it means to fly; low over dry
/// ground and not taking off, it has landed.
fn take_off_or_touch_down(
    c: &mut Character,
    m: &MeeInfo,
    ctx: &Ctx<'_>,
    pdist: f32,
    fly_dist: f32,
) {
    if !c.gliding && c.state != 0 && pdist > fly_dist {
        c.gliding = true;
        return;
    }
    let up = ctx.area.land_up_h(c.pos[0], c.pos[2]);
    let dry = up <= ctx.area.land_height(c.pos[0], c.pos[2]);
    if dry && c.pos[1] < up + TOUCHDOWN && c.phase != m.takeoff {
        c.gliding = false;
    }
}

/// Starts a take-off.
fn take_off(c: &mut Character, m: &MeeInfo) {
    c.beta = 0.0;
    c.gamma = 0.0;
    c.phase = m.takeoff;
}

fn select_phase(
    c: &mut Character,
    m: &MeeInfo,
    ctx: &mut Ctx<'_>,
    t: &Thought,
    new_phase: bool,
    on_water: bool,
) {
    if new_phase {
        if c.state == 0 && ctx.rng.r_rand(50) == 2 {
            c.gliding = true;
        }
        if c.gliding {
            if c.state == 0 || t.fleeing {
                cruise(c, m, ctx);
            } else {
                attack_flight(c, m, ctx, t.pdist);
            }
        } else {
            c.shake_time = 0;
            if c.state == 0 {
                if calm_phase(c, m, ctx, on_water) {
                    return;
                }
            } else {
                c.phase = m.run;
                // Too far above or below to run at.
                if (c.pos[1] - ctx.target.view.y).abs() > t.pdist / 2.0 {
                    take_off(c, m);
                    c.gliding = true;
                }
            }
        }
    }
    if c.idle_group.is_none() && !c.gliding {
        let turning = (c.tgalpha - c.alpha).abs();
        c.phase = if c.state != 0 && (turning < 1.0 || turning > 2.0 * PI - 1.0) {
            m.run
        } else {
            m.walk
        };
    }
    if m.can_swim && on_water {
        c.phase = m.swim;
    }
}

/// A calm or fleeing flight's next animation: up, glide, and in the end
/// down (flapping on over water). `shake_time` counts the calm animations
/// until it wants to land.
fn cruise(c: &mut Character, m: &MeeInfo, ctx: &mut Ctx<'_>) {
    if c.state == 0 && c.shake_time != 0 {
        c.shake_time -= 1;
    }
    let up = ctx.area.land_up_h(c.pos[0], c.pos[2]);
    let above = c.pos[1] - up;
    if c.phase == m.fly {
        if above > CEILING {
            c.phase = m.glide;
        }
    } else if c.phase == m.glide {
        if c.shake_time != 0 {
            if above < CRUISE_FLOOR {
                c.phase = m.fly;
            }
        } else if above < APPROACH {
            let wet = up > ctx.area.land_height(c.pos[0], c.pos[2]);
            c.phase = if wet { m.fly } else { m.land };
        }
    } else if c.phase == m.takeoff {
        if above > CLIMBED {
            c.phase = m.fly;
        }
    } else if c.phase != m.land {
        take_off(c, m);
        c.shake_time = 25 + ctx.rng.r_rand(150);
    }
}

/// An attacking flight's next animation, by its height over the hunter and
/// whether it is turned towards him.
fn attack_flight(c: &mut Character, m: &MeeInfo, ctx: &Ctx<'_>, pdist: f32) {
    c.shake_time = 0;
    if ![m.takeoff, m.glide, m.fly, m.dive].contains(&c.phase) {
        take_off(c, m);
        return;
    }
    let mut off = (c.alpha - c.tgalpha).abs();
    if off > PI {
        off -= PI;
    }
    let player_y = ctx.target.view.y;
    let above = c.pos[1] - player_y;
    let level = || {
        if above > 600.0 {
            m.glide
        } else {
            m.fly
        }
    };
    c.phase = if off > PI / 2.0 {
        if above < pdist / 2.0 {
            m.takeoff
        } else {
            level()
        }
    } else if above < 256.0 && pdist > 2048.0 {
        m.takeoff
    } else if above > pdist / (1.4 * m.dive_speed) {
        m.dive
    } else {
        level()
    };
}

/// How far its heading is from the one wanted.
fn heading_error(c: &Character) -> f32 {
    let d = (c.tgalpha - c.alpha).abs();
    if d > PI {
        2.0 * PI - d
    } else {
        d
    }
}

/// Turns towards `tgalpha`; wider and slower in the air. Returns the
/// heading error before turning.
fn turn(c: &mut Character, m: &MeeInfo, dt: i32, a: &AiInfo, on_water: bool) -> f32 {
    let dalpha = (c.tgalpha - c.alpha).abs();
    let drspd = heading_error(c);
    let air = c.gliding;
    let mut currspeed = if drspd > 0.02 {
        if c.tgalpha > c.alpha {
            0.6 + drspd * 1.2
        } else {
            -0.6 - drspd * 1.2
        }
    } else {
        0.0
    };
    if c.afraid_time != 0 && !air {
        currspeed *= 2.5;
    }
    if air {
        currspeed /= 2.0;
    }
    if dalpha > PI {
        currspeed *= -1.0;
    }
    if (on_water || c.phase == m.walk) && !air {
        currspeed /= 1.4;
    }
    let rate = if air {
        460.0
    } else if c.afraid_time != 0 {
        160.0
    } else {
        180.0
    };
    delta_func(&mut c.rspeed, currspeed, dt as f32 / rate);
    let bend = if air {
        (drspd / 2.0).min(PI / 10.0)
    } else {
        (drspd / a.target_bend_rot_spd).min(PI / 5.0)
    } * sgn(currspeed);
    let rate = if bend.abs() > c.bend.abs() {
        800.0
    } else if air {
        400.0
    } else {
        600.0
    };
    delta_func(&mut c.bend, bend, dt as f32 / rate);
    let rspd = c.rspeed * dt as f32 / 1024.0;
    if drspd < rspd.abs() {
        c.alpha = c.tgalpha;
    } else {
        c.alpha += rspd;
    }
    if c.alpha > PI * 2.0 {
        c.alpha -= PI * 2.0;
    }
    if c.alpha < 0.0 {
        c.alpha += PI * 2.0;
    }
    drspd
}

/// Movement: through the air unhindered, or over the ground.
#[allow(clippy::too_many_arguments)]
fn advance(
    c: &mut Character,
    m: &MeeInfo,
    ctx: &mut Ctx<'_>,
    w: &World<'_>,
    a: &AiInfo,
    drspd: f32,
    eating: bool,
    on_water: bool,
) {
    let t = ctx.dt as f32;
    c.lookx = c.alpha.cos();
    c.lookz = c.alpha.sin();
    let mut curspeed = 0.0;
    for (phase, speed) in [
        (m.run, m.run_speed * ctx.run_k),
        (m.walk, m.walk_speed),
        (m.fly, m.fly_speed),
        (m.glide, m.glide_speed),
        (m.takeoff, m.takeoff_speed),
        (m.dive, m.dive_speed),
        (m.land, m.land_speed),
    ] {
        if c.phase == phase {
            curspeed = speed;
        }
    }
    // As in `huntable`: a missing swimAnim aliases phase zero.
    if on_water && m.can_swim && c.phase == m.swim {
        curspeed = m.swim_speed;
    }
    if eating {
        curspeed = 0.0;
    }
    if drspd > PI / 2.0 {
        curspeed *= 2.0 - 2.0 * drspd / PI;
    }
    // Height gained or lost, units per ms.
    for (phase, climb) in [
        (m.fly, 1.0 / 5.0),
        (m.takeoff, 1.0 / 4.0),
        (m.glide, -1.0 / 10.0),
        (m.land, -1.0),
        (m.dive, -1.0),
    ] {
        if c.phase == phase {
            c.pos[1] += t * climb;
        }
    }

    if c.gliding {
        delta_func(&mut c.vspeed, curspeed * c.scale, t / 2024.0);
        c.pos[0] += c.lookx * c.vspeed * t;
        c.pos[2] += c.lookz * c.vspeed * t;
        c.tggamma = (c.rspeed / 1.5).clamp(-PI / 3.0, PI / 3.0);
        delta_func(&mut c.gamma, c.tggamma, t / 3048.0);
        return;
    }
    delta_func(&mut c.vspeed, curspeed, t / 500.0);
    let k = c.vspeed * t * c.scale;
    let avoid = w.group.map_or(&[][..], |g| &g.avoid);
    c.move_character_avoid(ctx.area, c.lookx * k, c.lookz * k, !m.can_swim, avoid);
    c.pos[1] = c.pos[1].max(ctx.area.land_height(c.pos[0], c.pos[2]));
    if on_water && m.can_swim {
        c.pos[1] = ctx.area.land_up_h(c.pos[0], c.pos[2]) - m.swim_below() * c.scale;
        c.beta /= 2.0;
        c.tggamma = 0.0;
    } else {
        let [b, g, bl, gl] = a.y_beta_gamma;
        c.think_y_beta_gamma(ctx.area, ctx.dt, b, g, bl, gl);
    }
    c.tggamma += c.rspeed
        / if c.phase == m.walk {
            a.walk_target_gamma_rot
        } else {
            a.target_gamma_rot
        };
    delta_func(&mut c.gamma, c.tggamma, t / 1624.0);
}
