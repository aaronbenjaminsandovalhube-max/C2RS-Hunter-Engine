//! The Modder's Edition Engine's shared AI (`Characters.cpp:
//! AnimateHuntable`, `AnimateDeadCommon`): one routine for the original's
//! herbivores and hunters (AI 10-17) and the dialect's Pachycephalosaurus
//! and Ice Age animals (19-27), steered by the AI's [`AiInfo`] constants
//! and the species' [`MeeInfo`]. Ported from the upstream release the mods
//! were made for; see docs/DECISIONS.md.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use alloc::{
    boxed::Box,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use c2_formats::mee::SpawnGroup;

use super::mee::{ai_info, mee_ai, IdleGroup, MeeInfo};
use super::{
    ai, angle_difference, corrected_alpha, delta_func, find_vector_alpha, flee, hunt, sgn,
    wrap_angle, Character, Ctx, Pack, Species, CS_ON_WATER, PI,
};
use crate::rng::MsRand;

/// What a character sees of the rest of the herd.
pub struct World<'a> {
    pub pack: Option<&'a mut Pack>,
    /// The pack leader's position.
    pub leader: Option<[f32; 3]>,
    pub group: Option<&'a SpawnGroup>,
}

/// `goto TBEGIN` repeats at most this often per step (the original has no
/// limit; a target place right next to the character could loop forever).
const MAX_RETHINK: usize = 16;

pub fn animate(
    c: &mut Character,
    index: usize,
    sp: &Species,
    m: &MeeInfo,
    ctx: &mut Ctx<'_>,
    w: &mut World<'_>,
) {
    let a = ai_info(c.ai);
    let raptor = a.raptor();
    let dt = ctx.dt;
    let mut new_phase = false;
    let old_phase = c.phase;
    let old_ftime = c.ftime;
    let kill = m.kill(c.kill_type);
    let eating = |c: &Character| kill.is_some_and(|k| c.phase == k.anim);
    let avoid = w.group.map_or(&[][..], |g| &g.avoid);

    if (!a.carnivore || a.ice_age) && c.afraid_time != 0 {
        c.afraid_time = (c.afraid_time - dt).max(0);
    }
    let mut alert_init = c.state == 2;
    if c.state == 0 && w.pack.as_ref().is_some_and(|p| p.alert_prev) {
        alert_init = true;
    }
    if alert_init && (ctx.target.view.alive || a.carnivore) {
        if !a.carnivore {
            new_phase = true;
        }
        if a.jumper && c.phase != m.jump {
            new_phase = true;
        }
        c.state = 1;
        if c.ai == ai::SPINO || c.ai == ai::CERAT {
            c.phase = m.run;
        }
    }

    // TBEGIN.
    let mut rethink = 0;
    let (targetdx, targetdz, pdist) = loop {
        rethink += 1;
        let targetdx = c.tgx - c.pos[0];
        let targetdz = c.tgz - c.pos[2];
        let tdist = (targetdx * targetdx + targetdz * targetdz).sqrt();
        // Distance from the mouth or horns.
        let head = match c.ai {
            ai::ALLO => 100.0 * c.scale,
            ai::CHASM
            | mee_ai::HOG
            | mee_ai::BRONT
            | mee_ai::BEAR
            | mee_ai::WOLF
            | mee_ai::RHINO
            | mee_ai::SMILO => 300.0 * c.scale,
            _ if a.carnivore => 108.0,
            _ => 0.0,
        };
        let playerdx = ctx.target.view.x - c.pos[0] - c.lookx * head;
        let playerdz = ctx.target.view.z - c.pos[2] - c.lookz * head;
        let pdist = (playerdx * playerdx + playerdz * playerdz).sqrt();
        let done = (targetdx, targetdz, pdist);

        let on_water = water_flag(c, m, ctx);

        if eating(c) {
            break done;
        }
        if !ctx.target.view.alive {
            c.state = 0;
        }

        if c.state != 0 {
            c.idle_group = None;
            let a_dist = if a.carnivore && (!a.ice_age || c.ai == mee_ai::WOLF) {
                (ctx.view_r * m.aggress + ctx.opt_agres / a.agress_multi.max(1)) as f32
            } else {
                if pdist < flee::PROXIMITY_UNITS
                    && c.ai != mee_ai::DEER
                    && (ctx.flee.is_none()
                        || !c.flight.active
                        || c.flight.pursued(ctx.target.aware, pdist))
                {
                    c.afraid_time = flee::PROXIMITY_FEAR_MS;
                }
                (a.agress_multi * m.aggress + ctx.opt_agres / 8) as f32
            };
            // A survival wave's never backs off (ours).
            let mut flee = c.wave == 0
                && (pdist > a_dist
                    || m.aggress <= 0
                    || !ctx.target.aware
                    || (m.defensive && !c.damaged)
                    || (m.fear_shot && c.damaged)
                    || (m.fear_hear_shot && ctx.target.heard_shot));
            if !flee {
                if let Some(p) = w.pack.as_deref_mut() {
                    p.attack = true;
                }
            }
            if w.pack.as_ref().is_some_and(|p| p.attack_prev) {
                flee = false;
            }
            if flee {
                let l = pdist.max(1e-6);
                if let Some(lim) = ctx.flee {
                    let away = (-playerdx / l, -playerdz / l);
                    let aware = ctx.target.aware;
                    match flee::step(
                        c,
                        ctx,
                        lim,
                        flee::Habitat::land(w.group),
                        away,
                        pdist,
                        aware,
                    ) {
                        Some((tx, tz)) => (c.tgx, c.tgz) = (tx, tz),
                        None => c.afraid_time = 0,
                    }
                } else {
                    c.tgx = c.pos[0] - playerdx / l * 2048.0;
                    c.tgz = c.pos[2] - playerdz / l * 2048.0;
                }
                c.tgtime = 0;
                if a.carnivore {
                    c.afraid_time -= dt;
                }
                let calm = match w.pack.as_deref_mut() {
                    Some(p) if c.afraid_time > 0 => {
                        p.alert = true;
                        false
                    }
                    Some(p) => !p.alert_prev,
                    None => c.afraid_time <= 0,
                };
                if calm {
                    if a.carnivore {
                        c.afraid_time = 0;
                    } else {
                        c.set_new_target_place_in(ctx.area, ctx.rng, a.target_distance, w.group);
                    }
                    c.state = 0;
                }
            } else {
                c.tgx = ctx.target.view.x;
                c.tgz = ctx.target.view.z;
                c.tgtime = 0;
                if a.carnivore {
                    if let Some(p) = w.pack.as_deref_mut() {
                        p.alert = true;
                    }
                }
            }
            if a.jumper
                && ctx.target.strikes()
                && !on_water
                && pdist < 1324.0 * c.scale
                && pdist > 900.0 * c.scale
                && angle_difference(c.alpha, find_vector_alpha(playerdx, playerdz)) < 0.2
            {
                c.phase = m.jump;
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
            if c.ai == ai::VELO || c.ai == ai::CERAT || !a.carnivore {
                c.afraid_time = 0;
            }
            if rethink < MAX_RETHINK
                && pdist < 1024.0
                && c.ai == mee_ai::DEER
                && !ctx.target.view.observer
            {
                c.state = 1;
                c.afraid_time = (6 + ctx.rng.r_rand(8)) * 1024;
                c.phase = m.run;
                continue;
            }
            if rethink < MAX_RETHINK && wander(c, sp, w, ctx, tdist, 456.0, a.target_distance) {
                continue;
            }
        }
        break done;
    };
    let on_water = c.state_f & CS_ON_WATER != 0;

    // NOTHINK.
    if pdist < a.pw_min && (a.carnivore || a.ice_age) {
        c.no_find_cnt = 0;
    }
    if c.no_find_cnt != 0 {
        c.no_find_cnt -= 1;
    } else {
        c.tgalpha = corrected_alpha(find_vector_alpha(targetdx, targetdz), c.alpha);
        if c.state != 0 && pdist > m.weave_range && !m.dont_weave {
            let rtd = if raptor { 824.0 } else { 1024.0 };
            c.tgalpha +=
                (c.tgalpha_offset + ctx.real_time as f32 / rtd).sin() / a.tga_increment.max(1e-3);
            wrap_angle(&mut c.tgalpha);
        }
    }

    c.look_for_a_way_avoid(ctx.area, !m.can_swim, true, avoid);
    if c.no_way_cnt > a.no_way_cnt_min {
        c.no_way_cnt = 0;
        c.no_find_cnt = a.no_find_way_med + ctx.rng.r_rand(a.no_find_way_range);
    }
    wrap_angle(&mut c.tgalpha);

    c.process_prev_phase(sp, dt);

    c.ftime += dt;
    if c.ftime >= sp.time(c.phase) {
        c.ftime %= sp.time(c.phase);
        if eating(c) && kill.is_some_and(|k| k.dont_loop) {
            c.phase = m.walk;
            c.state = 0;
        }
        new_phase = true;
    }

    // Select a new phase.
    'select: {
        if eating(c) {
            break 'select;
        }
        if a.jumper {
            if new_phase && old_phase == m.jump {
                c.phase = m.run;
                break 'select;
            }
            if c.phase == m.jump {
                break 'select;
            }
        }
        if new_phase {
            if c.state != 0 {
                c.phase = m.run;
            } else if calm_phase(c, m, ctx, on_water) {
                break 'select;
            }
        }
        if c.idle_group.is_none() {
            let turning = (c.tgalpha - c.alpha).abs();
            c.phase = if c.state == 0 {
                m.walk
            } else if !raptor || turning < 1.0 || turning > 2.0 * PI - 1.0 {
                m.run
            } else {
                m.walk
            };
        }
        if m.can_swim && on_water {
            c.phase = m.swim;
        }
        if c.ai != ai::CERAT && raptor && c.slide > 40 {
            c.phase = m.slide;
        }
    }

    // ENDPSELECT.
    end_phase(c, index, sp, m, ctx, old_phase, old_ftime, new_phase);

    // Turn.
    let dalpha = (c.tgalpha - c.alpha).abs();
    let drspd = if dalpha > PI {
        2.0 * PI - dalpha
    } else {
        dalpha
    };
    let skip_rot = (a.jumper && c.phase == m.jump) || eating(c) || c.idle_group.is_some();
    if !skip_rot {
        let turn = |base: f32, k: f32| {
            if drspd > 0.02 {
                if c.tgalpha > c.alpha {
                    base + drspd * k
                } else {
                    -base - drspd * k
                }
            } else {
                0.0
            }
        };
        let rspd = if raptor {
            let mut currspeed = turn(0.6, 1.2);
            if c.afraid_time != 0 {
                currspeed *= 2.5;
            }
            if dalpha > PI {
                currspeed *= -1.0;
            }
            if on_water || c.phase == m.walk {
                currspeed /= 1.4;
            }
            let rate = if c.afraid_time != 0 { 160.0 } else { 180.0 };
            delta_func(&mut c.rspeed, currspeed, dt as f32 / rate);
            let tgbend = (drspd / a.target_bend_rot_spd).min(PI / 5.0) * sgn(currspeed);
            let rate = if tgbend.abs() > c.bend.abs() {
                800.0
            } else {
                600.0
            };
            delta_func(&mut c.bend, tgbend, dt as f32 / rate);
            c.rspeed * dt as f32 / 1024.0
        } else {
            let mut currspeed = turn(a.rot1, a.rot2);
            if c.afraid_time != 0 {
                currspeed *= 1.5;
            }
            if dalpha > PI {
                currspeed *= -1.0;
            }
            // The original tests `State` here, not `StateF`: only walking
            // slows the turn.
            if c.state & CS_ON_WATER != 0 || c.phase == m.walk {
                currspeed /= 1.4;
            }
            delta_func(&mut c.rspeed, currspeed, dt as f32 / 400.0);
            let tgbend =
                (drspd / a.target_bend_rot_spd).min(PI / a.target_bend_min) * sgn(currspeed);
            let rate = if tgbend.abs() > c.bend.abs() {
                a.target_bend_delta1
            } else {
                a.target_bend_delta2
            };
            delta_func(&mut c.bend, tgbend, dt as f32 / rate);
            c.rspeed * dt as f32 / 612.0
        };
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
    }

    // SKIPROT: a hunter overshooting a sharp turn skids.
    let skids = c.ai != ai::CERAT && raptor;
    if skids
        && c.slide == 0
        && c.vspeed > 0.6
        && (c.phase != m.jump || !a.jumper)
        && angle_difference(c.tgalpha, c.alpha) > PI * 2.0 / 3.0
    {
        c.slide = (c.vspeed * 700.0) as i32;
        c.slidex = c.lookx;
        c.slidez = c.lookz;
        c.vspeed = 0.0;
    }

    // Move.
    c.lookx = c.alpha.cos();
    c.lookz = c.alpha.sin();
    let mut curspeed = 0.0;
    if c.phase == m.run {
        curspeed = m.run_speed * ctx.run_k;
    }
    if c.phase == m.walk {
        curspeed = m.walk_speed;
    }
    // A missing swimAnim aliases phase zero (often run); sharing a clip
    // must not apply swimming speed to locomotion on dry ground.
    if on_water && m.can_swim && c.phase == m.swim {
        curspeed = m.swim_speed;
    }
    if a.jumper && c.phase == m.jump {
        curspeed = m.jump_speed;
    }
    if eating(c) {
        curspeed = 0.0;
    }
    if c.phase == m.run && c.slide != 0 && skids {
        curspeed /= 8.0;
        if drspd > PI / 2.0 {
            curspeed = 0.0;
        } else if drspd > PI / 4.0 {
            curspeed *= 2.0 - 4.0 * drspd / PI;
        }
    } else if drspd > PI / 2.0 {
        curspeed *= 2.0 - 2.0 * drspd / PI;
    }
    let wc = !m.can_swim;
    if raptor {
        delta_func(&mut c.vspeed, curspeed, dt as f32 / 500.0);
        if a.jumper && c.phase == m.jump {
            c.vspeed = m.jump_speed;
        }
        let k = c.vspeed * dt as f32 * c.scale;
        c.move_character_avoid(ctx.area, c.lookx * k, c.lookz * k, wc, avoid);
        if c.ai != ai::CERAT && c.slide != 0 {
            let k = c.slide as f32 / 600.0 * dt as f32 * c.scale;
            c.move_character_avoid(ctx.area, c.slidex * k, c.slidez * k, wc, avoid);
            c.slide = (c.slide - dt).max(0);
        }
    } else {
        curspeed *= c.scale;
        let rate = if curspeed > c.vspeed { 1024.0 } else { 256.0 };
        delta_func(&mut c.vspeed, curspeed, dt as f32 / rate);
        let k = c.vspeed * dt as f32;
        c.move_character_avoid(ctx.area, c.lookx * k, c.lookz * k, wc, avoid);
    }

    if on_water && m.can_swim {
        c.pos[1] = ctx.area.land_up_h(c.pos[0], c.pos[2]) - m.swim_below() * c.scale;
        c.beta /= 2.0;
        c.tggamma = 0.0;
    } else {
        let [b, g, bl, gl] = a.y_beta_gamma;
        c.think_y_beta_gamma(ctx.area, dt, b, g, bl, gl);
    }
    c.tggamma += c.rspeed
        / if c.phase == m.walk {
            a.walk_target_gamma_rot
        } else {
            a.target_gamma_rot
        };
    if a.jumper && c.phase == m.jump {
        c.tggamma = 0.0;
    }
    let rate = if raptor { 1624.0 } else { 2048.0 };
    delta_func(&mut c.gamma, c.tggamma, dt as f32 / rate);
}

/// Sets the on-water flag (`csONWATER` in `StateF`) and returns it. The
/// original clears it with `StateF &= !csONWATER`, i.e. all of `StateF`.
pub(super) fn water_flag(c: &mut Character, m: &MeeInfo, ctx: &Ctx<'_>) -> bool {
    let depth = ctx.area.land_up_h(c.pos[0], c.pos[2]) - ctx.area.land_height(c.pos[0], c.pos[2]);
    c.state_f = if depth > m.water_level as f32 * c.scale {
        c.state_f | CS_ON_WATER
    } else {
        0
    };
    c.state_f & CS_ON_WATER != 0
}

/// Kills a hunter within `killdist` and about level with it: with the
/// species' kill type (eat animation, body animation, scream) on land.
pub(super) fn try_kill(
    c: &mut Character,
    index: usize,
    m: &MeeInfo,
    ctx: &mut Ctx<'_>,
    pdist: f32,
    on_water: bool,
) {
    if !ctx.target.strikes()
        || !ctx.target.view.alive
        || m.kill_dist <= 0
        || pdist >= m.kill_dist as f32
    {
        return;
    }
    let kill_alt = m.water_level.max(256) as f32;
    if (ctx.target.view.y - c.pos[1]).abs() >= kill_alt + 20.0 {
        return;
    }
    kill_now(c, index, m, ctx, on_water);
}

/// The kill itself: the species' kill type on land (eat animation, body
/// animation, scream), else the plain one.
pub(super) fn kill_now(
    c: &mut Character,
    index: usize,
    m: &MeeInfo,
    ctx: &mut Ctx<'_>,
    on_water: bool,
) {
    // A survival waypoint or a place is never struck.
    if !ctx.target.strikes() || !ctx.target.view.alive {
        return;
    }
    // Kill clips are staged with the hunter's body: another animal is
    // struck without one.
    let (kind, scream) = match m.kill(c.kill_type) {
        Some(k) if !ctx.target.is_hunter() => (k.hunter_anim, k.scream),
        Some(k) if !on_water && k.anim != usize::MAX => {
            c.vspeed /= 8.0;
            c.state = 1;
            c.phase = k.anim;
            if k.dont_loop {
                c.ftime = 0;
            }
            (k.hunter_anim, k.scream)
        }
        Some(_) => (hunt::EAT, true),
        None => {
            c.state = 0;
            (hunt::EAT, true)
        }
    };
    ctx.strike(index, kind, scream);
}

/// A calm animal's heading: keep near the pack leader, else roam to a new
/// place within `range` once closer than `reached` to the old one. True
/// when a new target was picked (`goto TBEGIN`).
pub(super) fn wander(
    c: &mut Character,
    sp: &Species,
    w: &World<'_>,
    ctx: &mut Ctx<'_>,
    tdist: f32,
    reached: f32,
    range: f32,
) -> bool {
    if let Some(l) = w.leader.filter(|_| c.pack.is_some()) {
        let leaderdist = ((l[0] - c.pos[0]).powi(2) + (l[2] - c.pos[2]).powi(2)).sqrt();
        if c.follow_leader {
            if leaderdist < c.pack_density * 128.0 * 0.6 {
                c.follow_leader = false;
                c.retarget(sp, ctx.area, ctx.rng, range, w.group);
                return true;
            }
        } else if leaderdist > c.pack_density * 128.0 * 1.3 {
            c.follow_leader = true;
        }
    }
    if c.follow_leader {
        if let Some(l) = w.leader {
            c.tgx = l[0];
            c.tgz = l[2];
        }
    } else if tdist < reached {
        c.retarget(sp, ctx.area, ctx.rng, range, w.group);
        return true;
    }
    false
}

/// A calm animal's next phase when one ends: an idle group's animation, or
/// walking. True when an idle was chosen (`goto ENDPSELECT`).
pub(super) fn calm_phase(
    c: &mut Character,
    m: &MeeInfo,
    ctx: &mut Ctx<'_>,
    on_water: bool,
) -> bool {
    let carries = m.kill(c.kill_type).is_some_and(|k| k.carry_corpse);
    if m.idle_groups.is_empty() || !(ctx.any_hunter_alive() || !carries) || on_water {
        c.phase = m.walk;
        return false;
    }
    idle_groups(
        &mut c.phase,
        &mut c.idle_group,
        &m.idle_groups,
        m.walk,
        ctx.rng,
    )
}

/// The idle-group rules (`currentIdleGroup`): stay in the group or leave it
/// for `fallback`, else maybe start a group. True when an idle was chosen
/// (`goto ENDPSELECT`).
pub(super) fn idle_groups(
    phase: &mut usize,
    current: &mut Option<usize>,
    groups: &[IdleGroup],
    fallback: usize,
    rng: &mut MsRand,
) -> bool {
    let pick = |g: &IdleGroup, rng: &mut MsRand| {
        let i = rng.r_rand(g.anims.len() as i32 - 1) as usize;
        g.anims.get(i).copied().unwrap_or(fallback)
    };
    if let Some(g) = current.and_then(|g| groups.get(g)) {
        let last = g.anims.last().copied();
        if (rng.r_rand(127) + 1) as f32 > (1.0 - g.end) * 128.0
            && (g.end_on_any || Some(*phase) == last)
        {
            *phase = fallback;
            *current = None;
            if !g.instant_repeat {
                return true;
            }
        } else {
            *phase = pick(g, rng);
            return true;
        }
    }
    for (gi, g) in groups.iter().enumerate() {
        if (rng.r_rand(127) + 1) as f32 > (1.0 - g.start) * 128.0 {
            *current = Some(gi);
        }
    }
    match current.and_then(|g| groups.get(g)) {
        Some(g) => {
            *phase = if g.start_on_any {
                pick(g, rng)
            } else {
                g.anims.first().copied().unwrap_or(fallback)
            };
            true
        }
        None => {
            *phase = fallback;
            false
        }
    }
}

/// `ENDPSELECT`: sound on a new phase, gait time carried between walking
/// and running, and the blend from the old phase.
#[allow(clippy::too_many_arguments)]
pub(super) fn end_phase(
    c: &mut Character,
    index: usize,
    sp: &Species,
    m: &MeeInfo,
    ctx: &mut Ctx<'_>,
    old_phase: usize,
    old_ftime: i32,
    new_phase: bool,
) {
    if old_phase != c.phase || new_phase {
        c.activate_fx(index, sp, ctx);
    }
    if old_phase != c.phase {
        let gait = |p: usize| p == m.run || p == m.walk;
        if gait(old_phase) && gait(c.phase) {
            c.ftime = old_ftime * sp.time(c.phase) / sp.time(old_phase) + 64;
        } else if !new_phase {
            c.ftime = 0;
        }
        if c.pp_morph_time > 128 {
            c.prev_phase = old_phase;
            c.prev_pf_time = old_ftime;
            c.pp_morph_time = 0;
        }
    }
    c.ftime %= sp.time(c.phase);
}

/// `AnimateDeadCommon`: fall with the species' death type, then lie still
/// (or fall asleep, tranquilized).
pub fn animate_dead(c: &mut Character, index: usize, sp: &Species, m: &MeeInfo, ctx: &mut Ctx<'_>) {
    let dt = ctx.dt;
    let d = m.death(c.death_type);
    let mut start = c.phase != d.die;
    if !d.no_sleep {
        start = start && c.phase != d.sleep;
    }
    if start {
        if c.pp_morph_time > 128 {
            c.prev_phase = c.phase;
            c.prev_pf_time = c.ftime;
            c.pp_morph_time = 0;
        }
        c.ftime = 0;
        c.phase = d.die;
        c.activate_fx(index, sp, ctx);
    } else {
        c.process_prev_phase(sp, dt);
        c.ftime += dt;
        if c.ftime >= sp.time(c.phase) {
            if c.tranquilized(ctx.tranq) && !d.no_sleep {
                c.ftime = 0;
                c.phase = d.sleep;
                c.activate_fx(index, sp, ctx);
            } else {
                c.ftime = sp.time(c.phase) - 1;
            }
        }
    }
    delta_func(&mut c.vspeed, 0.0, dt as f32 / 800.0);
    c.pos[0] += c.lookx * c.vspeed * dt as f32;
    c.pos[2] += c.lookz * c.vspeed * dt as f32;
    let look = if c.ai == ai::TREX { 200.0 } else { 100.0 };
    c.think_y_beta_gamma(ctx.area, dt, look, look - 4.0, 0.6, 0.5);
    delta_func(&mut c.gamma, c.tggamma, dt as f32 / 1600.0);
}

#[cfg(test)]
mod tests;
