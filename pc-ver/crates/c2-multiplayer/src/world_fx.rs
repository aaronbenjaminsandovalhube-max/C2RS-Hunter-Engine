//! Creature sounds and lightning crossing the wire.
//!
//! The host sends every sound its creatures make (the id table marks species
//! `SoundMode::Explicit`) and every lightning strike; clients turn them back
//! into game events at the creature or the strike.

use c2_core::dino::{DinoEvent, Herd, PUPPET_UID};
use c2_core::frame::{local, shared};
use c2_core::game::GameEvent;
use hnet::clock::Clock;
use hnet::socket::DatagramSocket;
use hnet_proto::msg::{CreatureSound, Lightning};
use hnet_proto::types::{Frac8, PosXZ, Time32};

use crate::host::HostAdapter;
use crate::Error;

/// The most creature sounds one tick sends.
pub const MAX_SOUNDS_PER_TICK: usize = 8;

/// The wire's highest species sound index.
const MAX_SPECIES_SOUND: usize = 63;

/// The sounds the host's creatures made this tick, as wire messages.
///
/// Puppets and creatures with no number a client could name are skipped.
pub fn creature_sounds_from_events(
    events: &[GameEvent],
    herd: &Herd,
    time: Time32,
) -> Vec<CreatureSound> {
    let mut out = Vec::new();
    for ev in events {
        let GameEvent::Dino(DinoEvent::Sound { index, sound, .. }) = ev else {
            continue;
        };
        if out.len() >= MAX_SOUNDS_PER_TICK || *sound > MAX_SPECIES_SOUND {
            continue;
        }
        let Some(ch) = herd.chars.get(*index).filter(|c| !c.puppet) else {
            continue;
        };
        let Ok(creature) = u16::try_from(ch.uid()) else {
            continue;
        };
        if creature == 0 {
            continue;
        }
        out.push(CreatureSound {
            hunt: 0,
            creature,
            sound: *sound as u8,
            time,
        });
    }
    out
}

/// What a client plays for the host's creature sounds: the species sound at
/// the puppet. Calls (wire sounds 64 to 127) and creatures not in the herd are
/// skipped.
pub fn puppet_sound_events(sounds: &[CreatureSound], herd: &Herd) -> Vec<GameEvent> {
    sounds
        .iter()
        .filter(|s| s.sound <= MAX_SPECIES_SOUND as u8)
        .filter_map(|s| {
            let uid = PUPPET_UID | u32::from(s.creature);
            let index = herd.chars.iter().position(|c| c.uid() == uid)?;
            Some(GameEvent::Dino(DinoEvent::Sound {
                index,
                sound: usize::from(s.sound),
                pos: herd.chars[index].pos,
            }))
        })
        .collect()
}

/// A strike at (`x`, `z`) in the shared frame, for the wire.
pub fn lightning_at(x: f64, z: f64, strength: f32, time: Time32) -> Lightning {
    Lightning {
        hunt: 0,
        time,
        point: PosXZ::from_units(x, z),
        strength: Frac8::from_f32(strength.clamp(0.0, 1.0)),
    }
}

/// Where a strike lands in the game's frame and how far it is from `from`
/// (units, along the ground).
pub fn strike_for(l: &Lightning, from: [f32; 3]) -> ([f32; 2], f32) {
    let (x, z) = local(f64::from(l.point.x) / 16.0, f64::from(l.point.z) / 16.0);
    let distance = ((x - from[0]).powi(2) + (z - from[2]).powi(2)).sqrt();
    ([x, z], distance)
}

impl<S: DatagramSocket, C: Clock> HostAdapter<S, C> {
    /// Tells every client of a lightning strike at (`x`, `z`) in the shared frame.
    pub fn send_lightning(&mut self, x: f64, z: f64, strength: f32) -> Result<(), Error> {
        let now = self.session().session_time();
        self.session_mut()
            .lightning(lightning_at(x, z, strength, now))
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Sends the creature sounds this tick's `events` hold.
    pub(crate) fn send_creature_sounds(&mut self, herd: &Herd, events: &[GameEvent]) {
        let now = self.session().session_time();
        for s in creature_sounds_from_events(events, herd, now) {
            let _ = self.session_mut().creature_sound(s);
        }
    }
}

/// The shared-frame point of a C2RS local position, for a strike.
pub fn shared_xz(p: [f32; 3]) -> (f64, f64) {
    let s = shared(p);
    (s[0], s[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_core::dino::Character;

    fn herd_with(chars: Vec<Character>) -> Herd {
        let mut h = Herd {
            chars,
            ..Default::default()
        };
        h.assign_uids();
        h
    }

    fn snd(index: usize, sound: usize) -> GameEvent {
        GameEvent::Dino(DinoEvent::Sound {
            index,
            sound,
            pos: [0.0; 3],
        })
    }

    #[test]
    fn host_sounds_name_the_creature_and_skip_puppets() {
        let mut herd = herd_with(vec![Character::default(), Character::default()]);
        herd.set_puppet_uid(1, 7);
        let uid0 = herd.chars[0].uid() as u16;
        let out =
            creature_sounds_from_events(&[snd(0, 3), snd(1, 2), snd(9, 1), snd(0, 64)], &herd, 5);
        assert_eq!(out.len(), 1);
        assert_eq!((out[0].creature, out[0].sound), (uid0, 3));
    }

    #[test]
    fn a_tick_sends_a_bounded_number_of_sounds() {
        let herd = herd_with(vec![Character::default()]);
        let events = vec![snd(0, 1); 40];
        assert_eq!(
            creature_sounds_from_events(&events, &herd, 0).len(),
            MAX_SOUNDS_PER_TICK
        );
    }

    #[test]
    fn a_client_plays_the_sound_at_the_puppet() {
        let mut herd = herd_with(vec![Character {
            pos: [10.0, 2.0, 30.0],
            ..Default::default()
        }]);
        herd.set_puppet_uid(0, 42);
        let sounds = [
            CreatureSound {
                hunt: 0,
                creature: 42,
                sound: 4,
                time: 0,
            },
            CreatureSound {
                hunt: 0,
                creature: 43,
                sound: 4,
                time: 0,
            },
            CreatureSound {
                hunt: 0,
                creature: 42,
                sound: 70,
                time: 0,
            },
        ];
        let evs = puppet_sound_events(&sounds, &herd);
        assert_eq!(evs.len(), 1);
        assert!(matches!(
            evs[0],
            GameEvent::Dino(DinoEvent::Sound { index: 0, sound: 4, pos }) if pos == [10.0, 2.0, 30.0]
        ));
    }

    #[test]
    fn a_strike_lands_where_it_was_sent_and_measures_its_distance() {
        let at = [300.0f32, 5.0, -200.0];
        let (x, z) = shared_xz(at);
        let l = lightning_at(x, z, 0.5, 1);
        let (pos, d) = strike_for(&l, [0.0, 0.0, 0.0]);
        assert!((pos[0] - 300.0).abs() < 0.2 && (pos[1] + 200.0).abs() < 0.2);
        assert!((d - (300.0f32.hypot(200.0))).abs() < 0.5);
    }
}
