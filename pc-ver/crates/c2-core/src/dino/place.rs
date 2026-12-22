//! `PlaceCharacters`: populating an area at the start of a hunt.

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

use super::eco::{self, Spawn};
use super::{
    ai, check_place_collision_aquatic, check_place_collision_p, in_region, Character, Herd, Pack,
};
use crate::area::{Area, TimeOfDay};
use crate::rng::MsRand;
use c2_formats::mee::{SpawnGroup, SpawnLink, Tables};
use c2_formats::sav::Save;

/// Hunt options that affect placement.
#[derive(Debug, Clone, Copy)]
pub struct PlaceOptions {
    /// `OptDens` 0..=255 (128 default).
    pub density: i32,
    pub opt_agres: i32,
    /// Bit `ai` set for each target species chosen in the menu
    /// (`TargetDino`); 0 = none chosen.
    pub targets: c2_formats::bits::Bits,
    /// At most this many small ambient animals (`None`: the original's
    /// 5 + density / 80; the 3DS caps it, or turns them off with 0).
    pub max_ambient: Option<i32>,
}

/// Where an animal can be put down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Habitat {
    Land,
    /// Brachiosaurs and Ichthyornis: shallows.
    Wades,
    /// Fish and Mosasaurus: water between these depths.
    Swims(i32, i32),
}

/// Spots the ecosystem ([`super::eco`]) may refuse for one animal before
/// it is left out: its own bound, so a kind the rules allow nowhere does
/// not use up the tries of the animals after it.
const ECO_TRIES: u32 = 512;

/// Characters a Modder's Edition hunt holds by default
/// (`kCharacterCapacity`); the 3DS and multiplayer keep it.
pub const MEE_CHARS_DEFAULT: usize = 256;
/// The most the "Animals per hunt" setting allows: the menu's usable slots.
pub const MEE_CHARS_MAX: usize = 1014;

/// `n` held to [`MEE_CHARS_DEFAULT`]..=[`MEE_CHARS_MAX`] (0 reads as the default).
pub fn clamp_mee_chars(n: usize) -> usize {
    n.clamp(MEE_CHARS_DEFAULT, MEE_CHARS_MAX)
}

/// Where a dialect game's trophy stands.
#[derive(Debug, Clone, Copy)]
enum TrophyPlace {
    /// A `tropinfo` spot (its index).
    Spot(usize),
    /// A landing cell no spot uses (its index in the room's landings).
    Stand(usize),
}

impl Herd {
    fn by_ai(&self, ai_id: i32) -> Option<usize> {
        if let Some(i) = self.species.iter().enumerate().position(|(i, s)| {
            s.variant.as_ref().is_some_and(|v| v.owner == i)
                && s.tuning
                    .menu_slot
                    .is_some_and(|slot| slot >= 0 && slot + 10 == ai_id)
        }) {
            return Some(i);
        }
        self.species.iter().position(|s| s.info.ai == ai_id)
    }

    /// Adds a character, unless its species has no model (a cooked pack
    /// with only some species, or a `.CAR` that failed to load) or is at
    /// its cap ([`Herd::caps`]).
    pub(crate) fn spawn(
        &mut self,
        ctype: usize,
        pos: [f32; 3],
        rng: &mut MsRand,
        opt_agres: i32,
    ) -> bool {
        let Some(ctype) = self.select_variant(ctype, rng) else {
            return false;
        };
        // No model, or (dialect data) an AI family not implemented yet.
        if self
            .species
            .get(ctype)
            .is_some_and(|s| s.ani_time.is_empty() || s.info.ai < 0)
        {
            return false;
        }
        // A console's memory plan allows no more of this species.
        if self.at_cap(ctype) {
            return false;
        }
        if !self.eco_room(ctype) {
            return false;
        }
        let mut c = Character {
            ctype,
            pos,
            tgx: pos[0],
            tgz: pos[2],
            tgtime: 0,
            ..Default::default()
        };
        if let Some(sp) = self.species.get(ctype) {
            c.reset(sp, rng, opt_agres);
            // A flyer starts within its altitude band above the ground, as when it
            // is replaced in front of the hunter (`Character::place`).
            if let Some(m) = sp.mee.as_ref().filter(|m| super::mee::is_flyer(m.ai)) {
                c.pos[1] += super::mee_flyer::start_altitude(m);
            }
        }
        c.home_zone = self.eco_home(&pos);
        self.chars.push(c);
        true
    }

    /// [`Self::spawn`] for a dialect hunt: the character keeps to spawn
    /// group `group`, packs at `density`. Its index, if added.
    fn spawn_in(
        &mut self,
        area: &Area,
        ctype: usize,
        pos: [f32; 3],
        rng: &mut MsRand,
        group: usize,
        density: f32,
    ) -> Option<usize> {
        if !self.spawn(ctype, pos, rng, 128) {
            return None;
        }
        let i = self.chars.len() - 1;
        let ctype = self.chars[i].ctype;
        let fish = self.species[ctype]
            .mee
            .as_ref()
            .is_some_and(|m| super::mee::is_fish(m.ai));
        let c = &mut self.chars[i];
        c.spawn_group = Some(group);
        c.pack_density = density;
        let wader = self.species[ctype].mee.as_ref().is_some_and(|m| {
            use super::mee::mee_ai::*;
            matches!(m.ai, BRACH | BRACHDANGER | LANDBRACH | ICTH)
        });
        if wader {
            c.spawn_alt = area.land_up_h(c.pos[0], c.pos[2]);
        }
        if fish {
            // `spawnMapAmbient`; the clamp to the water happens at once.
            let (x, z) = (c.tgx, c.tgz);
            c.depth =
                area.land_height(x, z) + (area.land_up_h(x, z) - area.land_height(x, z) / 2.0);
            c.tdepth = c.depth;
        }
        Some(i)
    }

    /// At most `max` of the characters `counted` picks (by species), the
    /// rest removed: the ones placed last go, then the ones in a pack only
    /// with their whole pack kept intact (they are never split). For the
    /// consoles: a dialect game's spawn tables can put a dozen or more
    /// ambient animals about the hunter (owner, 2026-11-01: Anachronous at
    /// 20 fps on a 3DS). Right after placing (packs' leaders renumbered).
    pub fn cap_placed(&mut self, max: usize, counted: impl Fn(usize) -> bool) {
        let alone: Vec<usize> = (0..self.chars.len())
            .filter(|&i| {
                counted(self.chars[i].ctype)
                    && self.chars[i].pack.is_none()
                    && !self.chars[i].puppet
            })
            .collect();
        let in_packs = (0..self.chars.len())
            .filter(|&i| counted(self.chars[i].ctype) && self.chars[i].pack.is_some())
            .count();
        let keep = max.saturating_sub(in_packs);
        for &i in alone.iter().skip(keep).rev() {
            self.chars.remove(i);
            for p in &mut self.packs {
                if p.leader > i {
                    p.leader -= 1;
                }
            }
        }
    }

    /// Strict population cap, including pack members. Rebuild pack references
    /// after removing animals, electing a retained member if its leader went.
    pub fn cap_population(&mut self, max: usize, counted: impl Fn(usize) -> bool) {
        let mut remaining = max;
        let mut indices = vec![None; self.chars.len()];
        let mut old = 0;
        let mut next = 0;
        self.chars.retain(|c| {
            let keep = if counted(c.ctype) && !c.puppet {
                if remaining == 0 {
                    false
                } else {
                    remaining -= 1;
                    true
                }
            } else {
                true
            };
            if keep {
                indices[old] = Some(next);
                next += 1;
            }
            old += 1;
            keep
        });
        let mut packs = vec![None; self.packs.len()];
        let mut old_pack = 0;
        let mut next_pack = 0;
        self.packs.retain_mut(|p| {
            let leader = indices
                .get(p.leader)
                .copied()
                .flatten()
                .or_else(|| self.chars.iter().position(|c| c.pack == Some(old_pack)));
            if let Some(leader) = leader {
                p.leader = leader;
                packs[old_pack] = Some(next_pack);
                next_pack += 1;
            }
            old_pack += 1;
            leader.is_some()
        });
        for c in &mut self.chars {
            c.pack = c.pack.and_then(|p| packs.get(p).copied().flatten());
        }
    }

    /// Places ambient animals near the hunter, brachiosaurs in shallow water
    /// and the main huntable population around the map centre.
    pub fn place(&mut self, area: &Area, hunter: (f32, f32), rng: &mut MsRand, o: PlaceOptions) {
        self.place_with_others(area, hunter, &[], rng, o);
    }

    /// Places animals as [`Self::place`], also keeping the main population
    /// clear of `others`.
    pub fn place_with_others(
        &mut self,
        area: &Area,
        hunter: (f32, f32),
        others: &[(f32, f32)],
        rng: &mut MsRand,
        o: PlaceOptions,
    ) {
        self.chars.clear();
        let (px, pz) = hunter;

        // Small ambient animals ("lohs"): CType 1..=5 in turn.
        let mut mc = 5 + o.density / 80;
        if area.time == TimeOfDay::Night {
            mc /= 2;
        }
        if let Some(max) = o.max_ambient {
            mc = mc.min(max.max(0));
        }
        let mut tr = 0;
        'lohs: for c in 0..mc {
            let ctype = 1 + (c % 5) as usize;
            let mut refused = 0;
            let pos = loop {
                let mut p = [
                    px + rng.si_rand(10040) as f32,
                    0.0,
                    pz + rng.si_rand(10040) as f32,
                ];
                p[1] = area.land_height(p[0], p[2]);
                tr += 1;
                if tr > 10240 {
                    break 'lohs;
                }
                // Refused by the ecosystem: on this animal's own count.
                if !self.eco_spot(ctype, &p, rng) {
                    tr -= 1;
                    refused += 1;
                    if refused > ECO_TRIES {
                        break None;
                    }
                    continue;
                }
                if !check_place_collision_p(area, &mut p) {
                    break Some(p);
                }
            };
            let Some(pos) = pos else { continue };
            if self.spawn(ctype, pos, rng, o.opt_agres) {
                if let Some(last) = self.chars.last_mut() {
                    if matches!(last.ai, ai::DIMET | ai::PTERA) {
                        last.pos[1] += 2048.0;
                    }
                }
            }
        }

        // Brachiosaurs, wading in water 220..380 deep.
        if let Some(brach) = self.by_ai(ai::BRACH) {
            let mut tr = 0;
            'brach: for _ in 0..3 {
                let pos = loop {
                    let x = 512.0 * 256.0 + rng.si_rand(50 * 256) as f32 * 10.0;
                    let z = 512.0 * 256.0 + rng.si_rand(50 * 256) as f32 * 10.0;
                    let y = area.land_height(x, z);
                    let wy = area.land_up_h(x, z) - y;
                    tr += 1;
                    if tr > 10240 {
                        break 'brach;
                    }
                    if (220.0..=380.0).contains(&wy) && self.eco_spot(brach, &[x, y, z], rng) {
                        break [x, y, z];
                    }
                };
                self.spawn(brach, pos, rng, o.opt_agres);
            }
        }

        // Main population: the first 4 (or all, with no targets chosen) are
        // random among the 7 species from AI 10 on; the rest cycle the targets
        // (extra AI numbers too: a patched exe's, an APK-built game's).
        let targets: Vec<i32> = (10..30).filter(|&a| o.targets.has(a as usize)).collect();
        let first_main = self.by_ai(10);
        let mc = 8 + o.density / 30 + rng.r_rand(6);
        let mut tr = 0;
        'main: for c in 0..mc {
            let ctype = if c < 4 || targets.is_empty() {
                first_main.map(|f| f + rng.r_rand(6) as usize)
            } else {
                self.by_ai(targets[c as usize % targets.len()])
            };
            let mut refused = 0;
            let pos = loop {
                let mut p = [
                    512.0 * 256.0 + (rng.si_rand(50 * 256) * 10) as f32,
                    0.0,
                    512.0 * 256.0 + (rng.si_rand(50 * 256) * 10) as f32,
                ];
                p[1] = area.land_height(p[0], p[2]);
                tr += 1;
                if tr > 10240 {
                    break 'main;
                }
                if !self.hunter_clear_points(Spawn::Initial, ctype, &p, hunter, others) {
                    continue;
                }
                if !ctype.is_none_or(|ct| self.eco_spot(ct, &p, rng)) {
                    tr -= 1;
                    refused += 1;
                    if refused > ECO_TRIES {
                        break None;
                    }
                    continue;
                }
                if !check_place_collision_p(area, &mut p) {
                    break Some(p);
                }
            };
            let Some(pos) = pos else { continue };
            if let Some(ct) = ctype.filter(|&t| t < self.species.len()) {
                self.spawn(ct, pos, rng, o.opt_agres);
            }
        }
    }

    /// `PlaceCharacters` of the Modder's Edition Engine
    /// (`Game/CharacterSpawn.cpp` in the modernized fork): every pack type
    /// (the pack table's, plus one per character with its own spawn info)
    /// is linked into the spawn groups it names; each group spawns
    /// `min..=max` (with `rate`, and the density option) leaders, picked
    /// by ratio, in turn or at random, then each pack's followers at the
    /// leader's spot. Species whose model didn't load, or whose AI family
    /// isn't implemented yet, are skipped.
    pub fn place_mee(
        &mut self,
        area: &Area,
        hunter: (f32, f32),
        rng: &mut MsRand,
        t: &Tables,
        density: i32,
    ) {
        self.chars.clear();
        self.packs.clear();
        let cap = clamp_mee_chars(self.max_chars);
        self.groups = t.spawn_groups.clone();
        struct PackType {
            members: Vec<(usize, f32)>,
            min: i32,
            max: i32,
            density: f32,
            spawn: Vec<SpawnLink>,
        }
        let mut packs: Vec<PackType> = t
            .pack_groups
            .iter()
            .map(|g| PackType {
                members: Vec::new(),
                min: g.min,
                max: g.max,
                density: g.density,
                spawn: g.spawn.clone(),
            })
            .collect();
        for (ct, c) in t.characters.iter().enumerate() {
            if !self.variant_owner_enabled(ct) {
                continue;
            }
            for l in &c.packs {
                if let Some(p) = packs.get_mut(l.group) {
                    p.members.push((ct, l.ratio));
                }
            }
        }
        for (ct, c) in t.characters.iter().enumerate() {
            if !self.variant_owner_enabled(ct) {
                continue;
            }
            if !c.spawn.is_empty() {
                packs.push(PackType {
                    members: vec![(ct, 1.0)],
                    min: 1,
                    max: 1,
                    density: 0.0,
                    spawn: c.spawn.clone(),
                });
            }
        }
        // Spawn group -> (pack, its spawn link) in link order.
        let mut links: Vec<Vec<(usize, usize)>> = vec![Vec::new(); t.spawn_groups.len()];
        for (p, pack) in packs.iter().enumerate() {
            if pack.members.is_empty() {
                continue;
            }
            for (si, l) in pack.spawn.iter().enumerate() {
                if let Some(v) = links.get_mut(l.group) {
                    v.push((p, si));
                }
            }
        }
        // Packs whose leader isn't loaded (the 3DS loads only the picked
        // animals) can't spawn; leaving them out gives their share to the
        // others. With everything loaded, as on PC, nothing changes.
        // A skin group's owner also counts when only other skins of it are
        // loaded: its spawns draw them.
        let model = |ct: usize| {
            self.species
                .get(ct)
                .is_some_and(|s| !s.ani_time.is_empty() && s.info.ai >= 0)
        };
        let loaded = |ct: usize| {
            let skins = self.species.get(ct).and_then(|s| s.variant.as_ref());
            model(ct) || skins.is_some_and(|v| v.choices.iter().any(|c| c.1 > 0.0 && model(c.0)))
        };
        // A pack whose leader isn't loaded is led by its members that are.
        for p in &mut packs {
            if p.members.first().is_some_and(|m| !loaded(m.0)) {
                p.members.retain(|m| loaded(m.0));
            }
        }
        for l in &mut links {
            l.retain(|&(p, _)| packs[p].members.first().is_some_and(|m| loaded(m.0)));
        }
        for (sg, group) in t.spawn_groups.iter().enumerate() {
            // An impossible region for one group must not exhaust the
            // placement budget for every later group (including targets).
            let mut tr = 0;
            let link = &links[sg];
            if link.is_empty() {
                continue;
            }
            let mut n = group.min;
            for _ in 0..group.max - group.min {
                if group.rate * 30000.0 > rng.r_rand(30000) as f32 {
                    n += 1;
                }
            }
            if group.density_multi != 0 {
                n += ((density - 128) as f32 / 128.0 * group.density_multi as f32) as i32;
                n = n.max(0);
            }
            let ratio = |l: &(usize, usize)| packs[l.0].spawn[l.1].ratio.max(0.0);
            let total: f32 = link.iter().map(ratio).sum();
            let mut scores = vec![0.0f32; link.len()];
            let mut posi = 0usize;
            for _ in 0..n {
                // `kCharacterCapacity`: the engine halts beyond it; stop.
                if self.chars.len() >= cap {
                    return;
                }
                let pick = if total <= 0.0 {
                    link[0].0
                } else if group.randomise {
                    let mut sel = rng.r_rand(30000) as f32 / 30000.0 * total;
                    let mut last = 0;
                    let mut found = None;
                    for (i, l) in link.iter().enumerate() {
                        let r = ratio(l);
                        if r <= 0.0 {
                            continue;
                        }
                        last = i;
                        if sel <= r {
                            found = Some(l.0);
                            break;
                        }
                        sel -= r;
                    }
                    found.unwrap_or(link[last].0)
                } else {
                    loop {
                        let post = posi % link.len();
                        if scores[post] >= 1.0 {
                            scores[post] -= 1.0;
                            break link[post].0;
                        }
                        scores[post] += ratio(&link[post]);
                        posi += 1;
                    }
                };
                let pack = &packs[pick];
                let leader = pack.members[0].0;
                // A swimmer or wader on a map with no water (or none in this
                // group's regions) is skipped: its failed search must not
                // use up the budget the group's land animals share.
                let aquatic = self
                    .species
                    .get(leader)
                    .and_then(|s| s.tuning.mee_ai)
                    .is_some_and(|a| (30..=34).contains(&a));
                let mut tried = tr;
                let spot = self.mee_spot(area, hunter, rng, &mut tried, group, leader, None);
                let Some(pos) = spot else {
                    if aquatic {
                        continue;
                    }
                    break;
                };
                tr = tried;
                let Some(li) = self.spawn_in(area, leader, pos, rng, sg, pack.density) else {
                    continue;
                };
                if !group.move_forward {
                    let mut k = 1;
                    if pack.max > 1 {
                        k = pack.min;
                        for _ in 0..pack.max - pack.min {
                            if rng.r_rand(2) == 1 {
                                k += 1;
                            }
                        }
                    }
                    let total_m: f32 = pack.members.iter().map(|m| m.1.max(0.0)).sum();
                    let pid = self.packs.len();
                    if k > 1 {
                        self.packs.push(Pack {
                            leader: li,
                            ..Default::default()
                        });
                        self.chars[li].pack = Some(pid);
                    }
                    for _ in 1..k {
                        if self.chars.len() >= cap {
                            return;
                        }
                        let mut sel = rng.r_rand(30000) as f32 / 30000.0 * total_m;
                        let mut ct = pack.members[0].0;
                        for &(c, r) in &pack.members {
                            let r = r.max(0.0);
                            if r <= 0.0 {
                                continue;
                            }
                            ct = c;
                            if sel <= r {
                                break;
                            }
                            sel -= r;
                        }
                        let Some(p) =
                            self.mee_spot(area, hunter, rng, &mut tr, group, ct, Some(pos))
                        else {
                            break;
                        };
                        if let Some(m) = self.spawn_in(area, ct, p, rng, sg, pack.density) {
                            self.chars[m].pack = Some(pid);
                        }
                    }
                }
                if tr > 10500 {
                    break;
                }
            }
        }
    }

    /// The dialect's `Characters_AddSecondaryOne`: a killed animal of a
    /// `moveForward` spawn group is replaced by a new one of its kind,
    /// 40-80 cells from the hunter, inside the group's regions. With an
    /// ecosystem, a replacement that finds no spot is tried again later
    /// ([`Self::retry_deferred`]).
    pub fn add_secondary_in(
        &mut self,
        area: &Area,
        index: usize,
        hunter: (f32, f32),
        rng: &mut MsRand,
        opt_agres: i32,
    ) {
        self.add_secondary_in_with_others(area, index, hunter, &[], rng, opt_agres);
    }

    /// As [`Self::add_secondary_in`], also keeping replacements clear of `others`.
    pub fn add_secondary_in_with_others(
        &mut self,
        area: &Area,
        index: usize,
        hunter: (f32, f32),
        others: &[(f32, f32)],
        rng: &mut MsRand,
        opt_agres: i32,
    ) {
        let Some(src) = self.chars.get(index) else {
            return;
        };
        let d = eco::Deferred {
            ctype: src.ctype,
            group: src.spawn_group,
        };
        if self.replace_in_with_others(area, d, hunter, others, rng, opt_agres) == Some(false) {
            if let Some(e) = &mut self.eco {
                e.defer(d);
            }
        }
    }

    /// One try at the replacement `d` in its spawn group. `None`: its
    /// group replaces nothing; `Some(false)`: no room or no spot this time.
    pub(crate) fn replace_in(
        &mut self,
        area: &Area,
        d: eco::Deferred,
        hunter: (f32, f32),
        rng: &mut MsRand,
        opt_agres: i32,
    ) -> Option<bool> {
        self.replace_in_with_others(area, d, hunter, &[], rng, opt_agres)
    }

    pub(crate) fn replace_in_with_others(
        &mut self,
        area: &Area,
        d: eco::Deferred,
        hunter: (f32, f32),
        others: &[(f32, f32)],
        rng: &mut MsRand,
        opt_agres: i32,
    ) -> Option<bool> {
        let (ctype, sg) = (d.ctype, d.group);
        let g = sg
            .and_then(|g| self.groups.get(g))
            .filter(|g| g.move_forward)?;
        if self.chars.len() + 6 > clamp_mee_chars(self.max_chars) {
            return None;
        }
        if !self.eco_room(ctype) {
            return Some(false);
        }
        let (px, pz) = hunter;
        for _ in 0..128 {
            let mut p = [
                px + rng.si_rand(20040) as f32,
                0.0,
                pz + rng.si_rand(20040) as f32,
            ];
            p[1] = area.land_height(p[0], p[2]);
            if !g.regions.iter().any(|r| in_region(r, p[0], p[2]))
                || g.avoid.iter().any(|r| in_region(r, p[0], p[2]))
                || self.spot_blocked(area, ctype, &mut p)
                || !self.hunter_clear_points(Spawn::Respawn, Some(ctype), &p, hunter, others)
                || !self.eco_spot(ctype, &p, rng)
            {
                continue;
            }
            let ctype = self.select_variant(ctype, rng)?;
            self.swim_height(area, ctype, &mut p);
            let mut c = Character {
                ctype,
                pos: p,
                tgx: p[0],
                tgz: p[2],
                spawn_group: sg,
                home_zone: self.eco_home(&p),
                ..Default::default()
            };
            if let Some(sp) = self.species.get(ctype) {
                c.reset(sp, rng, opt_agres);
            }
            self.chars.push(c);
            return Some(true);
        }
        Some(false)
    }

    fn hunter_clear_points(
        &self,
        kind: Spawn,
        ctype: Option<usize>,
        p: &[f32; 3],
        hunter: (f32, f32),
        others: &[(f32, f32)],
    ) -> bool {
        self.hunter_clear(kind, ctype, p, hunter)
            && (others.is_empty() || others.iter().all(|&o| self.hunter_clear(kind, ctype, p, o)))
    }

    /// Where a species of the dialect's water families may be put
    /// (`Characters_AddSecondaryOne`'s choice of check).
    pub(crate) fn habitat(&self, ctype: usize) -> Habitat {
        use super::mee::mee_ai::{BRACH, BRACHDANGER, ICTH};
        match self.species.get(ctype).and_then(|s| s.mee.as_ref()) {
            Some(m) if super::mee::is_fish(m.ai) => Habitat::Swims(m.min_depth, m.max_depth),
            Some(m) if matches!(m.ai, BRACH | BRACHDANGER | ICTH) => Habitat::Wades,
            _ => Habitat::Land,
        }
    }

    /// Whether `p` is no place for an animal of `ctype`: a fish needs
    /// water of its depth (`CheckPlaceCollisionFishP`), a wader its
    /// shallows (`CheckPlaceCollisionBrahiP`), the others dry ground
    /// (`CheckPlaceCollisionP`).
    pub(crate) fn spot_blocked(&self, area: &Area, ctype: usize, p: &mut [f32; 3]) -> bool {
        match self.habitat(ctype) {
            Habitat::Swims(lo, hi) => {
                // Without depths in its entry (0 to 0) the original's
                // check passes only on dry ground; a fish is kept to water.
                area.land_up_h(p[0], p[2]) - area.land_height(p[0], p[2]) <= 0.0
                    || super::check_place_collision_fish_p(area, p, lo as f32, hi as f32)
            }
            Habitat::Wades => super::check_place_collision_brahi_p(area, p),
            Habitat::Land => check_place_collision_p(area, p),
        }
    }

    /// A fish's height at a new spot: halfway down the water.
    pub(crate) fn swim_height(&self, area: &Area, ctype: usize, p: &mut [f32; 3]) {
        if let Habitat::Swims(..) = self.habitat(ctype) {
            let (up, land) = (area.land_up_h(p[0], p[2]), area.land_height(p[0], p[2]));
            p[1] = up - (up - land) / 2.0;
        }
    }

    /// `spawnMapAmbient`'s search for a spot for character type `ct`:
    /// around the hunter (`moveForward` groups), at a pack leader's spot, or
    /// in one of the group's regions; at least 40 cells from the hunter,
    /// outside avoided regions, in water of the right depth for waders and
    /// fish, clear of obstacles. `None` after too many tries.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn mee_spot(
        &self,
        area: &Area,
        hunter: (f32, f32),
        rng: &mut MsRand,
        tr: &mut i32,
        g: &SpawnGroup,
        ct: usize,
        leader: Option<[f32; 3]>,
    ) -> Option<[f32; 3]> {
        let (px, pz) = hunter;
        let t = self.species.get(ct).map(|s| &s.tuning);
        let mee_ai = t.and_then(|t| t.mee_ai).unwrap_or(-1);
        // BRACH, BRACHDANGER, ICTH wade; FISH, MOSA swim.
        let wader = matches!(mee_ai, 30 | 31 | 34);
        let swimmer = matches!(mee_ai, 32 | 33);
        // (xmin, xmax, ymin, ymax) in cells; strictly inside.
        let inside = |x: f32, z: f32, r: &(i32, i32, i32, i32)| {
            x > r.0 as f32 * 256.0
                && x < r.1 as f32 * 256.0
                && z > r.2 as f32 * 256.0
                && z < r.3 as f32 * 256.0
        };
        let rect = |r: &c2_formats::mee::Region| (r.xmin, r.xmax, r.ymin, r.ymax);
        loop {
            let mut p = [0.0f32; 3];
            if g.move_forward && *tr < 1024 {
                p[0] = px + rng.si_rand(10040) as f32;
                p[2] = pz + rng.si_rand(10040) as f32;
                if !g.regions.iter().any(|r| inside(p[0], p[2], &rect(r))) {
                    *tr += 1;
                    continue;
                }
            } else if let Some(l) = leader {
                p[0] = l[0];
                p[2] = l[2];
            } else {
                let r = g.regions[rng.r_rand(g.regions.len() as i32 - 1) as usize];
                p[0] = (r.xmin * 256 + (rng.r_rand(r.xmax - r.xmin) * 256).abs()) as f32;
                p[2] = (r.ymin * 256 + (rng.r_rand(r.ymax - r.ymin) * 256).abs()) as f32;
            }
            p[1] = area.land_height(p[0], p[2]);
            let wy = area.land_up_h(p[0], p[2]) - p[1];
            *tr += 1;
            if *tr > 10240 {
                return None;
            }
            if !self.hunter_clear(Spawn::Initial, Some(ct), &p, hunter) {
                continue;
            }
            if wader && !(220.0..=380.0).contains(&wy) {
                continue;
            }
            if swimmer {
                // Never on dry ground (an entry without depths: 0 to 0).
                let (lo, hi) = t.and_then(|t| t.depth).unwrap_or((0, 0));
                if wy <= 0.0 || wy < lo as f32 || wy > hi as f32 {
                    continue;
                }
            }
            if g.avoid.iter().any(|r| inside(p[0], p[2], &rect(r))) {
                continue;
            }
            let blocked = if wader || swimmer {
                check_place_collision_aquatic(area, &mut p)
            } else {
                check_place_collision_p(area, &mut p)
            };
            if !blocked && self.eco_spot(ct, &p, rng) {
                return Some(p);
            }
        }
    }

    /// `PlaceTrophy`: each saved trophy stands on its slot of the trophy
    /// room's landing ring (`Area::set_trophy_mode`), facing inwards.
    /// `state` holds the slot.
    pub fn place_trophies(&mut self, area: &Area, room: &Save, rng: &mut MsRand) {
        use core::f32::consts::PI;
        self.chars.clear();
        if !self.trophy_spots.is_empty() {
            self.place_trophy_spots(area, room, rng);
            return;
        }
        for (slot, b) in room.bodies.iter().enumerate().take(24) {
            let ctype = b.ctype as usize;
            // Not loaded (the 3DS loads what fits): not shown.
            if b.ctype <= 0
                || self
                    .species
                    .get(ctype)
                    .is_none_or(|s| s.ani_time.is_empty() && !self.portrait_stands)
            {
                continue;
            }
            let Some(&(cx, cz)) = area.landings.get(slot) else {
                continue;
            };
            let alpha = match slot {
                0..6 => PI / 2.0,
                6..12 => PI,
                12..18 => PI * 3.0 / 2.0,
                _ => 0.0,
            };
            // Mobile floor markings cover two cells; their centre lies on
            // a cell boundary. The original ring uses single-cell centres.
            let offset = if area.trophy_start.is_some() {
                0.0
            } else {
                128.0
            };
            let (x, z) = (
                f32::from(cx) * 256.0 + offset,
                f32::from(cz) * 256.0 + offset,
            );
            let mut c = Character {
                ctype,
                alpha,
                pos: [x, area.land_height(x, z), z],
                ..Default::default()
            };
            c.reset(&self.species[ctype], rng, 128);
            c.state = slot as i32;
            c.scale = b.scale;
            self.chars.push(c);
        }
    }

    /// The trophy room of a dialect game (`CharacterSpawn.cpp`, placing
    /// trophies): trophy n at spot n's landing point plus its offsets (more
    /// for a bigger than usual animal), facing and pose.
    fn place_trophy_spots(&mut self, area: &Area, room: &Save, rng: &mut MsRand) {
        let deg = |d: f32| d * core::f32::consts::PI / 180.0;
        // Each trophy on its own spot when it is made for that animal; the
        // others (saved before, or by the original's stands) on the first
        // free spot that is. The save keeps its slots.
        let fits = |t: usize, ctype: usize| {
            let identity = self
                .species
                .get(ctype)
                .and_then(|s| s.variant.as_ref())
                .map_or(ctype, |v| v.owner);
            self.trophy_spots
                .get(t)
                .is_some_and(|s| s.chars.contains(&identity))
        };
        // The map's own landing cells, as the Modder's Edition reads them
        // (it dropped the original's ring, `Resources.cpp`); a room with
        // none keeps the ring.
        let landings = if area.marked_landings.is_empty() {
            &area.landings
        } else {
            &area.marked_landings
        };
        let mut used: Vec<bool> = (0..self.trophy_spots.len())
            .map(|t| {
                room.bodies
                    .get(t)
                    .is_some_and(|b| b.ctype > 0 && fits(t, b.ctype as usize))
            })
            .collect();
        // Plain stands: the landing cells no spot uses, in order. A combined
        // game's other animals (no `tropinfo` of their own) stand there, so
        // one add-on's few spots don't make the whole room.
        let mut stands = (0..landings.len())
            .filter(|&l| !self.trophy_spots.iter().any(|s| s.pos == l))
            .collect::<Vec<_>>()
            .into_iter();
        let mut at = vec![None; room.bodies.len()];
        for (slot, b) in room.bodies.iter().enumerate() {
            if b.ctype <= 0 {
                continue;
            }
            let ctype = b.ctype as usize;
            let spot = if fits(slot, ctype) {
                Some(slot)
            } else if (0..used.len()).any(|t| fits(t, ctype)) {
                (0..used.len()).find(|&t| !used[t] && fits(t, ctype))
            } else {
                // No spot made for it: its own slot's spot (where an older
                // kill put it) while no other trophy has it.
                (slot < used.len() && !used[slot]).then_some(slot)
            };
            if let Some(t) = spot {
                used[t] = true;
            }
            at[slot] = spot
                .map(TrophyPlace::Spot)
                .or_else(|| stands.next().map(TrophyPlace::Stand));
        }
        // The room's middle, which plain stands face.
        let n = landings.len().max(1) as f32;
        let (cx, cz) = landings.iter().fold((0.0, 0.0), |(x, z), &(lx, lz)| {
            (x + f32::from(lx) / n, z + f32::from(lz) / n)
        });
        for (slot, b) in room.bodies.iter().enumerate() {
            let ctype = b.ctype as usize;
            let spot = match at[slot] {
                Some(TrophyPlace::Spot(t)) => self.trophy_spots[t].clone(),
                Some(TrophyPlace::Stand(l)) => {
                    let (lx, lz) = landings[l];
                    let alpha = if area.trophy_start.is_some() {
                        inward_alpha(landings, l)
                    } else {
                        libm::atan2f(cz - f32::from(lz), cx - f32::from(lx))
                    };
                    c2_formats::mee::TrophySpot {
                        pos: l,
                        alpha: alpha.to_degrees(),
                        ..Default::default()
                    }
                }
                None => continue,
            };
            let Some(&(lx, lz)) = landings.get(spot.pos) else {
                continue;
            };
            let Some(sp) = self
                .species
                .get(ctype)
                .filter(|s| self.portrait_stands || !s.ani_time.is_empty())
            else {
                continue;
            };
            // How much bigger than usual, in `scaleA`s.
            let (s0, sa) = (
                sp.info.scale0 as f32 / 1000.0,
                sp.info.scale_a as f32 / 1000.0,
            );
            let k = if sa != 0.0 { (b.scale - s0) / sa } else { 0.0 };
            let x =
                f32::from(lx) * 256.0 + 128.0 + spot.offset[0] as f32 + k * spot.scale[0] as f32;
            let z =
                f32::from(lz) * 256.0 + 128.0 + spot.offset[2] as f32 + k * spot.scale[2] as f32;
            let y = area.land_height(x, z) + spot.offset[1] as f32 + k * spot.scale[1] as f32;
            let mut c = Character {
                ctype,
                pos: [x, y, z],
                ..Default::default()
            };
            c.reset(sp, rng, 128);
            c.pos = [x, y, z];
            // A phone room's walls are the stands' own: a spot table made for
            // another room's layout (its facings) must not turn them aside.
            c.alpha = if area.trophy_start.is_some() {
                inward_alpha(landings, spot.pos)
            } else {
                deg(spot.alpha)
            };
            // Without a spot's own point the plaque shows ahead of the nose
            // (`process_trophy`), so the look follows the facing set here, not the one `reset` saw.
            (c.lookx, c.lookz) = (c.alpha.cos(), c.alpha.sin());
            // An authored spot says where its plaque shows (`PlaceTrophy`).
            // Our plain stands have none, and a phone room's walls aren't
            // the ones a spot table was measured against.
            if matches!(at[slot], Some(TrophyPlace::Spot(_))) && area.trophy_start.is_none() {
                let px = f32::from(lx) * 256.0 + 128.0 + spot.plaque[0] as f32;
                let pz = f32::from(lz) * 256.0 + 128.0 + spot.plaque[2] as f32;
                let py = area.land_height(px, pz) + spot.plaque[1] as f32;
                c.plaque = Some([px, py, pz]);
            }
            c.beta = deg(spot.beta);
            c.gamma = deg(spot.gamma);
            c.state = slot as i32;
            c.scale = b.scale;
            // The pose: a model animation, shown by a phase of its own
            // (only for the animals the spot is made for).
            let own = spot.chars.contains(&ctype);
            if let (Some(a), Some(m), true) = (spot.anim, self.species[ctype].mee.as_mut(), own) {
                c.phase = m
                    .anim_index
                    .iter()
                    .position(|&x| x == a)
                    .unwrap_or_else(|| m.add_anim(a as i32));
                c.prev_phase = c.phase;
                c.ftime = 0;
            }
            self.chars.push(c);
        }
    }
}

/// The facing (radians, `(cos, sin)` over x, z) of the stand `at` in a walled
/// room: straight in from the wall it stands against, as the original ring's
/// rows do (`PlaceTrophy`), rather than toward the middle (a stand near a
/// corner would look sideways along the row). The wall is the one the stand is
/// proportionally furthest toward.
fn inward_alpha(landings: &[(u16, u16)], at: usize) -> f32 {
    use core::f32::consts::PI;
    let Some(&(lx, lz)) = landings.get(at) else {
        return 0.0;
    };
    let (mut x0, mut x1, mut z0, mut z1) = (u16::MAX, 0, u16::MAX, 0);
    for &(x, z) in landings {
        (x0, x1, z0, z1) = (x0.min(x), x1.max(x), z0.min(z), z1.max(z));
    }
    let (cx, cz) = (
        (f32::from(x0) + f32::from(x1)) / 2.0,
        (f32::from(z0) + f32::from(z1)) / 2.0,
    );
    let dx = (f32::from(lx) - cx) / ((f32::from(x1) - f32::from(x0)) / 2.0).max(1.0);
    let dz = (f32::from(lz) - cz) / ((f32::from(z1) - f32::from(z0)) / 2.0).max(1.0);
    match (dz.abs() >= dx.abs(), dx > 0.0, dz > 0.0) {
        (true, _, true) => PI * 1.5,
        (true, _, false) => PI / 2.0,
        (false, true, _) => PI,
        (false, false, _) => 0.0,
    }
}
