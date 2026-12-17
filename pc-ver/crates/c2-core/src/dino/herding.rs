//! Herding (creature behavior, phase 2; not in the original): herds that
//! keep together, share alarms and flee together, juveniles, circle
//! defense, and coordinated pack pursuit. Design: `docs/BEHAVIOR.md`,
//! "Herds" and "Phase 2 as implemented".
//!
//! Each species opts in through its capabilities (`herd`, `juveniles`,
//! `circle`, `coordinate`; explicit, or from its archetype). Animals of
//! herd-kin species within [`LINK`] of each other form a herd: the species
//! itself, mutual friends, and the species it lists as its juveniles.
//! Dialect packs keep their own leader and alarms and take no part.
//!
//! No AI is changed. Every [`THINK_MS`] [`Herding::think`] groups the
//! animals, sets calm members' wander targets near their leader's (or a
//! juvenile's guardian's), passes alarms and predation goals on to
//! herdmates, and forms or breaks defense rings. Each step [`Herding::hold`]
//! walks ring members round their ring as calm wanderers, and
//! [`Herding::steer`] shows an alarmed juvenile where to run. Nothing here
//! draws from the random stream.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, vec, vec::Vec};

use c2_formats::behavior::Capability;

use super::predation::run::{Goal, Predators};
use super::predation::{self, Rel, Role};
use super::{behave, flee, Character, HunterView, Species, Target, TargetKind};
use crate::CELL;

mod ring;
#[cfg(test)]
use ring::INNER;
pub use ring::{Ring, Threat, BREAK, CIRCLE_MS, DEFENSE, RING, RING_REST_MS};

/// How often herds are regrouped, ms (predation's schedule).
pub const THINK_MS: i32 = predation::run::THINK_MS;
/// Herd-kin animals this close belong to one herd.
pub const LINK: f32 = 16.0 * CELL;
/// A lone member walks over to the nearest kin within this.
const SEEK: f32 = 48.0 * CELL;
/// A follower's wander targets lie this far from its leader's (nearest,
/// farthest); a juvenile's, from its guardian's.
const FOLLOW: (f32, f32) = (3.0 * CELL, 6.0 * CELL);
const YOUNG_FOLLOW: (f32, f32) = (2.0 * CELL, 3.0 * CELL);
/// An alarm reaches herdmates and friends within this.
pub const ALARM: f32 = 16.0 * CELL;
/// An alarmed juvenile runs to this far behind its guardian.
const BEHIND: f32 = 2.0 * CELL;
/// A shared alarm from the hunter lasts at least this.
const ALARM_MS: i32 = 8 * 1024;
/// Coordinated pursuit: packmates aim this far to the side of the prey
/// until they are this close, spread this many radians apart.
const FLANK_R: f32 = 3.0 * CELL;
pub const FLANK_NEAR: f32 = 4.0 * CELL;
const FLANK_SPREAD: f32 = 0.8;
/// The turn between successive follow points (the golden angle).
const GOLDEN: f32 = 2.4;

/// One character's herding state.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Member {
    /// Its herd, named by the leader's index (`None`: alone, or no part).
    pub herd: Option<usize>,
    pub juvenile: bool,
    /// Coordinated pursuit: its angle off the straight line to the prey.
    pub flank: Option<f32>,
    /// A juvenile's nearest adult in the herd.
    pub guardian: Option<usize>,
    /// Follow points taken so far (turns each new one).
    pulls: u8,
    pub ring: Option<Ring>,
    /// Ms before its herd may ring again.
    ring_rest: i32,
    /// Its alarm was passed on to it (not sensed): it does not pass it on
    /// again, so two herdmates cannot keep alarming each other.
    pub shared: bool,
}

/// The hunt's herding: who herds with whom, and each character's state.
#[derive(Debug, Clone, Default)]
pub struct Herding {
    n: usize,
    role: Vec<Role>,
    /// Takes part in herds (the `herd` capability, or a listed juvenile of
    /// a species that herds).
    eligible: Vec<bool>,
    coordinate: Vec<bool>,
    circle: Vec<bool>,
    /// A listed juvenile species.
    young: Vec<bool>,
    /// Members scaled below this are juveniles (0: none).
    young_scale: Vec<f32>,
    /// `kin[a * n + b]`: animals of `a` and `b` herd together (symmetric).
    kin: Vec<bool>,
    /// `joins[a * n + b]`: `a` lists `b` as a friend and shares its alarms.
    joins: Vec<bool>,
    pub members: Vec<Member>,
    since: i32,
}

impl Herding {
    /// Herding for `species` under creature behavior `b` (`roles`: the
    /// predation rules', when predation is on). `None` when no species
    /// herds and no friend shares alarms.
    pub fn new(
        b: &behave::Rules,
        species: &[Species],
        roles: Option<&predation::Rules>,
    ) -> Option<Box<Self>> {
        let n = species.len();
        let role: Vec<Role> = (0..n)
            .map(|i| roles.map_or_else(|| predation::auto_role(&species[i]), |r| r.kind(i).role))
            .collect();
        let cap = |i: usize, c: Capability| b.capability(i, c).unwrap_or(false);
        let herds: Vec<bool> = (0..n)
            .map(|i| role[i] != Role::None && cap(i, Capability::Herd))
            .collect();
        let raises: Vec<bool> = (0..n)
            .map(|i| herds[i] && cap(i, Capability::Juveniles))
            .collect();
        let lists =
            |a: usize, j: usize| raises[a] && b.juveniles.get(a).is_some_and(|v| v.contains(&j));
        let young: Vec<bool> = (0..n)
            .map(|j| role[j] == Role::Herbivore && (0..n).any(|a| a != j && lists(a, j)))
            .collect();
        let young_scale = (0..n)
            .map(|i| match b.juvenile_scale.get(i).copied().flatten() {
                Some(pct) if raises[i] && role[i] == Role::Herbivore => {
                    let info = &species[i].info;
                    let largest = (info.scale0 + info.scale_a.max(0)) as f32 / 1000.0;
                    largest * pct as f32 / 100.0
                }
                _ => 0.0,
            })
            .collect();
        let eligible: Vec<bool> = (0..n).map(|i| herds[i] || young[i]).collect();
        let friend = |a: usize, c: usize| b.tie(a, c) == Some(true);
        let mut kin = vec![false; n * n];
        let mut joins = vec![false; n * n];
        for a in 0..n {
            for c in 0..n {
                let same = a == c && herds[a];
                let mutual = a != c && herds[a] && herds[c] && friend(a, c) && friend(c, a);
                let raised = a != c && (lists(a, c) && young[c] || lists(c, a) && young[a]);
                kin[a * n + c] = eligible[a] && eligible[c] && (same || mutual || raised);
                joins[a * n + c] =
                    a != c && friend(a, c) && role[a] != Role::None && role[c] != Role::None;
            }
        }
        if !eligible.iter().any(|e| *e) && !joins.iter().any(|j| *j) {
            return None;
        }
        Some(Box::new(Self {
            n,
            coordinate: (0..n)
                .map(|i| herds[i] && role[i] == Role::Carnivore && cap(i, Capability::Coordinate))
                .collect(),
            circle: (0..n)
                .map(|i| herds[i] && role[i] == Role::Herbivore && cap(i, Capability::Circle))
                .collect(),
            role,
            eligible,
            young,
            young_scale,
            kin,
            joins,
            members: Vec::new(),
            since: 0,
        }))
    }

    /// Whether animals of `a` and `b` herd together.
    pub fn kin(&self, a: usize, b: usize) -> bool {
        a < self.n && b < self.n && self.kin[a * self.n + b]
    }

    fn joins(&self, a: usize, b: usize) -> bool {
        a < self.n && b < self.n && self.joins[a * self.n + b]
    }

    fn role(&self, ctype: usize) -> Role {
        self.role.get(ctype).copied().unwrap_or_default()
    }

    pub fn member(&self, i: usize) -> Member {
        self.members.get(i).copied().unwrap_or_default()
    }

    /// Character `index` was removed: renumber what refers past it.
    pub fn forget(&mut self, index: usize) {
        if index < self.members.len() {
            self.members.remove(index);
        }
        let shift = |n: usize| match n {
            n if n == index => None,
            n if n > index => Some(n - 1),
            n => Some(n),
        };
        for m in &mut self.members {
            m.herd = m.herd.and_then(shift);
            m.guardian = m.guardian.and_then(shift);
            if let Some(r) = &mut m.ring {
                if let Threat::Animal(j) = r.threat {
                    match shift(j) {
                        Some(j) => r.threat = Threat::Animal(j),
                        None => m.ring = None,
                    }
                }
            }
        }
    }

    /// Whether character `i` takes part this think.
    fn active(&self, c: &Character) -> bool {
        // A puppet is another machine's: in no herd, ring or follow.
        !c.puppet
            && c.health != 0
            && c.state_f != 0xff
            && c.wave == 0
            && c.lure.is_none()
            && c.pack.is_none()
            && c.predation.eat_ms == 0
            && self.eligible.get(c.ctype).copied().unwrap_or(false)
    }

    /// Regroups the herds and passes alarms on, every [`THINK_MS`]. Called
    /// after predation's think, whose goals it extends (`predators`).
    pub fn think(
        &mut self,
        chars: &mut [Character],
        predators: Option<&mut Predators>,
        hunter: HunterView,
        flee: Option<&flee::FleeTable>,
        awareness: bool,
        dt: i32,
    ) {
        self.think_with_others(chars, predators, hunter, &[], flee, awareness, dt);
    }

    /// As [`Self::think`], considering `others` in multiplayer.
    #[allow(clippy::too_many_arguments)]
    pub fn think_with_others(
        &mut self,
        chars: &mut [Character],
        predators: Option<&mut Predators>,
        hunter: HunterView,
        others: &[HunterView],
        flee: Option<&flee::FleeTable>,
        awareness: bool,
        dt: i32,
    ) {
        self.since += dt;
        if self.since < THINK_MS {
            return;
        }
        let elapsed = core::mem::take(&mut self.since);
        self.members.resize(chars.len(), Member::default());
        for (m, c) in self.members.iter_mut().zip(chars.iter()) {
            if c.state == 0 {
                m.shared = false;
            }
            m.ring_rest = (m.ring_rest - elapsed).max(0);
            if let Some(r) = &mut m.ring {
                r.ms += elapsed;
            }
        }
        let herds = self.group(chars);
        self.share_alarms(chars, hunter, others, flee, awareness);
        if let Some(p) = predators {
            self.share_goals(chars, &p.rules);
            p.set_allies(self.members.iter().map(|m| m.herd.zip(m.flank)).collect());
        }
        self.rings(chars, &herds, hunter, others, flee, awareness);
        self.cohere(chars);
    }

    /// Finds the herds: kin within [`LINK`], joined in chains. Sets each
    /// member's herd, juvenile flag, guardian and flank, and returns the
    /// herds (two or more members each, leader first).
    fn group(&mut self, chars: &[Character]) -> Vec<Vec<usize>> {
        let n = chars.len();
        let mut parent: Vec<usize> = (0..n).collect();
        fn root(p: &mut [usize], mut i: usize) -> usize {
            while p[i] != i {
                p[i] = p[p[i]];
                i = p[i];
            }
            i
        }
        let active: Vec<bool> = chars.iter().map(|c| self.active(c)).collect();
        for i in 0..n {
            if !active[i] {
                continue;
            }
            for j in i + 1..n {
                if active[j]
                    && self.kin(chars[i].ctype, chars[j].ctype)
                    && dist2(&chars[i], &chars[j]) < LINK * LINK
                {
                    let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                    parent[a.max(b)] = a.min(b);
                }
            }
        }
        for (i, c) in chars.iter().enumerate() {
            let ct = c.ctype;
            let young = active[i]
                && self.role(ct) == Role::Herbivore
                && (self.young.get(ct).copied().unwrap_or(false)
                    || c.scale < self.young_scale.get(ct).copied().unwrap_or(0.0));
            self.members[i].juvenile = young;
        }
        // Each herd, by its root: the members in index order.
        let mut by_root: Vec<Vec<usize>> = vec![Vec::new(); n];
        for i in (0..n).filter(|&i| active[i]) {
            let r = root(&mut parent, i);
            by_root[r].push(i);
        }
        let mut herds = Vec::new();
        for m in &mut self.members {
            m.herd = None;
            m.guardian = None;
            m.flank = None;
        }
        for mut h in by_root.into_iter().filter(|h| h.len() >= 2) {
            // The leader: the first adult (the first member if all are young).
            if let Some(k) = h.iter().position(|&i| !self.members[i].juvenile) {
                let l = h.remove(k);
                h.insert(0, l);
            }
            let leader = h[0];
            let mut slot = 0;
            for &i in &h {
                self.members[i].herd = Some(leader);
                if self.members[i].juvenile {
                    self.members[i].guardian = h
                        .iter()
                        .copied()
                        .filter(|&a| !self.members[a].juvenile)
                        .min_by(|&a, &b| {
                            dist2(&chars[i], &chars[a]).total_cmp(&dist2(&chars[i], &chars[b]))
                        });
                }
                if self
                    .coordinate
                    .get(chars[i].ctype)
                    .copied()
                    .unwrap_or(false)
                {
                    self.members[i].flank = Some(spread(slot));
                    slot += 1;
                }
            }
            // One coordinating member has no one to coordinate with.
            if slot < 2 {
                for &i in &h {
                    self.members[i].flank = None;
                }
            }
            herds.push(h);
        }
        herds
    }

    /// An animal alarmed by the hunter alarms its calm herdmates, and calm
    /// animals that list it as a friend, within [`ALARM`]. A carnivore
    /// takes up the attack only with `coordinate`. Only an alarm the animal
    /// sensed itself is passed on.
    fn share_alarms(
        &mut self,
        chars: &mut [Character],
        hunter: HunterView,
        others: &[HunterView],
        flee: Option<&flee::FleeTable>,
        awareness: bool,
    ) {
        let sources: Vec<usize> = (0..chars.len())
            .filter(|&i| {
                let m = self.member(i);
                !chars[i].puppet && alarmed_by_hunter(&chars[i]) && m.ring.is_none() && !m.shared
            })
            .collect();
        for i in sources {
            let (ci, ticks) = (chars[i].ctype, chars[i].afraid_time.max(ALARM_MS));
            let herd = self.member(i).herd;
            for j in 0..chars.len() {
                let c = &chars[j];
                let cj = c.ctype;
                if j == i
                    || c.puppet
                    || c.health == 0
                    || c.state != 0
                    || Predators::idle(c)
                    || c.pack.is_some()
                    || self.member(j).ring.is_some()
                    || dist2(&chars[i], c) > ALARM * ALARM
                {
                    continue;
                }
                let mate = herd.is_some() && self.member(j).herd == herd;
                if !(mate || self.joins(cj, ci)) {
                    continue;
                }
                if self.role(cj) == Role::Carnivore
                    && !self.coordinate.get(cj).copied().unwrap_or(false)
                {
                    continue;
                }
                let near = super::nearest_hunter(hunter, others, c.pos[0], c.pos[2]);
                if alarm(&mut chars[j], ticks, flee, awareness.then_some(near)) {
                    self.members[j].shared = true;
                }
            }
        }
    }

    /// Predation's goals passed on: herdmates (and animals that list the
    /// fleeing one as a friend) with no goal flee what a member flees;
    /// coordinating packmates join a packmate's hunt.
    fn share_goals(&self, chars: &mut [Character], rules: &predation::Rules) {
        let n = chars.len();
        let goals: Vec<Goal> = chars.iter().map(|c| c.predation.goal).collect();
        for i in 0..n {
            if chars[i].puppet {
                continue;
            }
            let herd = self.member(i).herd;
            let ci = chars[i].ctype;
            match goals[i] {
                Goal::Flee(j) => {
                    for k in 0..n {
                        let c = &chars[k];
                        let mate = herd.is_some() && self.member(k).herd == herd;
                        if k == i
                            || k == j
                            || c.puppet
                            || goals[k] != Goal::None
                            || c.predation.goal != Goal::None
                            || Predators::idle(c)
                            || self.role(c.ctype) == Role::None
                            || self.member(k).ring.is_some()
                            || !(mate || self.joins(c.ctype, ci))
                            || dist2(&chars[i], c) > ALARM * ALARM
                        {
                            continue;
                        }
                        chars[k].predation.goal = Goal::Flee(j);
                    }
                }
                Goal::Hunt(p) if self.member(i).flank.is_some() => {
                    let Some(prey) = chars.get(p).map(|x| x.ctype) else {
                        continue;
                    };
                    for (k, c) in chars.iter_mut().enumerate() {
                        let t = &c.predation;
                        if k == i
                            || k == p
                            || c.puppet
                            || self.member(k).herd != herd
                            || self.member(k).flank.is_none()
                            || t.goal != Goal::None
                            || t.rest > 0
                            || Predators::idle(c)
                            || rules.rel(c.ctype, prey) != Rel::Hunts
                        {
                            continue;
                        }
                        c.predation.goal = Goal::Hunt(p);
                    }
                }
                _ => {}
            }
        }
    }

    /// Calm members' wander targets: a follower's near its leader's, a
    /// juvenile's near its guardian's, and a lone member's near the
    /// nearest kin within [`SEEK`].
    fn cohere(&mut self, chars: &mut [Character]) {
        for i in 0..chars.len() {
            let m = self.members[i];
            let c = &chars[i];
            if !self.active(c)
                || c.state != 0
                || c.predation.goal != Goal::None
                || m.ring.is_some()
                || !matches!(
                    c.aware.level,
                    super::aware::Level::Unaware | super::aware::Level::Suspicious
                )
            {
                continue;
            }
            let anchor = if let Some(g) = m.guardian.and_then(|g| chars.get(g)) {
                Some(([g.tgx, g.tgz], YOUNG_FOLLOW))
            } else if let Some(l) = m.herd.filter(|&l| l != i).and_then(|l| chars.get(l)) {
                Some(([l.tgx, l.tgz], FOLLOW))
            } else if m.herd.is_none() {
                self.nearest_kin(chars, i).map(|k| {
                    let p = chars[k].pos;
                    ([p[0], p[2]], (FOLLOW.1, LINK / 2.0))
                })
            } else {
                None
            };
            let Some((a, (near, far))) = anchor else {
                continue;
            };
            let c = &chars[i];
            if (c.tgx - a[0]).powi(2) + (c.tgz - a[1]).powi(2) <= far * far {
                continue;
            }
            let pulls = m.pulls.wrapping_add(1);
            self.members[i].pulls = pulls;
            let turn = i as f32 * GOLDEN + f32::from(pulls) * 1.1;
            let r = near + (far - near) * ((f32::from(pulls) * 0.618) % 1.0);
            let (s, co) = turn.sin_cos();
            let c = &mut chars[i];
            c.tgx = (a[0] + co * r).clamp(crate::collide::WALK_MIN, crate::collide::WALK_MAX);
            c.tgz = (a[1] + s * r).clamp(crate::collide::WALK_MIN, crate::collide::WALK_MAX);
            c.tgtime = 0;
        }
    }

    fn nearest_kin(&self, chars: &[Character], i: usize) -> Option<usize> {
        let c = &chars[i];
        (0..chars.len())
            .filter(|&k| {
                k != i
                    && self.active(&chars[k])
                    && self.kin(c.ctype, chars[k].ctype)
                    && dist2(c, &chars[k]) < SEEK * SEEK
            })
            .min_by(|&a, &b| dist2(c, &chars[a]).total_cmp(&dist2(c, &chars[b])))
    }

    /// For one step of character `i`: an alarmed juvenile runs to behind
    /// its guardian, away from what alarmed it. `None`: as usual.
    pub fn steer(&self, i: usize, chars: &[Character], hunter: HunterView) -> Option<Target> {
        let m = self.member(i);
        if !m.juvenile || m.ring.is_some() {
            return None;
        }
        let c = chars.get(i)?;
        if c.health == 0 || c.state == 0 {
            return None;
        }
        let g = chars.get(m.guardian?).filter(|g| g.health != 0)?;
        let threat = match c.predation.goal {
            Goal::Flee(j) => {
                let p = chars.get(j)?.pos;
                [p[0], p[2]]
            }
            Goal::None if c.aware_hunter => [hunter.x, hunter.z],
            _ => return None,
        };
        let (dx, dz) = (g.pos[0] - threat[0], g.pos[2] - threat[1]);
        let l = (dx * dx + dz * dz).sqrt().max(1.0);
        let (px, pz) = (g.pos[0] + dx / l * BEHIND, g.pos[2] + dz / l * BEHIND);
        // Its AI runs from what it is shown: the point mirrored through it.
        let view = HunterView {
            x: 2.0 * c.pos[0] - px,
            z: 2.0 * c.pos[2] - pz,
            y: c.pos[1] + 160.0,
            ..hunter
        };
        Some(Target {
            view,
            kind: TargetKind::Place,
            aware: c.aware_hunter,
            heard_shot: c.heard_shot,
        })
    }

    /// For one step of character `i`: a coordinating packmate after the
    /// hunter comes at him from its own side. `None`: straight at him.
    pub fn flank_hunter(&self, i: usize, c: &Character, hunter: HunterView) -> Option<Target> {
        let f = self.member(i).flank?;
        if c.state == 0 || !c.aware_hunter || !hunter.alive {
            return None;
        }
        let (x, z) = flank_point([c.pos[0], c.pos[2]], [hunter.x, hunter.z], f)?;
        Some(Target {
            view: HunterView { x, z, ..hunter },
            kind: TargetKind::Waypoint,
            aware: true,
            heard_shot: c.heard_shot,
        })
    }
}

/// Where a pursuer at `from` with flank angle `f` aims for a quarry at
/// `to`: a point [`FLANK_R`] off it, turned `f` from the straight line.
/// `None` within [`FLANK_NEAR`] (it goes straight in) or with no turn.
pub fn flank_point(from: [f32; 2], to: [f32; 2], f: f32) -> Option<(f32, f32)> {
    let (dx, dz) = (from[0] - to[0], from[1] - to[1]);
    if f == 0.0 || dx * dx + dz * dz <= FLANK_NEAR * FLANK_NEAR {
        return None;
    }
    let (s, c) = (dz.atan2(dx) + f).sin_cos();
    Some((to[0] + c * FLANK_R, to[1] + s * FLANK_R))
}

/// The flank angle of the `slot`th coordinating packmate: 0, then
/// alternately right and left, wider each pair.
fn spread(slot: usize) -> f32 {
    let k = slot.div_ceil(2) as f32 * FLANK_SPREAD;
    if slot % 2 == 1 {
        k
    } else {
        -k
    }
}

/// Alarmed by the hunter: running from (or at) him, not steered by
/// predation.
fn alarmed_by_hunter(c: &Character) -> bool {
    c.health != 0
        && c.state != 0
        && c.afraid_time > 0
        && c.aware_hunter
        && c.predation.goal == Goal::None
}

/// Alarms `c` about the hunter for `ticks` ms, as a noise does (bounded
/// fleeing's lockout applies). `hunter`: awareness on, it takes him to be
/// there. False when the lockout held it.
fn alarm(
    c: &mut Character,
    ticks: i32,
    flee: Option<&flee::FleeTable>,
    hunter: Option<HunterView>,
) -> bool {
    if !c.scare(ticks, flee.map(|t| t.limits(c.ctype))) {
        return false;
    }
    c.state = 2;
    c.no_find_cnt = 0;
    c.aware_hunter = true;
    if let Some(h) = hunter {
        c.aware.heard(h.x, h.z);
    }
    true
}

fn dist2(a: &Character, b: &Character) -> f32 {
    (a.pos[0] - b.pos[0]).powi(2) + (a.pos[2] - b.pos[2]).powi(2)
}

#[cfg(test)]
mod tests;
