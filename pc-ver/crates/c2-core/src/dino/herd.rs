//! The herd: all characters stepped together (`AnimateCharacters`).

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use alloc::{boxed::Box, string::String, vec, vec::Vec};

use c2_formats::mee::SpawnGroup;

use crate::rng::MsRand;

use super::{
    ai, brachi, carnivore, control, dead, eco, flee, flyer, herbivore, huntable, mee, mee_ambient,
    mee_brachi, mee_fish, mee_flyer, mee_icth, mee_titan, mee_trex, predation, small, trex,
    CarnivoreParams, Character, Ctx, DinoEvent, HerbivoreParams, HunterView, SmallParams, Species,
    Target, TargetKind,
};

/// A pack of a dialect hunt (`Packs[]`): members follow the leader and
/// share alarm and attack.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pack {
    /// Index into `Herd::chars`; a dead leader is replaced by a living
    /// member.
    pub leader: usize,
    /// Raised by members this step / seen by them (last step's, `_alert`).
    pub alert: bool,
    pub attack: bool,
    pub alert_prev: bool,
    pub attack_prev: bool,
}

/// All characters plus the species table, stepped together
/// (`AnimateCharacters`).
#[derive(Default)]
pub struct Herd {
    pub species: Vec<Species>,
    pub chars: Vec<Character>,
    /// `DemoPoint.CIndex`: who the death camera watches (the hunter's body,
    /// or the T-Rex carrying it).
    pub demo_index: Option<usize>,
    /// Dialect hunts: packs, and the spawn groups characters keep to.
    pub packs: Vec<Pack>,
    pub groups: Vec<SpawnGroup>,
    /// Dialect games: the trophy room's spots (trophy slot n = spot n);
    /// empty: the original's stands.
    pub trophy_spots: Vec<c2_formats::mee::TrophySpot>,
    /// The low-memory trophy room: stands are placed for trophies whose
    /// animal has no model loaded (a 2D portrait is drawn instead).
    pub portrait_stands: bool,
    /// Predation, when the game turns it on (`None`: the original's herd).
    pub predation: Option<Box<predation::run::Predators>>,
    /// Bounded fleeing, when the player turns it on (`None`: the original's).
    pub flee: Option<Box<flee::FleeTable>>,
    /// The hunter's movement, for the lockouts of bounded fleeing.
    pub pace: flee::Pace,
    /// The spawn ecosystem, when the game has rules for this map (`None`:
    /// the original's placement and roaming).
    pub eco: Option<eco::State>,
    /// Awareness, when the game turns it on (`None`: the original's alarm).
    pub awareness: Option<Box<super::aware::Rules>>,
    /// Creature behavior's senses, when the game turns it on (`None`: the
    /// original's). Its capabilities and friend and foe lists live in
    /// `predation` and `awareness`.
    pub behavior: Option<Box<super::behave::Rules>>,
    /// Creature behavior's herds (phase 2), when a species herds or a
    /// friend shares alarms (`None`: no herding).
    pub herding: Option<Box<super::herding::Herding>>,
    /// The hunter relationship (phase 5), when a species accepts the
    /// hunter (`None`: every animal wary, as in the original).
    pub trust: Option<Box<super::trust::Trust>>,
    /// Predator hesitation, when the hardcore hunt ruleset turns it on
    /// (`None`: the original's attack).
    pub hesitation: Option<Box<super::hesitate::Hesitation>>,
    /// The most characters of each species (by type; `None`, or a type
    /// past the list: no limit), for a console's memory plan: [`Herd::spawn`]
    /// adds none beyond it, at placement or later. `None` (the PC): the
    /// populations the game's own rules give.
    pub caps: Option<Vec<Option<usize>>>,
    /// Types whose [`Herd::caps`] are one limit between them (a console's
    /// memory plan: the loaded skins of one pick).
    pub cap_pools: Vec<Vec<usize>>,
    /// The species registry's skin stream (`variants::SKIN_STREAM`): skin
    /// draws of registry groups, apart from the main sequence so placement
    /// is the same with or without them. Set from the hunt's seed.
    pub skin_rng: Option<crate::rng::MsRand>,
    /// Characters a dialect hunt may hold (0: `MEE_CHARS_DEFAULT`);
    /// read through `clamp_mee_chars`.
    pub max_chars: usize,
    /// The last [`Character::uid`] issued ([`Herd::new_uid`]).
    pub next_uid: super::uid::Uid,
}

impl Herd {
    /// Species `ctype`'s senses under creature behavior (its own when that
    /// is off).
    pub fn senses(&self, ctype: usize) -> super::behave::Senses {
        self.behavior
            .as_deref()
            .map(|b| b.senses(ctype))
            .unwrap_or_default()
    }

    /// Bounded fleeing's limits for species `ctype` (`None`: it is off).
    pub fn flee_limits(&self, ctype: usize) -> Option<flee::FleeLimits> {
        self.flee.as_deref().map(|t| t.limits(ctype))
    }

    /// Whether the ecosystem lets an animal of `ctype` be put at `p` (it
    /// does when the setting is off).
    pub(crate) fn eco_spot(&self, ctype: usize, p: &[f32; 3], rng: &mut MsRand) -> bool {
        self.eco
            .as_ref()
            .is_none_or(|e| e.spot_ok(ctype, p[0], p[2], &self.chars, None, rng))
    }

    /// Whether [`Herd::caps`] allow no more of `ctype`: its own, or with
    /// the others of its [`Herd::cap_pools`] pool.
    pub(crate) fn at_cap(&self, ctype: usize) -> bool {
        let Some(caps) = &self.caps else {
            return false;
        };
        let pool = self.cap_pools.iter().find(|p| p.contains(&ctype));
        let pool = pool.map_or(core::slice::from_ref(&ctype), Vec::as_slice);
        let max = pool.iter().try_fold(0usize, |n, &c| {
            caps.get(c).copied().flatten().map(|m| n.saturating_add(m))
        });
        max.is_some_and(|max| {
            self.chars
                .iter()
                .filter(|c| pool.contains(&c.ctype))
                .count()
                >= max
        })
    }

    /// Whether the ecosystem's caps leave room for one more of `ctype`.
    pub(crate) fn eco_room(&self, ctype: usize) -> bool {
        self.eco
            .as_ref()
            .is_none_or(|e| e.room_for(ctype, &self.chars))
    }

    /// Whether a new animal of `ctype` at `p` is far enough from the hunter
    /// at `hunter`: the original's 40 cells (x plus z), or the ecosystem's
    /// distances.
    pub(crate) fn hunter_clear(
        &self,
        kind: eco::Spawn,
        ctype: Option<usize>,
        p: &[f32; 3],
        hunter: (f32, f32),
    ) -> bool {
        match (&self.eco, ctype) {
            (Some(e), Some(ct)) => e.far_enough(kind, ct, p, hunter),
            (Some(e), None) => e.far_enough(kind, usize::MAX, p, hunter),
            (None, _) => eco::original_distance(p[0] - hunter.0, p[2] - hunter.1),
        }
    }

    /// Whether a new animal of `ctype` at `p` is far enough from `hunter`
    /// and every hunter in `others`.
    pub(crate) fn hunter_clear_all(
        &self,
        kind: eco::Spawn,
        ctype: Option<usize>,
        p: &[f32; 3],
        hunter: (f32, f32),
        others: &[HunterView],
    ) -> bool {
        self.hunter_clear(kind, ctype, p, hunter)
            && (others.is_empty()
                || others
                    .iter()
                    .all(|h| self.hunter_clear(kind, ctype, p, (h.x, h.z))))
    }

    /// The time of day changed (dynamic time): the ecosystem's rules for
    /// it are in force from now on.
    pub fn set_eco_time(&mut self, time: crate::area::TimeOfDay) {
        if let Some(e) = &mut self.eco {
            e.set_time(time);
        }
    }

    /// The ecosystem zone an animal put at `p` keeps to.
    pub(crate) fn eco_home(&self, p: &[f32; 3]) -> Option<u8> {
        self.eco.as_ref().and_then(|e| e.home(p[0], p[2]))
    }

    /// Character `index` was removed: renumber what refers past it.
    pub fn forget(&mut self, index: usize) {
        if self.predation.is_some() {
            predation::run::Predators::forget(&mut self.chars, index);
        }
        if let Some(h) = self.hesitation.as_deref_mut() {
            h.forget(index);
        }
        if let Some(h) = self.herding.as_deref_mut() {
            h.forget(index);
        }
        if let Some(t) = self.trust.as_deref_mut() {
            t.forget(index);
        }
        if let Some(p) = self.predation.as_deref_mut() {
            p.forget_ally(index);
        }
    }

    /// `AnimateCharacters`.
    pub fn step(&mut self, ctx: &mut Ctx<'_>) {
        self.step_scheduled(ctx, 1);
    }

    /// Optional `every`-way staggering of calm animals beyond view range,
    /// dialect ones included. Near, alerted, wounded and dead animals, and
    /// members of a pack that raised an alarm last tick, stay full-rate.
    pub fn step_scheduled(&mut self, ctx: &mut Ctx<'_>, every: u32) {
        let hunter = ctx.hunter;
        let base_dt = ctx.dt;
        let base_run_k = ctx.run_k;
        if self.flee.is_some() {
            self.pace.tick(hunter.x, hunter.z, base_dt);
        }
        if let Some(h) = self.hesitation.as_deref_mut() {
            h.begin(&self.chars, base_dt);
        }
        if let Some(e) = &mut self.eco {
            e.set_views(hunter, ctx.others, ctx.render_r);
        }
        ctx.eco = self.eco.as_ref().map(|e| e.rules.clone());
        for p in &mut self.packs {
            p.alert_prev = core::mem::take(&mut p.alert);
            p.attack_prev = core::mem::take(&mut p.attack);
        }
        if let Some(p) = self.predation.as_deref_mut() {
            p.think(&mut self.chars, &self.species, ctx);
            self.respawn_kills(ctx);
        }
        if let Some(h) = self.herding.as_deref_mut() {
            h.think_with_others(
                &mut self.chars,
                self.predation.as_deref_mut(),
                hunter,
                ctx.others,
                self.flee.as_deref(),
                self.awareness.is_some(),
                base_dt,
            );
        }
        if let Some(t) = self.trust.as_deref_mut() {
            t.think_with_others(
                &mut self.chars,
                hunter,
                ctx.others,
                self.herding.as_deref(),
                base_dt,
            );
        }
        for i in 0..self.chars.len() {
            // A puppet is posed from outside: nothing of the AI, not even
            // its timers, touches it (before predation and fleeing).
            if self.chars[i].puppet {
                continue;
            }
            let hunter = ctx.nearest_hunter(self.chars[i].pos[0], self.chars[i].pos[2]);
            ctx.dt = base_dt;
            ctx.run_k = base_run_k;
            self.chars[i].predation.tick(base_dt);
            self.chars[i].flee_tick(base_dt);
            let steer = self
                .predation
                .as_deref()
                .and_then(|p| p.steer(i, &mut self.chars, &self.species));
            // Herding: an alarmed juvenile runs to behind its guardian.
            let young = self
                .herding
                .as_deref()
                .and_then(|h| h.steer(i, &self.chars, hunter));
            // A pack whose leader died follows the next living member.
            if let Some(p) = self.chars[i].pack.and_then(|p| self.packs.get_mut(p)) {
                if self.chars[i].health != 0
                    && self.chars.get(p.leader).is_none_or(|l| l.health == 0)
                {
                    p.leader = i;
                }
            }
            let leader = self.chars[i]
                .pack
                .and_then(|p| self.packs.get(p))
                .and_then(|p| self.chars.get(p.leader))
                .map(|l| l.pos);
            let carrier = self
                .demo_index
                .and_then(|d| self.chars.get(d))
                .filter(|t| t.ai == ai::TREX)
                .map(|t| dead::Carrier {
                    pos: t.pos,
                    ftime: t.ftime,
                    beta: t.beta,
                    gamma: t.gamma,
                });
            let c = &mut self.chars[i];
            if c.state_f == 0xff {
                continue;
            }
            let Some(sp) = self.species.get(c.ctype) else {
                continue;
            };
            let dx = c.pos[0] - hunter.x;
            let dz = c.pos[2] - hunter.z;
            let range = ((ctx.view_r + 16) * 256) as f32;
            let pack_awake = c
                .pack
                .and_then(|p| self.packs.get(p))
                .is_some_and(|p| p.alert_prev || p.attack_prev);
            let defer = every > 1
                && !pack_awake
                && base_dt > 0
                && base_dt <= 16
                && hunter.alive
                && (sp.mee.is_some() || c.ai >= 10)
                && c.health > 0
                && c.state == 0
                && c.afraid_time == 0
                && c.blood_ttime == 0
                && c.lure.is_none()
                && dx * dx + dz * dz > range * range;
            c.pending_ai_ms += base_dt;
            if defer && !((ctx.real_time / 16) as usize + i).is_multiple_of(every as usize) {
                continue;
            }
            ctx.dt = core::mem::take(&mut c.pending_ai_ms);
            // A script's time factor (0 freezes it).
            if let Some(k) = c.control.as_deref_mut() {
                ctx.dt = k.scale_time(ctx.dt);
                if ctx.dt <= 0 {
                    continue;
                }
            }
            c.tgtime += ctx.dt;
            let group = c.spawn_group.and_then(|g| self.groups.get(g));
            // The dialect's Ichthyornis: a minute on the ground ends in a
            // take-off, one in the air in a new heading.
            if let Some(m) = sp.mee.as_ref().filter(|m| m.ai == mee::mee_ai::ICTH) {
                if c.tgtime > 50 * 1000 {
                    if [m.fly, m.glide, m.takeoff, m.land].contains(&c.phase) {
                        c.set_new_target_place_icth(ctx.area, ctx.rng, 2048.0, group);
                    } else {
                        c.state = 2;
                        c.afraid_time = (50 + ctx.rng.r_rand(8)) * 1024;
                        c.not_flushed = true;
                    }
                }
            }
            if c.tgtime > 30 * 1000 {
                if sp.mee.is_some() {
                    c.retarget_default(sp, ctx.area, ctx.rng, group);
                } else {
                    c.set_new_target_place(ctx.area, ctx.rng, 2048.0);
                }
            }
            // Direct survival waves leave no blood trails.
            if c.health != 0 && c.blood_ttime != 0 && !c.direct_wave {
                c.blood_ttime = (c.blood_ttime - ctx.dt).max(0);
                let k = ((20000.0 + c.blood_ttime as f32) / 90000.0).min(1.5);
                c.blood_time += (ctx.dt as f32 * k) as i32;
                if c.blood_time > 600 {
                    c.blood_time = ctx.rng.r_rand(228);
                    ctx.events.push(DinoEvent::BloodTrail { pos: c.pos });
                    if ctx.rng.r_rand(128) > 96 {
                        ctx.events.push(DinoEvent::BloodTrail { pos: c.pos });
                    }
                }
            }
            if c.afraid_time <= 0 {
                c.aware_hunter = false;
                c.heard_shot = false;
            }
            // A script drives it, or it roars for one.
            if c.control.is_some() && control::instead_of_ai(c, sp, ctx.dt) {
                continue;
            }
            if predation::water::biting(c, i, sp, ctx) || predation::step::feeding(c, sp, ctx.dt) {
                continue;
            }
            ctx.flee = self.flee.as_deref().map(|t| t.limits(c.ctype));
            // Herding: a member of a defense ring walks round it, calm.
            let held = self.herding.as_deref().is_some_and(|h| h.hold(i, c));
            ctx.target = if held {
                Target::hunter(hunter, c)
            } else {
                target_of(c, hunter, steer)
            };
            // Herding: a coordinating packmate comes at the hunter from
            // its own side.
            if let Some(h) = self.herding.as_deref().filter(|_| !held) {
                if steer.is_none() && c.lure.is_none() {
                    if let Some(t) = h.flank_hunter(i, c, hunter) {
                        ctx.target = t;
                    }
                }
            }
            // Awareness: a predator that has lost the hunter heads for
            // where it last sensed him, or round it.
            if self.awareness.is_some() && steer.is_none() && c.lure.is_none() && !held {
                if let Some(t) = super::aware::target(c, i, hunter) {
                    ctx.target = t;
                }
            }
            if let Some(t) = young.filter(|_| !held) {
                ctx.target = t;
            }
            // Hesitation: a waypoint round the hunter while it circles.
            if let Some(h) = self.hesitation.as_deref_mut().filter(|_| !held) {
                let free = steer.is_none() && c.lure.is_none();
                let s = h.steer(i, c, sp, hunter, base_dt, free);
                if let (Some(t), true) = (s.target, free) {
                    ctx.target = t;
                }
                ctx.run_k = base_run_k * s.run_k;
            }
            ctx.struck = None;
            // Pack alarms and attacks are about the player: a member after
            // (or running from) another animal raises neither.
            let mut scratch: Pack;
            let pack = match c.pack.and_then(|p| self.packs.get_mut(p)) {
                Some(p) if !ctx.target.alarms_pack() => {
                    scratch = *p;
                    Some(&mut scratch)
                }
                p => p,
            };
            let before = self.eco.as_ref().map(|e| e.before(c));
            let height = c.pos[1];
            let start = control::before(c, sp);
            animate(c, i, sp, ctx, pack, leader, group, carrier);
            if let Some(b) = start {
                control::after_step(c, sp, b);
            }
            if c.direct_wave && c.health == 0 {
                c.count_dead_time(ctx.dt);
            }
            predation::water::sink(c, height, ctx.dt);
            if let (Some(e), Some(b)) = (self.eco.as_ref(), before) {
                e.after_step(i, b, &mut self.chars, ctx.rng);
            }
            if let Some(p) = self.predation.as_deref_mut() {
                p.finish(i, &mut self.chars, &self.species, ctx.area, ctx.struck);
            }
        }
        ctx.target = Target::default();
        ctx.struck = None;
        ctx.flee = None;
        ctx.eco = None;
        ctx.dt = base_dt;
        ctx.run_k = base_run_k;
    }
}

/// What character `c`'s AI chases this step: predation's steered target,
/// else a survival waypoint on the way to the player, else the player.
fn target_of(c: &Character, hunter: HunterView, steer: Option<predation::run::Steer>) -> Target {
    if let Some(s) = steer {
        return s.target(c);
    }
    match c.lure {
        Some((x, z)) if c.health != 0 => Target {
            view: HunterView { x, z, ..hunter },
            kind: TargetKind::Waypoint,
            ..Target::hunter(hunter, c)
        },
        _ => Target::hunter(hunter, c),
    }
}

/// One character's AI step: the dialect's AI for its family, or the
/// original's by AI number.
#[allow(clippy::too_many_arguments)]
fn animate(
    c: &mut Character,
    i: usize,
    sp: &Species,
    ctx: &mut Ctx<'_>,
    pack: Option<&mut Pack>,
    leader: Option<[f32; 3]>,
    group: Option<&SpawnGroup>,
    carrier: Option<dead::Carrier>,
) {
    const LOOK: (f32, f32) = (100.0, 96.0);
    let alive = c.health != 0;
    if let Some(m) = &sp.mee {
        if alive {
            let mut w = huntable::World {
                pack,
                leader,
                group,
            };
            if m.ai == ai::TREX {
                mee_trex::animate(c, i, sp, m, ctx, &mut w);
            } else if mee::is_ambient(m.ai) {
                mee_ambient::animate(c, i, sp, m, ctx, &mut w);
            } else if mee::is_flyer(m.ai) {
                mee_flyer::animate(c, i, sp, m, ctx, &mut w);
            } else if mee::is_fish(m.ai) {
                mee_fish::animate(c, i, sp, m, ctx, &mut w);
            } else if m.ai == mee::mee_ai::ICTH {
                mee_icth::animate(c, i, sp, m, ctx, &mut w);
            } else if m.ai == mee::mee_ai::TITAN {
                mee_titan::animate(c, i, sp, m, ctx, &mut w);
            } else if m.ai == mee::mee_ai::BRACH {
                mee_brachi::animate_old(c, i, sp, m, ctx, &mut w);
            } else if mee::is_brachi(m.ai) {
                mee_brachi::animate(c, i, sp, m, ctx, &mut w);
            } else {
                huntable::animate(c, i, sp, m, ctx, &mut w);
            }
        } else if mee::is_flyer(m.ai) || matches!(m.ai, mee::mee_ai::ICTH | mee::mee_ai::TITAN) {
            mee_flyer::animate_dead(c, i, sp, m, ctx);
        } else if mee::is_fish(m.ai) {
            mee_fish::animate_dead(c, i, sp, m, ctx);
        } else {
            huntable::animate_dead(c, i, sp, m, ctx);
        }
        return;
    }
    match c.ai {
        ai::HUNTER => dead::animate_hunter(c, i, sp, ctx, carrier),
        ai::BRACH => brachi::animate(c, i, sp, ctx),
        ai::DIMOR | ai::PTERA if alive => flyer::animate(c, i, sp, ctx),
        ai::DIMOR | ai::PTERA => flyer::animate_dead(c, i, sp, ctx),
        ai::TREX if alive => trex::animate(c, i, sp, ctx),
        ai::TREX => dead::animate(c, i, sp, ctx, trex::DIE, None, (200.0, 196.0)),
        a => {
            let t = &sp.tuning;
            if let Some(p) = HerbivoreParams::for_ai(a).map(|p| t.herbivore(p)) {
                if alive {
                    herbivore::animate(c, i, sp, ctx, &p);
                } else {
                    dead::animate(c, i, sp, ctx, p.die, Some(p.slp), LOOK);
                }
            } else if let Some(p) = CarnivoreParams::for_ai(a).map(|p| t.carnivore(p)) {
                if alive {
                    carnivore::animate(c, i, sp, ctx, &p);
                } else {
                    dead::animate(c, i, sp, ctx, p.die, Some(p.slp), LOOK);
                }
            } else if let Some(p) = SmallParams::for_ai(a).map(|p| t.small(p)) {
                if alive {
                    small::animate(c, i, sp, ctx, &p);
                } else {
                    dead::animate(c, i, sp, ctx, p.die, Some(p.slp), LOOK);
                }
            }
            // Unknown AI numbers (mods made for patched exes) stand still.
        }
    }
}
