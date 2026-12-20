//! Unit tests for `run_ticks` (single-player baseline and multiplayer observer).

use c2_core::area::{Area, TimeOfDay, NO_OBJECT, NO_WATER};
use c2_core::dino::Herd;
use c2_core::game::{Hunt, HuntInput, HuntOptions, Weapons};
use c2_core::player::Player;
use c2_core::rng::MsRand;
use c2_formats::bits::Bits;
use c2_formats::map::{Map, CELLS, HALF_CELLS};
use c2_formats::rsc::Rsc;
use c2_formats::sav::{Save, TrophyItem};

use super::update::run_tick_loop;
use super::TICK_MS;

fn minimal_area() -> Area {
    let map = Map {
        height: vec![64; CELLS],
        texture1: vec![0; CELLS],
        texture2: vec![0; CELLS],
        objects: vec![NO_OBJECT; CELLS],
        flags: vec![0; CELLS],
        light: [vec![128; CELLS], vec![128; CELLS], vec![128; CELLS]],
        water: vec![NO_WATER; CELLS],
        object_height: vec![0; CELLS],
        fogs: vec![0; HALF_CELLS],
        ambient: vec![0; HALF_CELLS],
    };
    let rsc = Rsc {
        fade_rgb: [[0; 3]; 3],
        trans_rgb: [[0; 3]; 3],
        textures: vec![vec![0; 128 * 128]],
        objects: vec![],
        skies: [vec![0; 256 * 256], vec![0; 256 * 256], vec![0; 256 * 256]],
        sky_map: vec![0; 128 * 128],
        fogs: vec![],
        random_sounds: vec![],
        ambients: vec![],
        waters: vec![],
    };
    Area::new(map, rsc, TimeOfDay::Day)
}

fn minimal_hunt(area: &Area) -> Hunt {
    Hunt::new(
        area,
        Player::new(area, (512, 512)),
        Herd::default(),
        Weapons::new(Vec::new(), Vec::new(), Bits::default(), false),
        MsRand::new(1),
        HuntOptions::default(),
        Save {
            player_name_raw: [0; 128],
            reg_number: 0,
            score: 0,
            rank: 0,
            last: Default::default(),
            total: Default::default(),
            bodies: [TrophyItem::default(); 24],
            options: Default::default(),
        },
    )
}

#[test]
fn run_ticks_single_player_accumulator_and_one_shot_inputs() {
    let area = minimal_area();
    let mut hunt = minimal_hunt(&area);
    let mut acc_ms = 0.0f32;
    let mut empty_reload = None;
    let mut pending = HuntInput::default();
    let mut events = Vec::new();

    // 25ms -> 2 ticks of 10ms, 5ms remainder; one-shot inputs only on tick 0.
    let mut hin = HuntInput {
        toggle_map: true,
        call: true,
        ..Default::default()
    };
    hin.controls.mouse = (12.0, -4.0);

    let mut seen_toggles = Vec::new();
    let mut seen_mouse = Vec::new();
    run_tick_loop(
        &mut acc_ms,
        &mut hunt,
        &mut empty_reload,
        &mut pending,
        hin,
        0.025,
        |h, input| {
            seen_toggles.push(input.toggle_map);
            seen_mouse.push(input.controls.mouse);
            h.tick(&area, &[], input, TICK_MS as i32, &mut events);
        },
    );

    assert_eq!(seen_toggles, vec![true, false]);
    assert_eq!(seen_mouse, vec![(12.0, -4.0), (0.0, 0.0)]);
    assert!((acc_ms - 5.0).abs() < 1e-4);
    assert_eq!(hunt.real_time, 20);

    // Huge dt clamps accumulator to 250ms (25 ticks).
    let mut ticks = 0usize;
    run_tick_loop(
        &mut acc_ms,
        &mut hunt,
        &mut empty_reload,
        &mut pending,
        HuntInput::default(),
        10.0,
        |h, input| {
            ticks += 1;
            h.tick(&area, &[], input, TICK_MS as i32, &mut events);
        },
    );
    assert_eq!(ticks, 25);
    assert!((acc_ms - 0.0).abs() < 1e-4);
}

#[cfg(feature = "multiplayer")]
#[test]
fn run_ticks_observer_updates_puppets_from_virtual_link_host() {
    use c2_multiplayer::hnet::clock::Clock;
    use c2_multiplayer::hnet::session::{Host, HostConfig, SessionData};
    use c2_multiplayer::hnet::socket::DatagramSocket;
    use c2_multiplayer::hnet_mods::ModSettings;
    use c2_multiplayer::hnet_proto::clip::ClipTriple;
    use c2_multiplayer::hnet_proto::msg::{
        CreatureFlags, IdEntry, IdKind, IdTable, SoundMode, SpeciesClips, BASE_GAME_MOD,
    };
    use c2_multiplayer::hnet_proto::snapshot::{AiFlags, CreatureEntry, WorldState};
    use c2_multiplayer::hnet_proto::types::{
        ContentId, Engine, Frac8, Heading, Life, Pos, Ref, Scale, Tilt,
    };
    use c2_multiplayer::observer::{
        BoxedObserverClient, ObserverClient, ObserverConfig, ObserverState,
    };
    use c2_multiplayer::sim::{SimClock, VirtualNet, VirtualSocket};
    use c2_multiplayer::synthetic::{SyntheticBase, SYNTHETIC_SPECIES};

    use crate::net::ObserverSession;

    let clock = SimClock::new();
    let net = VirtualNet::new();
    let Ok(host_addr) = "127.0.0.1:29170".parse() else {
        panic!("valid host addr");
    };
    let Ok(client_addr) = "127.0.0.1:40002".parse() else {
        panic!("valid client addr");
    };
    let Ok(host_sock) = net.bind(host_addr) else {
        panic!("bind host");
    };
    let Ok(client_sock) = net.bind(client_addr) else {
        panic!("bind client");
    };

    let mut entries: Vec<IdEntry> = SYNTHETIC_SPECIES
        .iter()
        .map(|(name, clips)| {
            let Some(id) = ContentId::new(name) else {
                panic!("valid content id");
            };
            IdEntry {
                kind: IdKind::Species,
                mod_index: BASE_GAME_MOD,
                id,
                species: Some(SpeciesClips {
                    clips: vec![500; *clips],
                    sounds: SoundMode::Derived,
                }),
            }
        })
        .collect();
    let Some(map_id) = ContentId::new("dh:area1") else {
        panic!("valid map id");
    };
    entries.push(IdEntry {
        kind: IdKind::Map,
        mod_index: BASE_GAME_MOD,
        id: map_id,
        species: None,
    });

    let data = SessionData {
        game_id: "c2-test".to_owned(),
        base_hash: [7u8; 32],
        engine: Engine::Test,
        engine_version: "0.11.0".to_owned(),
        mod_settings: ModSettings::default(),
        mods: Vec::new(),
    };
    let host_cfg = HostConfig::new("TestHost", "Host", data, IdTable { entries });
    let Ok(mut host) = Host::<VirtualSocket, SimClock>::open(host_cfg, host_sock, clock.clone())
    else {
        panic!("open host");
    };

    let mut cfg = ObserverConfig::new("Obs", "0.11.0", "c2-test", [7u8; 32]);
    cfg.engine = Engine::Test;
    let boxed_sock: Box<dyn DatagramSocket> = Box::new(client_sock);
    let boxed_clock: Box<dyn Clock> = Box::new(clock.clone());
    let Ok(client): std::io::Result<BoxedObserverClient> =
        ObserverClient::connect(host_addr, cfg, boxed_sock, boxed_clock)
    else {
        panic!("connect observer");
    };

    let Ok(mut base) = SyntheticBase::new() else {
        panic!("synthetic base");
    };
    host.session_mut()
        .set_ground(Box::new(base.terrain.clone()));
    let species_ids: Vec<String> = SYNTHETIC_SPECIES
        .iter()
        .map(|(s, _)| (*s).to_owned())
        .collect();
    let Ok(mut obs) = ObserverSession::with_client(client, &base.area.map, species_ids) else {
        panic!("observer session");
    };

    let mut acc_ms = 0.0f32;
    let mut empty_reload = None;
    let mut pending = HuntInput::default();
    let mut events = Vec::new();

    // Pump via run_tick_loop until observer enters lobby.
    for _ in 0..10 {
        run_tick_loop(
            &mut acc_ms,
            &mut base.hunt,
            &mut empty_reload,
            &mut pending,
            HuntInput::default(),
            0.1,
            |hunt, input| {
                clock.advance_ms(TICK_MS as u64);
                let _ = host.update();
                while host.poll_event().is_some() {}
                hunt.tick(&base.area, &[], input, TICK_MS as i32, &mut events);
                let _ = obs.step(hunt);
                host.flush();
            },
        );
        if *obs.state() == ObserverState::Lobby {
            break;
        }
    }
    assert_eq!(*obs.state(), ObserverState::Lobby);

    // Start hunt and spawn a puppet creature on the host.
    let _ = host.session_mut().start_hunt(&[], &[]);
    let _ = host.session_mut().spawn(
        7,
        Ref(0),
        0,
        CreatureEntry {
            flags: CreatureFlags(u8::from(Life::Alive) | CreatureFlags::GROUNDED),
            pos: Pos::from_units(64.0, 0.0, 96.0),
            heading: Heading::from_degrees(45.0),
            tilt_pitch: Tilt::default(),
            tilt_roll: Tilt::default(),
            clip: ClipTriple {
                clip: 1,
                time: 50,
                at: 0,
            },
            health: Frac8(100),
            ai: AiFlags::default(),
            ai_player: c2_multiplayer::hnet_proto::snapshot::NO_AI_PLAYER,
            scale: Scale::ONE,
        },
    );
    let _ = host.session_mut().set_world(WorldState {
        rain: Frac8(150),
        ..Default::default()
    });

    for _ in 0..15 {
        run_tick_loop(
            &mut acc_ms,
            &mut base.hunt,
            &mut empty_reload,
            &mut pending,
            HuntInput::default(),
            0.1,
            |hunt, input| {
                clock.advance_ms(TICK_MS as u64);
                let _ = host.update();
                while host.poll_event().is_some() {}
                hunt.tick(&base.area, &[], input, TICK_MS as i32, &mut events);
                let _ = obs.step(hunt);
                host.flush();
            },
        );
    }

    assert_eq!(*obs.state(), ObserverState::Hunting);
    assert_eq!(base.hunt.herd.chars.len(), 1);
    assert!(base.hunt.herd.chars[0].puppet);
    assert_eq!(base.hunt.herd.chars[0].ctype, 0);
    assert_eq!(base.hunt.herd.chars[0].health, 100);
    assert!(obs.world().is_some_and(|w| w.rain > 0.5));
}

#[cfg(feature = "multiplayer")]
#[test]
fn run_ticks_hunter_session_syncs_state_shots_and_trophies_over_virtual_net() {
    use c2_core::dino::PUPPET_UID;
    use c2_core::frame::{hunter_alpha, local};
    use c2_core::game::GameEvent;
    use c2_core::trace::Hit;
    use c2_multiplayer::hnet::authority::{KillReport, KillerShot, SpeciesRules, WeaponRules};
    use c2_multiplayer::hnet::clock::Clock;
    use c2_multiplayer::hnet::session::{Host, HostConfig, HostEvent, SessionData};
    use c2_multiplayer::hnet::socket::DatagramSocket;
    use c2_multiplayer::hnet_mods::ModSettings;
    use c2_multiplayer::hnet_proto::clip::ClipTriple;
    use c2_multiplayer::hnet_proto::msg::{
        CreatureFlags, CreatureLife, DropPoint, IdEntry, IdKind, IdTable, SoundMode, SpeciesClips,
        BASE_GAME_MOD,
    };
    use c2_multiplayer::hnet_proto::rules::DhSpecies;
    use c2_multiplayer::hnet_proto::snapshot::{AiFlags, CreatureEntry};
    use c2_multiplayer::hnet_proto::types::{
        ContentId, Engine, Frac8, Heading, Life, Pos, Ref, Scale, Tilt,
    };
    use c2_multiplayer::hunter::{BoxedHunterClient, HunterClient, HunterConfig, HunterState};
    use c2_multiplayer::sim::{SimClock, VirtualNet, VirtualSocket};
    use c2_multiplayer::synthetic::{SyntheticBase, SYNTHETIC_SPECIES};

    use crate::net::{HunterSession, ObserverSession};

    let clock = SimClock::new();
    let net = VirtualNet::new();
    let Ok(host_addr) = "127.0.0.1:29172".parse() else {
        panic!("valid host addr");
    };
    let Ok(client_addr) = "127.0.0.1:40003".parse() else {
        panic!("valid client addr");
    };
    let Ok(host_sock) = net.bind(host_addr) else {
        panic!("bind host");
    };
    let Ok(client_sock) = net.bind(client_addr) else {
        panic!("bind client");
    };

    let mut entries: Vec<IdEntry> = SYNTHETIC_SPECIES
        .iter()
        .map(|(name, clips)| {
            let Some(id) = ContentId::new(name) else {
                panic!("valid content id");
            };
            IdEntry {
                kind: IdKind::Species,
                mod_index: BASE_GAME_MOD,
                id,
                species: Some(SpeciesClips {
                    clips: vec![500; *clips],
                    sounds: SoundMode::Derived,
                }),
            }
        })
        .collect();
    let Some(map_id) = ContentId::new("dh:area1") else {
        panic!("valid map id");
    };
    entries.push(IdEntry {
        kind: IdKind::Map,
        mod_index: BASE_GAME_MOD,
        id: map_id,
        species: None,
    });
    let Some(weapon_id) = ContentId::new("dh:rifle") else {
        panic!("valid weapon id");
    };
    let w_ref = Ref(entries.len() as u16);
    entries.push(IdEntry {
        kind: IdKind::Weapon,
        mod_index: BASE_GAME_MOD,
        id: weapon_id,
        species: None,
    });

    let data = SessionData {
        game_id: "c2-test".to_owned(),
        base_hash: [7u8; 32],
        engine: Engine::Test,
        engine_version: "0.11.0".to_owned(),
        mod_settings: ModSettings::default(),
        mods: Vec::new(),
    };
    let mut host_cfg = HostConfig::new("TestHost", "Host", data, IdTable { entries });
    host_cfg.weapons.insert(w_ref, WeaponRules::new(500, 1));
    host_cfg.species.insert(
        Ref(1),
        SpeciesRules {
            bounds: None,
            model: None,
            score: Some(DhSpecies {
                id: "dh:velociraptor",
                base_score: 50.0,
                weight_base: 0.5,
                length_base: 2.0,
                scale0: 1.0,
                scale_a: 0.3,
                hunted: true,
            }),
        },
    );
    let Ok(mut host) = Host::<VirtualSocket, SimClock>::open(host_cfg, host_sock, clock.clone())
    else {
        panic!("open host");
    };

    let mut cfg = HunterConfig::new("Hunter", "0.11.0", "c2-test", [7u8; 32]);
    cfg.engine = Engine::Test;
    let boxed_sock: Box<dyn DatagramSocket> = Box::new(client_sock);
    let boxed_clock: Box<dyn Clock> = Box::new(clock.clone());
    let Ok(client): std::io::Result<BoxedHunterClient> =
        HunterClient::connect(host_addr, cfg, boxed_sock, boxed_clock)
    else {
        panic!("connect hunter");
    };

    let Ok(mut base) = SyntheticBase::new() else {
        panic!("synthetic base");
    };
    host.session_mut()
        .set_ground(Box::new(base.terrain.clone()));
    let species_ids: Vec<String> = SYNTHETIC_SPECIES
        .iter()
        .map(|(s, _)| (*s).to_owned())
        .collect();
    let Ok(hunter_sess) =
        HunterSession::with_client(client, &base.area.map, species_ids, vec![w_ref], Vec::new())
    else {
        panic!("hunter session");
    };
    let mut session = ObserverSession::from_hunter(hunter_sess);

    let mut acc_ms = 0.0f32;
    let mut empty_reload = None;
    let mut pending = HuntInput::default();
    let mut events = Vec::new();

    for _ in 0..10 {
        run_tick_loop(
            &mut acc_ms,
            &mut base.hunt,
            &mut empty_reload,
            &mut pending,
            HuntInput::default(),
            0.1,
            |hunt, input| {
                clock.advance_ms(TICK_MS as u64);
                let _ = host.update();
                while host.poll_event().is_some() {}
                let seen = events.len();
                hunt.tick(&base.area, &[], input, TICK_MS as i32, &mut events);
                let _ = session.step_events(hunt, &events[seen..]);
                host.flush();
            },
        );
        if session
            .hunter()
            .is_some_and(|h| *h.state() == HunterState::Lobby)
        {
            break;
        }
    }
    assert_eq!(
        session.hunter().map(|h| h.state()),
        Some(&HunterState::Lobby)
    );

    if let Some(h) = session.hunter_mut() {
        let _ = h.client_mut().set_loadout(&[w_ref], &[]);
    }
    for _ in 0..5 {
        clock.advance_ms(TICK_MS as u64);
        let _ = host.update();
        while host.poll_event().is_some() {}
        let _ = session.step_events(&mut base.hunt, &[]);
        host.flush();
    }
    let Some(player_id) = session.hunter().and_then(|h| h.client().player()) else {
        panic!("expected player id");
    };
    let (lx, lz) = local(10240.0, -10240.0);
    let ground_y = base.area.land_height_m(lx, lz);
    base.hunt.player.x = lx;
    base.hunt.player.y = ground_y;
    base.hunt.player.z = lz;
    base.hunt.player.alpha = hunter_alpha(0.0);
    base.hunt.player.beta = 0.0;

    let drop = DropPoint {
        player: player_id,
        pos: Pos::from_units(10240.0, f64::from(ground_y), -10240.0),
        heading: Heading::from_degrees(0.0),
    };
    let (cx, cz) = local(10240.0, -10260.0);
    let creature_y = base.area.land_height_m(cx, cz);
    let _ = host.session_mut().start_hunt(&[drop], &[]);
    let _ = host.session_mut().spawn(
        42,
        Ref(1),
        0,
        CreatureEntry {
            flags: CreatureFlags(CreatureFlags::GROUNDED).with_life(CreatureLife::Alive),
            pos: Pos::from_units(10240.0, f64::from(creature_y), -10260.0),
            heading: Heading::from_degrees(0.0),
            tilt_pitch: Tilt::default(),
            tilt_roll: Tilt::default(),
            clip: ClipTriple {
                clip: 1,
                time: 0,
                at: 0,
            },
            health: Frac8(100),
            ai: AiFlags::default(),
            ai_player: c2_multiplayer::hnet_proto::snapshot::NO_AI_PLAYER,
            scale: Scale::ONE,
        },
    );

    for _ in 0..15 {
        run_tick_loop(
            &mut acc_ms,
            &mut base.hunt,
            &mut empty_reload,
            &mut pending,
            HuntInput::default(),
            0.1,
            |hunt, input| {
                clock.advance_ms(TICK_MS as u64);
                let _ = host.update();
                while host.poll_event().is_some() {}
                let seen = events.len();
                hunt.tick(&base.area, &[], input, TICK_MS as i32, &mut events);
                let _ = session.step_events(hunt, &events[seen..]);
                host.flush();
            },
        );
    }

    assert_eq!(
        session.hunter().map(|h| h.state()),
        Some(&HunterState::Hunting)
    );
    assert_eq!(
        session.hunter().map(|h| h.client().life()),
        Some(Life::Alive)
    );

    let puppet_idx = base
        .hunt
        .herd
        .chars
        .iter()
        .position(|c| c.puppet && (c.uid() & !PUPPET_UID) == 42)
        .expect("puppet 42");
    let shot_events = vec![
        GameEvent::WeaponSound {
            weapon: 0,
            sound: c2_core::game::weapon_anim::FIRE,
        },
        GameEvent::Impact {
            hit: Hit::Character {
                index: puppet_idx,
                mortal: true,
            },
            pos: [cx, base.hunt.player.y + base.hunt.player.head_y, cz],
        },
        GameEvent::PuppetHit {
            uid: base.hunt.herd.uid_of(puppet_idx),
            weapon: 0,
            damage: 100.0,
            mortal: true,
            dart: false,
        },
    ];
    let _ = session.step_events(&mut base.hunt, &shot_events);

    let mut accepted_shot_id = None;
    for _ in 0..20 {
        clock.advance_ms(TICK_MS as u64);
        let _ = host.update();
        while let Some(ev) = host.poll_event() {
            if let HostEvent::Shot { player, seen, hits } = ev {
                if player == player_id && !hits.is_empty() {
                    accepted_shot_id = Some(seen.shot);
                }
            }
        }
        let _ = session.step_events(&mut base.hunt, &[]);
        host.flush();
        if accepted_shot_id.is_some() {
            break;
        }
    }
    let shot_id = accepted_shot_id.expect("host accepted hunter shot");

    let kill_time = host.session().session_time();
    let _ = host.session_mut().kill(KillReport {
        creature: 42,
        species: Ref(1),
        scale: Scale::ONE,
        at: Pos::from_units(10240.0, f64::from(creature_y), -10260.0),
        time: kill_time,
        killer: Some(KillerShot {
            player: player_id,
            shot: shot_id,
        }),
    });

    if let Some(h) = session.hunter_mut() {
        let _ = h.client_mut().evacuate([lx, ground_y, lz]);
    }
    for _ in 0..10 {
        clock.advance_ms(TICK_MS as u64);
        let _ = host.update();
        while host.poll_event().is_some() {}
        let _ = session.step_events(&mut base.hunt, &[]);
        host.flush();
    }
    if let Some(h) = session.hunter_mut() {
        let _ = h.client_mut().complete_evacuation([lx, ground_y, lz]);
    }
    for _ in 0..20 {
        clock.advance_ms(TICK_MS as u64);
        let _ = host.update();
        while host.poll_event().is_some() {}
        let _ = session.step_events(&mut base.hunt, &[]);
        host.flush();
        if base.hunt.successes >= 1 {
            break;
        }
    }
    assert!(base.hunt.successes >= 1);
    assert!(base.hunt.room.score > 0);
}

#[cfg(feature = "multiplayer")]
#[test]
fn run_ticks_host_session_syncs_herd_and_remote_hunter() {
    use c2_core::dino::{Character, Herd};
    use c2_core::frame::local;
    use c2_multiplayer::hnet::authority::WeaponRules;
    use c2_multiplayer::hnet::clock::Clock;
    use c2_multiplayer::hnet::socket::DatagramSocket;
    use c2_multiplayer::hnet_proto::msg::{
        IdEntry, IdKind, IdTable, SoundMode, SpeciesClips, BASE_GAME_MOD,
    };
    use c2_multiplayer::hnet_proto::types::{ContentId, Engine, Ref};
    use c2_multiplayer::host::{BoxedHostAdapter, HostAdapter, HostAdapterConfig};
    use c2_multiplayer::hunter::{HunterClient, HunterConfig, HunterState};
    use c2_multiplayer::sim::{SimClock, VirtualNet};
    use c2_multiplayer::synthetic::{SyntheticBase, SYNTHETIC_SPECIES};

    use crate::net::{HostSession, ObserverSession};

    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr: std::net::SocketAddr = "127.0.0.1:29173".parse().expect("valid host addr");
    let client_addr: std::net::SocketAddr = "127.0.0.1:40004".parse().expect("valid client addr");
    let host_sock = net.bind(host_addr).expect("bind host");
    let client_sock = net.bind(client_addr).expect("bind client");

    let mut entries: Vec<IdEntry> = SYNTHETIC_SPECIES
        .iter()
        .map(|(name, clips)| IdEntry {
            kind: IdKind::Species,
            mod_index: BASE_GAME_MOD,
            id: ContentId::new(name).expect("valid content id"),
            species: Some(SpeciesClips {
                clips: vec![500; *clips],
                sounds: SoundMode::Derived,
            }),
        })
        .collect();
    entries.push(IdEntry {
        kind: IdKind::Map,
        mod_index: BASE_GAME_MOD,
        id: ContentId::new("c2:area1").expect("valid map id"),
        species: None,
    });
    let w_ref = Ref(entries.len() as u16);
    entries.push(IdEntry {
        kind: IdKind::Weapon,
        mod_index: BASE_GAME_MOD,
        id: ContentId::new("c2:rifle").expect("valid weapon id"),
        species: None,
    });

    let mut base = SyntheticBase::new().expect("synthetic base");
    let mut cfg = HostAdapterConfig::classic(
        "PcHostTest",
        "Host",
        "0.11.0",
        [5u8; 32],
        IdTable { entries },
    );
    cfg.weapon_rules.insert(w_ref, WeaponRules::new(500, 1));
    let boxed_host_sock: Box<dyn DatagramSocket> = Box::new(host_sock);
    let boxed_host_clock: Box<dyn Clock> = Box::new(clock.clone());
    let adapter: BoxedHostAdapter =
        HostAdapter::open(cfg, boxed_host_sock, boxed_host_clock).expect("open host adapter");

    let species_ids: Vec<String> = SYNTHETIC_SPECIES
        .iter()
        .map(|(s, _)| (*s).to_owned())
        .collect();
    let host_sess = HostSession::with_adapter(
        adapter,
        &base.area.map,
        species_ids.clone(),
        vec![w_ref],
        vec![Ref(0)],
    )
    .expect("host session");
    let mut session = ObserverSession::from_host(host_sess);

    let mut client_cfg = HunterConfig::new("RemoteBot", "0.11.0", "c2", [5u8; 32]);
    client_cfg.engine = Engine::Classic;
    let mut client =
        HunterClient::connect(host_addr, client_cfg, client_sock, clock.clone()).expect("connect");
    let mut client_herd = Herd::default();
    let species_refs: Vec<&str> = species_ids.iter().map(String::as_str).collect();

    let mut acc_ms = 0.0f32;
    let mut empty_reload = None;
    let mut pending = HuntInput::default();
    let hin = HuntInput::default();

    for _ in 0..40 {
        clock.advance_ms(TICK_MS as u64);
        run_tick_loop(
            &mut acc_ms,
            &mut base.hunt,
            &mut empty_reload,
            &mut pending,
            hin,
            TICK_MS as f32 / 1000.0,
            |hunt, _| {
                let _ = session.step_events_with_area(hunt, &base.area, &[]);
            },
        );
        client
            .step(&mut client_herd, &base.terrain, &species_refs)
            .expect("client step");
        if *client.state() == HunterState::Lobby {
            break;
        }
    }
    assert_eq!(*client.state(), HunterState::Lobby);

    let (lx, lz) = local(512.0 * 256.0, 512.0 * 256.0);
    let y = c2_multiplayer::hnet_proto::ground::Ground::ground(
        &base.terrain,
        512.0 * 256.0,
        512.0 * 256.0,
    );
    base.hunt.herd.chars.push(Character {
        ctype: 1,
        pos: [lx, y, lz],
        health: 100,
        scale: 1.0,
        ..Default::default()
    });

    let planned = c2_multiplayer::hnet_proto::msg::DropPoint {
        player: c2_multiplayer::host::HOST_PLAYER_ID,
        pos: c2_multiplayer::hnet_proto::types::Pos::from_units(300.0, 0.0, 400.0),
        heading: c2_multiplayer::hnet_proto::types::Heading::from_degrees(90.0),
    };
    let mut lobby = session.launch_info().settings.expect("lobby");
    lobby.flags.0 |= c2_multiplayer::hnet_proto::msg::LobbyFlags::SUPPLIES;
    session
        .host_mut()
        .expect("host session")
        .set_lobby(lobby)
        .expect("supplies on");
    session
        .host_mut()
        .expect("host session")
        .start_hunt(std::slice::from_ref(&planned), &[])
        .expect("start hunt");
    // The host launches at the drop point its authority was given.
    assert_eq!(session.launch_info().drops, vec![planned]);

    for _ in 0..40 {
        clock.advance_ms(TICK_MS as u64);
        run_tick_loop(
            &mut acc_ms,
            &mut base.hunt,
            &mut empty_reload,
            &mut pending,
            hin,
            TICK_MS as f32 / 1000.0,
            |hunt, _| {
                let _ = session.step_events_with_area(hunt, &base.area, &[]);
            },
        );
        client
            .step(&mut client_herd, &base.terrain, &species_refs)
            .expect("client step");
    }

    assert_eq!(*client.state(), HunterState::Hunting);
    assert!(
        client_herd.chars.iter().any(|c| c.puppet && c.ctype == 1),
        "client should receive synced creature puppet from HostSession"
    );

    client.arrive([lx, y, lz]).expect("arrive");
    client.sync_local_from_hunt(&base.hunt, &[w_ref]);
    for _ in 0..10 {
        clock.advance_ms(TICK_MS as u64);
        run_tick_loop(
            &mut acc_ms,
            &mut base.hunt,
            &mut empty_reload,
            &mut pending,
            hin,
            TICK_MS as f32 / 1000.0,
            |hunt, _| {
                let _ = session.step_events_with_area(hunt, &base.area, &[]);
            },
        );
        client
            .step(&mut client_herd, &base.terrain, &species_refs)
            .expect("client step");
    }

    let remote = session
        .host()
        .expect("host session")
        .remote_hunters()
        .to_vec();
    assert_eq!(remote.len(), 1);
    assert_eq!(
        remote[0].life,
        c2_multiplayer::hnet_proto::types::Life::Alive,
        "a client that has arrived must be a living target on the host"
    );
    assert!(
        (remote[0].pos[0] - base.hunt.player.x).abs() < 64.0
            && (remote[0].pos[2] - base.hunt.player.z).abs() < 64.0,
        "remote hunter position {:?} should match the client's hunter",
        remote[0].pos
    );

    // The client extracts: the host's session reports it for the kill feed,
    // lists both players on the scoreboard, and the end of the hunt brings results.
    session.drain_session_events();
    client
        .evacuate([lx, y, lz])
        .expect("the hunter starts its evacuation");
    for _ in 0..6 {
        clock.advance_ms(TICK_MS as u64);
        let _ = session.step_events_with_area(&mut base.hunt, &base.area, &[]);
        client
            .step(&mut client_herd, &base.terrain, &species_refs)
            .expect("client step");
    }
    let events = session.drain_session_events();
    let names = c2_multiplayer::feed::Names {
        local: session.local_player(),
        player: &|p| session.player_label(p),
        species: &|_| "creature".to_owned(),
    };
    let mut feed = c2_multiplayer::feed::KillFeed::default();
    for e in &events {
        feed.ingest(e, &names);
    }
    assert!(
        feed.lines()
            .iter()
            .any(|l| l.text == "RemoteBot is evacuating"),
        "feed: {:?}",
        feed.lines()
    );
    assert_eq!(session.scoreboard().len(), 2);

    // A call another hunter makes is heard where it was made.
    session.drain_events();
    client
        .send_call(Ref(0), 1, [lx, y, lz])
        .expect("the client calls");
    for _ in 0..6 {
        clock.advance_ms(TICK_MS as u64);
        let _ = session.step_events_with_area(&mut base.hunt, &base.area, &[]);
        client
            .step(&mut client_herd, &base.terrain, &species_refs)
            .expect("client step");
    }
    assert!(
        session.drain_events().iter().any(|e| matches!(
            e,
            c2_core::game::GameEvent::Call {
                call: 10,
                variant: 1,
                pos: Some(_)
            }
        )),
        "the call is heard"
    );

    // Lightning the host's scripts strike reaches the client.
    session.share_lightning(1000.0, 2000.0);
    let mut strikes = 0;
    for _ in 0..6 {
        clock.advance_ms(TICK_MS as u64);
        let _ = session.step_events_with_area(&mut base.hunt, &base.area, &[]);
        strikes += client
            .step(&mut client_herd, &base.terrain, &species_refs)
            .expect("client step")
            .lightning
            .len();
    }
    assert_eq!(strikes, 1, "the client sees the host's strike");

    // Supply drops: the client's call reaches the host's feed; the host's own
    // bag is collected by standing at it.
    let (bx, bz) = (base.hunt.player.x, base.hunt.player.z);
    let bag = [bx, base.hunt.player.y, bz];
    session.request_supply(bag).expect("host supply drop");
    assert!(session.request_supply(bag).is_err(), "one bag at a time");
    assert!(
        !session.pick_up_bag([bx + 40.0 * 256.0, 0.0, bz]),
        "too far"
    );
    assert!(session.pick_up_bag(bag), "standing at the bag takes it");
    assert!(session.own_bag().is_none());
    session.end_hunt_for_all().expect("end the hunt");
    let _ = session.step_events_with_area(&mut base.hunt, &base.area, &[]);
    assert!(session
        .drain_session_events()
        .iter()
        .any(|e| matches!(e, c2_multiplayer::feed::SessionEvent::HuntEnd(_))));
}

#[cfg(feature = "multiplayer")]
#[test]
fn a_session_restart_reapplies_the_drop_point_and_shields_the_hunter() {
    let area = minimal_area();
    let mut hunt = minimal_hunt(&area);
    let landing = (hunt.player.x, hunt.player.z);
    let drop = ([1234.0, 77.0, 4321.0], 1.25);
    super::update::respawn_at_drop_point(&mut hunt, Some(drop));
    assert_eq!(
        (
            hunt.player.x,
            hunt.player.y,
            hunt.player.z,
            hunt.player.alpha
        ),
        (drop.0[0], drop.0[1], drop.0[2], drop.1)
    );
    assert!(hunt.opts.session && hunt.shielded());

    // Without a drop point the seeded landing stays.
    let mut other = minimal_hunt(&area);
    super::update::respawn_at_drop_point(&mut other, None);
    assert_eq!((other.player.x, other.player.z), landing);
    assert!(other.shielded());
}
