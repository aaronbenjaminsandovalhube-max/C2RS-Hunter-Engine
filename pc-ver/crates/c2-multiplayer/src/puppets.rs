//! C2RS puppet management on [`c2_core::dino::Herd`].
//!
//! Spawns, updates, removes, and reads back `Character` puppets using C2RS's
//! shared-frame conversions ([`c2_core::frame`]) and puppet UID namespace
//! ([`Herd::set_puppet_uid`]).

use std::collections::BTreeMap;

use c2_core::dino::{Character, Herd, PUPPET_UID};
use c2_core::frame::{creature_alpha, creature_yaw, local, shared};
use hnet::record::ShownCreature;
use hnet::sync::CreatureSample;
use hnet_proto::msg::CreatureFlags;

use crate::synthetic::SpeciesMap;

/// Per-puppet metadata that `c2_core::dino::Character` does not directly carry
/// on the wire scale (visibility flag, wire life state).
#[derive(Debug, Clone, Copy, Default)]
struct PuppetMeta {
    wire_id: u16,
    herd_idx: usize,
    hidden: bool,
    life: u8,
}

/// Bridges `hnet` creature samples to C2RS [`Herd`] puppets.
#[derive(Debug, Default)]
pub struct PuppetBridge {
    meta: BTreeMap<u16, PuppetMeta>,
}

impl PuppetBridge {
    /// Clears all puppet metadata (e.g. on hunt start / reconnect). Returns
    /// the removed indices, highest first, so each can be applied in turn to
    /// [`c2_core::game::Hunt::character_removed`].
    pub fn clear(&mut self, herd: &mut Herd) -> Vec<usize> {
        let gone: Vec<usize> = (0..herd.chars.len())
            .rev()
            .filter(|&i| herd.chars[i].puppet)
            .collect();
        herd.chars.retain(|c| !c.puppet);
        self.meta.clear();
        gone
    }

    /// Refreshes cached `herd.chars` indices for all tracked puppets in one pass.
    fn refresh_indices(&mut self, herd: &Herd) {
        for (idx, ch) in herd.chars.iter().enumerate() {
            if ch.puppet {
                let wire_id = (ch.uid() & !PUPPET_UID) as u16;
                if let Some(meta) = self.meta.get_mut(&wire_id) {
                    meta.herd_idx = idx;
                }
            }
        }
    }

    fn update_existing_puppet(herd: &mut Herd, idx: usize, ctype: usize, ai: i32) {
        let ch = &mut herd.chars[idx];
        ch.ctype = ctype;
        ch.ai = ai;
        if ch.scale <= 0.0 {
            ch.scale = 1.0;
        }
    }

    /// Ensures a C2RS puppet exists for `wire_id` and `ctype`, returning its index in `herd.chars`.
    pub fn ensure_puppet(&mut self, herd: &mut Herd, wire_id: u16, ctype: usize) -> Option<usize> {
        if wire_id == 0 {
            return None;
        }
        let ai = herd
            .species
            .get(ctype)
            .map(|s| s.info.ai)
            .filter(|&ai| ai != 0)
            .unwrap_or(1);
        let target_uid = PUPPET_UID | u32::from(wire_id);
        if let Some(&meta) = self.meta.get(&wire_id) {
            if herd
                .chars
                .get(meta.herd_idx)
                .is_some_and(|c| c.uid() == target_uid)
            {
                Self::update_existing_puppet(herd, meta.herd_idx, ctype, ai);
                return Some(meta.herd_idx);
            }
            self.refresh_indices(herd);
            if let Some(&refreshed) = self.meta.get(&wire_id) {
                if herd
                    .chars
                    .get(refreshed.herd_idx)
                    .is_some_and(|c| c.uid() == target_uid)
                {
                    Self::update_existing_puppet(herd, refreshed.herd_idx, ctype, ai);
                    return Some(refreshed.herd_idx);
                }
            }
        }
        if let Some(idx) = herd.chars.iter().position(|c| c.uid() == target_uid) {
            Self::update_existing_puppet(herd, idx, ctype, ai);
            self.meta
                .entry(wire_id)
                .and_modify(|m| m.herd_idx = idx)
                .or_insert(PuppetMeta {
                    wire_id,
                    herd_idx: idx,
                    hidden: false,
                    life: 0,
                });
            return Some(idx);
        }
        let ch = Character {
            ctype,
            ai,
            scale: 1.0,
            pp_morph_time: c2_core::dino::PMORPH_TIME,
            ..Default::default()
        };
        let idx = herd.chars.len();
        herd.chars.push(ch);
        if herd.set_puppet_uid(idx, u32::from(wire_id)).is_none() {
            herd.chars.pop();
            return None;
        }
        self.meta.insert(
            wire_id,
            PuppetMeta {
                wire_id,
                herd_idx: idx,
                hidden: false,
                life: 0,
            },
        );
        Some(idx)
    }

    /// Removes the C2RS puppet for `wire_id` if present and returns the herd
    /// index it held, for [`c2_core::game::Hunt::character_removed`].
    pub fn despawn(&mut self, herd: &mut Herd, wire_id: u16) -> Option<usize> {
        let target_uid = PUPPET_UID | u32::from(wire_id);
        if let Some(meta) = self.meta.remove(&wire_id) {
            if herd
                .chars
                .get(meta.herd_idx)
                .is_some_and(|c| c.uid() == target_uid)
            {
                herd.chars.remove(meta.herd_idx);
                for other in self.meta.values_mut() {
                    if other.herd_idx > meta.herd_idx {
                        other.herd_idx -= 1;
                    }
                }
                return Some(meta.herd_idx);
            }
        }
        let at = herd.chars.iter().position(|c| c.uid() == target_uid);
        herd.chars.retain(|c| c.uid() != target_uid);
        at
    }

    /// Applies sampled `hnet` creatures to C2RS's puppets in `herd`.
    pub fn apply_samples(
        &mut self,
        herd: &mut Herd,
        species: &SpeciesMap,
        samples: &[CreatureSample],
    ) {
        // Hide any puppets not in the current sample set; Spawn/Despawn manage lifetime.
        for meta in self.meta.values_mut() {
            meta.hidden = true;
        }

        for s in samples {
            let Some(ctype) = species.ctype_for(s.species) else {
                continue;
            };
            let Some(idx) = self.ensure_puppet(herd, s.id, ctype) else {
                continue;
            };
            let hidden = s.view.flags.has(CreatureFlags::HIDDEN);
            let life = s.view.flags.0 & CreatureFlags::LIFE_MASK;

            let (lx, lz) = local(f64::from(s.view.pos[0]), f64::from(s.view.pos[2]));
            let ch = &mut herd.chars[idx];
            ch.pos = [lx, s.view.pos[1], lz];
            ch.alpha = creature_alpha(f64::from(s.view.heading));
            ch.beta = s.view.tilt_pitch;
            ch.gamma = s.view.tilt_roll;
            ch.phase = usize::from(s.view.clip);
            ch.prev_phase = ch.phase;
            ch.pp_morph_time = c2_core::dino::PMORPH_TIME;
            ch.ftime = i32::from(s.view.clip_time);
            ch.health = i32::from(s.view.health.0);
            ch.scale = if s.view.scale > 0.0 {
                s.view.scale
            } else {
                1.0
            };

            if let Some(meta) = self.meta.get_mut(&s.id) {
                meta.hidden = hidden;
                meta.life = life;
            }
        }
    }

    /// Reads the currently visible puppets directly from `herd.chars` in the dump's shared format.
    pub fn read_shown(&self, herd: &Herd, species: &SpeciesMap) -> Vec<ShownCreature> {
        let mut out = Vec::new();
        for ch in &herd.chars {
            if !ch.puppet {
                continue;
            }
            let wire_id = (ch.uid() & !PUPPET_UID) as u16;
            let Some(meta) = self.meta.get(&wire_id) else {
                continue;
            };
            if meta.hidden {
                continue;
            }
            let Some(species_id) = species.id_for_ctype(ch.ctype) else {
                continue;
            };
            let p = shared(ch.pos);
            out.push(ShownCreature {
                id: meta.wire_id,
                species: species_id.to_owned(),
                pos: [p[0] as f32, p[1] as f32, p[2] as f32],
                heading: creature_yaw(ch.alpha) as f32,
                tilt: [ch.beta.to_degrees(), ch.gamma.to_degrees()],
                clip: ch.phase as u8,
                clip_time: ch.ftime as u16,
                life: meta.life,
                health: ch.health as u8,
            });
        }
        out.sort_by_key(|c| c.id);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthetic::{SyntheticBase, SYNTHETIC_SPECIES};
    use c2_core::dino::{DinoInfo, Species};
    use hnet_proto::interp::CreatureView;
    use hnet_proto::msg::{IdEntry, IdKind, IdTable, SoundMode, SpeciesClips, BASE_GAME_MOD};
    use hnet_proto::snapshot::AiFlags;
    use hnet_proto::types::{ContentId, Frac8, Ref};

    fn test_species_map() -> SpeciesMap {
        let mut entries = Vec::new();
        for (name, clips) in SYNTHETIC_SPECIES {
            entries.push(IdEntry {
                kind: IdKind::Species,
                mod_index: BASE_GAME_MOD,
                id: ContentId::new(name).expect("valid id"),
                species: Some(SpeciesClips {
                    clips: vec![500; clips],
                    sounds: SoundMode::Derived,
                }),
            });
        }
        let ids = IdTable { entries };
        let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(id, _)| *id).collect();
        let (map, unknown) = SpeciesMap::bind_with_unknown(&ids, &species_ids);
        assert!(unknown.is_empty());
        map
    }

    #[test]
    fn wire_id_zero_does_not_leak_non_puppet_character() {
        let mut bridge = PuppetBridge::default();
        let mut herd = Herd::default();

        assert_eq!(bridge.ensure_puppet(&mut herd, 0, 0), None);
        assert!(
            herd.chars.is_empty(),
            "wire_id == 0 must not push a character into herd.chars"
        );

        let species = test_species_map();
        let sample = CreatureSample {
            id: 0,
            species: Ref(0),
            view: CreatureView {
                pos: [0.0, 0.0, 0.0],
                heading: 0.0,
                tilt_pitch: 0.0,
                tilt_roll: 0.0,
                clip: 0,
                clip_time: 0,
                flags: CreatureFlags(0),
                health: Frac8(255),
                ai: AiFlags(0),
                ai_player: 0,
                scale: 1.0,
            },
            time: 0,
            newest: 0,
        };
        bridge.apply_samples(&mut herd, &species, &[sample]);
        assert!(
            herd.chars.is_empty(),
            "apply_samples with wire_id == 0 must not leak a character"
        );
    }

    #[test]
    fn puppet_gets_nonzero_scale_and_species_ai() {
        let base = SyntheticBase::new().expect("synthetic base");
        let mut herd = Herd::default();
        let mut info = DinoInfo::from_def(&Default::default());
        info.ai = 12;
        herd.species.push(Species::new(info, &base.cars[0]));

        let mut bridge = PuppetBridge::default();
        let species = test_species_map();

        let zero_scale_sample = CreatureSample {
            id: 7,
            species: Ref(0),
            view: CreatureView {
                pos: [100.0, 0.0, -200.0],
                heading: 45.0,
                tilt_pitch: 0.0,
                tilt_roll: 0.0,
                clip: 0,
                clip_time: 0,
                flags: CreatureFlags(0),
                health: Frac8(255),
                ai: AiFlags(0),
                ai_player: 0,
                scale: 0.0,
            },
            time: 0,
            newest: 0,
        };
        bridge.apply_samples(&mut herd, &species, &[zero_scale_sample]);
        assert_eq!(herd.chars.len(), 1);
        assert!(herd.chars[0].puppet);
        assert_eq!(herd.chars[0].ai, 12);
        assert_eq!(herd.chars[0].scale, 1.0);

        let scaled_sample = CreatureSample {
            view: CreatureView {
                scale: 1.75,
                ..zero_scale_sample.view
            },
            ..zero_scale_sample
        };
        bridge.apply_samples(&mut herd, &species, &[scaled_sample]);
        assert_eq!(herd.chars[0].scale, 1.75);
    }

    #[test]
    fn cached_herd_indices_survive_despawn_and_external_shift() {
        let mut herd = Herd::default();
        // Prepend a non-puppet character so puppets start at index 1+.
        herd.chars.push(Character::default());

        let mut bridge = PuppetBridge::default();
        let idx1 = bridge.ensure_puppet(&mut herd, 10, 0).expect("puppet 10");
        let idx2 = bridge.ensure_puppet(&mut herd, 20, 0).expect("puppet 20");
        let idx3 = bridge.ensure_puppet(&mut herd, 30, 0).expect("puppet 30");
        assert_eq!((idx1, idx2, idx3), (1, 2, 3));

        // Despawn middle puppet: puppet 30 shifts from index 3 to 2.
        assert_eq!(bridge.despawn(&mut herd, 20), Some(2));
        assert_eq!(bridge.despawn(&mut herd, 99), None);
        assert_eq!(bridge.ensure_puppet(&mut herd, 10, 0), Some(1));
        assert_eq!(bridge.ensure_puppet(&mut herd, 30, 0), Some(2));

        // Externally remove the non-puppet character at index 0: puppets shift down by 1.
        herd.chars.remove(0);
        assert_eq!(bridge.ensure_puppet(&mut herd, 30, 0), Some(1));
        assert_eq!(bridge.ensure_puppet(&mut herd, 10, 0), Some(0));
        assert_eq!(herd.chars[0].uid(), PUPPET_UID | 10);
        assert_eq!(herd.chars[1].uid(), PUPPET_UID | 30);
    }
}
