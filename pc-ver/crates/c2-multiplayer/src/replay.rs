//! Offline conformance replay driver reading dumps from C2RS's own puppets.

use std::collections::BTreeMap;

use hnet::record::{
    ref_name, Dump, Frame, Replay, ReplayConfig, ShownHunter, ShownWorld, Sound, TrophyEntry,
    LATE_SOUND_MS, THUNDER_UNITS_PER_SECOND,
};
use hnet::session::{ClientEvent, ClientPhase, ClientSession};
use hnet_proto::figure::FIGURE_LENGTHS;
use hnet_proto::ground::Ground;
use hnet_proto::msg::ImpactTarget;
use hnet_proto::types::{Life, Pos, Time32};

use crate::puppets::PuppetBridge;
use crate::synthetic::{SpeciesMap, SyntheticBase};
use crate::Error;

/// Replays a `.hnrec` recording through C2RS's [`SyntheticBase`] and [`PuppetBridge`]
/// and returns the resulting [`Dump`].
pub fn run_replay(recording_name: &str, bytes: &[u8]) -> Result<Dump, Error> {
    let mut replay = Replay::open(bytes, ReplayConfig::default())?;
    let mut base = SyntheticBase::new()?;
    let mut puppets = PuppetBridge::default();
    let mut species = SpeciesMap::default();

    let mut dump = Dump {
        recording: recording_name.to_owned(),
        figure: Some(FIGURE_LENGTHS),
        ..Default::default()
    };
    let mut last_clips: BTreeMap<u16, (u8, u16)> = BTreeMap::new();
    let mut last_rt: Option<Time32> = None;
    let mut deaths: BTreeMap<u8, Time32> = BTreeMap::new();

    while let Some(step) = replay.step() {
        while let Some(ev) = replay.poll_event() {
            let listener = replay.own_hunter().map(|h| h.pos.to_units());
            match &ev {
                ClientEvent::Enter => {
                    if let Some(ids) = replay.session().ids() {
                        species = base.bind_ids(ids)?;
                    }
                }
                ClientEvent::HuntStart { .. } => {
                    puppets.clear(&mut base.hunt.herd);
                    last_clips.clear();
                    last_rt = None;
                    if let Some(ids) = replay.session().ids() {
                        species = base.bind_ids(ids)?;
                    }
                }
                ClientEvent::Spawn(s) => {
                    if let Some(ctype) = species.ctype_for(s.species) {
                        puppets.ensure_puppet(&mut base.hunt.herd, s.creature, ctype);
                    }
                }
                ClientEvent::Despawn(d) => {
                    puppets.despawn(&mut base.hunt.herd, d.creature);
                    last_clips.remove(&d.creature);
                }
                _ => {}
            }
            record_event_sounds(
                replay.session(),
                &ev,
                &base.terrain,
                listener,
                &mut deaths,
                &mut dump,
            );
        }

        let session = replay.session();
        let hunting = session.phase() == ClientPhase::Hunting;
        match session.render_time().filter(|_| hunting) {
            Some(rt) if last_rt.is_none_or(|l| rt > l) => {
                let sampled = session.creatures_at(rt, &base.terrain);
                puppets.apply_samples(&mut base.hunt.herd, &species, &sampled);
                let shown = puppets.read_shown(&base.hunt.herd, &species);

                let mut seen = BTreeMap::new();
                for c in &shown {
                    let now = (c.clip, c.clip_time);
                    if let Some(&(prev_clip, prev_time)) = last_clips.get(&c.id) {
                        let derived = species
                            .ctype_for_id_or_check(&c.species)
                            .is_some_and(|ct| species.derived_sounds(ct));
                        if derived && (now.0 != prev_clip || now.1 < prev_time) {
                            let start = rt
                                .saturating_sub(u32::from(now.1))
                                .max(last_rt.unwrap_or(0));
                            dump.sounds.push(Sound {
                                time: start,
                                kind: "clip".to_owned(),
                                source: format!("creature {}", c.id),
                                sound: now.0.to_string(),
                                pos: c.pos,
                            });
                        }
                    }
                    seen.insert(c.id, now);
                }
                last_clips = seen;
                last_rt = Some(rt);
            }
            Some(_) => {}
            None => {
                last_clips.clear();
                last_rt = None;
            }
        }

        for &t in &step.dump {
            let sampled = session.creatures_at(t, &base.terrain);
            puppets.apply_samples(&mut base.hunt.herd, &species, &sampled);
            let creatures = puppets.read_shown(&base.hunt.herd, &species);
            let hunters = sample_hunters(session, t);
            let world = sample_world(session, t);
            dump.frames.push(Frame {
                t,
                creatures,
                hunters,
                world,
            });
        }
    }

    Ok(dump)
}

trait SpeciesLookupExt {
    fn ctype_for_id_or_check(&self, id: &str) -> Option<usize>;
}

impl SpeciesLookupExt for SpeciesMap {
    fn ctype_for_id_or_check(&self, id: &str) -> Option<usize> {
        crate::synthetic::SYNTHETIC_SPECIES
            .iter()
            .position(|(name, _)| *name == id)
    }
}

fn sample_hunters(session: &ClientSession, t: Time32) -> Vec<ShownHunter> {
    let ids = session.ids();
    let mut hunters = Vec::new();
    for (player, view) in session.hunters_at(t) {
        if let Some(pose) = session.figure_at(player, t, &FIGURE_LENGTHS) {
            hunters.push(ShownHunter {
                player,
                pos: view.pos,
                yaw: view.yaw,
                clip: pose.clip.name().to_owned(),
                clip_time: pose.time,
                weapon: (!view.weapon.is_none()).then(|| ref_name(ids, view.weapon)),
            });
        }
    }
    hunters
}

fn sample_world(session: &ClientSession, t: Time32) -> Option<ShownWorld> {
    session.world_at(t).map(|w| ShownWorld {
        time_of_day: w.time_of_day.as_u8(),
        wind_toward: w.wind_toward,
        wind_speed: w.wind_speed,
        rain: w.rain,
        snow: w.snow,
        cover: w.cover,
        fog: w.fog,
        lightning: w.lightning,
        view_distance: w.view_distance,
        clouds_speed: w.clouds_speed,
        fog_override: w.fog_override.map(|f| [f.start, f.end]),
        color_override: w.color_override,
    })
}

fn units(p: Pos) -> [f32; 3] {
    p.to_units()
}

fn record_event_sounds(
    session: &ClientSession,
    ev: &ClientEvent,
    ground: &dyn Ground,
    listener: Option<[f32; 3]>,
    deaths: &mut BTreeMap<u8, Time32>,
    dump: &mut Dump,
) {
    let rt = session.render_time();
    let me = session.player();
    let ids = session.ids();
    let shown = |time: Time32| -> Option<Time32> {
        match rt {
            Some(rt) if rt > time.saturating_add(LATE_SOUND_MS) => None,
            Some(rt) => Some(time.max(rt)),
            None => Some(time),
        }
    };
    let hunter_pos = |player: u8, t: Time32| -> Option<[f32; 3]> {
        session
            .hunters_at(t)
            .into_iter()
            .find(|(p, _)| *p == player)
            .map(|(_, v)| v.pos)
    };
    let push_sound = |dump: &mut Dump, time, kind: &str, source, sound, pos| {
        dump.sounds.push(Sound {
            time,
            kind: kind.to_owned(),
            source,
            sound,
            pos,
        });
    };

    match ev {
        ClientEvent::ShotSeen(s) if Some(s.shooter) != me => {
            if let Some(t) = shown(s.fire_time) {
                let source = format!("hunter {}", s.shooter);
                push_sound(
                    dump,
                    t,
                    "shot",
                    source.clone(),
                    ref_name(ids, s.weapon),
                    units(s.origin),
                );
                for i in &s.impacts {
                    let target = match i.target {
                        ImpactTarget::Ground => "ground",
                        ImpactTarget::Water => "water",
                        ImpactTarget::Object => "object",
                        ImpactTarget::Creature { .. } => "creature",
                    };
                    push_sound(
                        dump,
                        t,
                        "impact",
                        source.clone(),
                        target.to_owned(),
                        units(i.point),
                    );
                }
            }
        }
        ClientEvent::CreatureSound(c) => {
            if let Some(t) = shown(c.time) {
                let pos = session
                    .sync()
                    .and_then(|s| s.decoder().creature_at(c.creature, t, ground))
                    .map_or([0.0; 3], |s| s.view.pos);
                push_sound(
                    dump,
                    t,
                    "creature",
                    format!("creature {}", c.creature),
                    c.sound.to_string(),
                    pos,
                );
            }
        }
        ClientEvent::HunterAction(a) if Some(a.player) != me => {
            if let Some(t) = shown(a.time) {
                let pos = hunter_pos(a.player, t).unwrap_or([0.0; 3]);
                push_sound(
                    dump,
                    t,
                    "action",
                    format!("hunter {}", a.player),
                    format!("{:?}", a.action).to_lowercase(),
                    pos,
                );
            }
        }
        ClientEvent::Call(c) if Some(c.player) != me => {
            if let Some(t) = shown(c.time) {
                push_sound(
                    dump,
                    t,
                    "call",
                    format!("hunter {}", c.player),
                    format!("{} {}", ref_name(ids, c.call), c.variant),
                    units(c.pos),
                );
            }
        }
        ClientEvent::Lightning(l) => {
            if let Some(t) = shown(l.time) {
                let (x, z) = (l.point.x as f64 / 16.0, l.point.z as f64 / 16.0);
                let distance = listener.map_or(0.0, |p| (p[0] as f64 - x).hypot(p[2] as f64 - z));
                let delay = (distance / THUNDER_UNITS_PER_SECOND * 1000.0).round() as u32;
                let y = ground.ground(x, z);
                push_sound(
                    dump,
                    t.saturating_add(delay),
                    "thunder",
                    "world".to_owned(),
                    String::new(),
                    [x as f32, y, z as f32],
                );
            }
        }
        ClientEvent::HunterKilled(k) if Some(k.victim) != me => {
            deaths.insert(k.victim, k.time);
            if let Some(t) = shown(k.time) {
                push_sound(
                    dump,
                    t,
                    "death",
                    format!("hunter {}", k.victim),
                    String::new(),
                    units(k.at),
                );
            }
        }
        ClientEvent::HunterLife(l) if l.state == Life::Dead && Some(l.player) != me => {
            let told = deaths
                .get(&l.player)
                .is_some_and(|&d| l.time.abs_diff(d) <= LATE_SOUND_MS);
            if !told {
                deaths.insert(l.player, l.time);
                if let Some(t) = shown(l.time) {
                    push_sound(
                        dump,
                        t,
                        "death",
                        format!("hunter {}", l.player),
                        String::new(),
                        units(l.pos),
                    );
                }
            }
        }
        ClientEvent::Collect(c) => {
            if let Some(t) = shown(c.start) {
                push_sound(
                    dump,
                    t,
                    "collect",
                    format!("creature {}", c.creature),
                    String::new(),
                    units(c.at),
                );
            }
        }
        ClientEvent::SupplyDrop(s) => {
            if let Some(t) = shown(s.time) {
                push_sound(
                    dump,
                    t,
                    "supply_drop",
                    format!("hunter {}", s.player),
                    String::new(),
                    units(s.at),
                );
            }
        }
        ClientEvent::Trophies(settled) => {
            for t in &settled.banked {
                let k = &t.kill;
                dump.trophies.push(TrophyEntry {
                    creature: k.creature,
                    species: ref_name(ids, k.species),
                    killer: k.killer,
                    shot: k.shot,
                    weapon: (!k.weapon.is_none()).then(|| ref_name(ids, k.weapon)),
                    score: k.score,
                    weight: k.weight,
                    time: k.time,
                });
            }
        }
        _ => {}
    }
}
