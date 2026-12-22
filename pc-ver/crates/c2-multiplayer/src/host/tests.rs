//! Host adapter tests over the virtual network.

use super::*;
use crate::hunter::{HunterClient, HunterConfig, HunterState};
use crate::sim::{SimClock, VirtualNet, VirtualSocket};
use crate::synthetic::{SyntheticBase, SYNTHETIC_SPECIES};
use c2_core::dino::Character;
use c2_core::frame::local;
use c2_formats::dhc::{Dhc, Island, MapGroup};
use c2_formats::world::{Area as WorldArea, Marker, World};
use hnet::authority::KillError;
use hnet_proto::msg::{IdEntry, SoundMode, SpeciesClips, BASE_GAME_MOD};
use hnet_proto::types::ContentId;

pub(crate) fn test_id_table(
    species_ids: &[(&str, usize)],
    map_ids: &[&str],
    weapon_ids: &[&str],
) -> IdTable {
    let mut entries = Vec::new();
    for (name, clips) in species_ids {
        entries.push(IdEntry {
            kind: IdKind::Species,
            mod_index: BASE_GAME_MOD,
            id: ContentId::new(name).expect("valid species id"),
            species: Some(SpeciesClips {
                clips: vec![500; *clips],
                sounds: SoundMode::Derived,
            }),
        });
    }
    for name in map_ids {
        entries.push(IdEntry {
            kind: IdKind::Map,
            mod_index: BASE_GAME_MOD,
            id: ContentId::new(name).expect("valid map id"),
            species: None,
        });
    }
    for name in weapon_ids {
        entries.push(IdEntry {
            kind: IdKind::Weapon,
            mod_index: BASE_GAME_MOD,
            id: ContentId::new(name).expect("valid weapon id"),
            species: None,
        });
    }
    IdTable { entries }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn connect_virtual_hunter(
    net: &VirtualNet,
    clock: &SimClock,
    host_addr: SocketAddr,
    client_addr: SocketAddr,
    name: &str,
    engine: Engine,
    game_id: &str,
    base_hash: [u8; 32],
) -> HunterClient<VirtualSocket, SimClock> {
    let sock = net.bind(client_addr).expect("bind client");
    let mut cfg = HunterConfig::new(name, "0.11.0", game_id, base_hash);
    cfg.engine = engine;
    HunterClient::connect(host_addr, cfg, sock, clock.clone()).expect("connect hunter")
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn pump_host_and_clients(
    host: &mut HostAdapter<VirtualSocket, SimClock>,
    clients: &mut [(
        &mut HunterClient<VirtualSocket, SimClock>,
        &mut c2_core::dino::Herd,
    )],
    hunt: &mut Hunt,
    area: &Area,
    terrain: &dyn Ground,
    species_ids: &[&str],
    weapon_refs: &[Ref],
    clock: &SimClock,
    steps: usize,
) -> Vec<HostStepOutput> {
    let mut outputs = Vec::new();
    for _ in 0..steps {
        clock.advance_ms(16);
        outputs.push(
            host.step(hunt, area, &[], species_ids, weapon_refs, &[])
                .expect("host step"),
        );
        for (client, herd) in clients.iter_mut() {
            client
                .step(herd, terrain, species_ids)
                .expect("client step");
        }
    }
    outputs
}

#[test]
fn classic_c2_host_accepts_classic_hunter_and_syncs_herd() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr: SocketAddr = "127.0.0.1:29200".parse().expect("addr");
    let client_addr: SocketAddr = "127.0.0.1:40100".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");

    let mut base = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);

    let mut cfg = HostAdapterConfig::classic("ClassicHunt", "Host", "0.11.0", [1u8; 32], ids);
    cfg.weapon_rules.insert(w_ref, WeaponRules::new(500, 1));
    assert_eq!(cfg.base.engine(), Engine::Classic);
    assert_eq!(cfg.base.rule(), Rule::P);

    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));
    host.set_loadout(&[w_ref], &[]).expect("host loadout");

    let mut client = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        client_addr,
        "ClassicBot",
        Engine::Classic,
        "c2",
        [1u8; 32],
    );
    let mut client_herd = c2_core::dino::Herd::default();
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();

    // Pump until client reaches lobby.
    for _ in 0..30 {
        clock.advance_ms(16);
        host.step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
        client
            .step(&mut client_herd, &base.terrain, &species_ids)
            .expect("client step");
        if *client.state() == HunterState::Lobby {
            break;
        }
    }
    assert_eq!(*client.state(), HunterState::Lobby);

    // Spawn a local creature on the host herd and start the hunt.
    let (lx, lz) = local(512.0 * 256.0, 512.0 * 256.0);
    let y = base.terrain.ground(512.0 * 256.0, 512.0 * 256.0);
    base.hunt.herd.chars.push(Character {
        ctype: 1,
        pos: [lx, y, lz],
        health: 100,
        scale: 1.0,
        ..Default::default()
    });

    host.start_hunt(&[], &[]).expect("start hunt");

    pump_host_and_clients(
        &mut host,
        &mut [(&mut client, &mut client_herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        40,
    );

    assert_eq!(*client.state(), HunterState::Hunting);
    assert!(
        client_herd.chars.iter().any(|c| c.puppet && c.ctype == 1),
        "client should receive synced creature puppet from Classic host"
    );
}

#[test]
fn host_creature_sounds_and_lightning_reach_the_client() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr: SocketAddr = "127.0.0.1:29230".parse().expect("addr");
    let client_addr: SocketAddr = "127.0.0.1:40130".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");
    let mut base = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);
    let mut cfg = HostAdapterConfig::classic("Fx", "Host", "0.11.0", [1u8; 32], ids);
    cfg.weapon_rules.insert(w_ref, WeaponRules::new(500, 1));
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));
    host.set_loadout(&[w_ref], &[]).expect("loadout");
    let mut client = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        client_addr,
        "FxBot",
        Engine::Classic,
        "c2",
        [1u8; 32],
    );
    let mut client_herd = c2_core::dino::Herd::default();
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();
    for _ in 0..30 {
        clock.advance_ms(16);
        host.step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
        client
            .step(&mut client_herd, &base.terrain, &species_ids)
            .expect("client step");
    }
    let (lx, lz) = local(512.0 * 256.0, 512.0 * 256.0);
    let y = base.terrain.ground(512.0 * 256.0, 512.0 * 256.0);
    base.hunt.herd.chars.push(Character {
        ctype: 1,
        pos: [lx, y, lz],
        health: 100,
        scale: 1.0,
        ..Default::default()
    });
    host.start_hunt(&[], &[]).expect("start hunt");
    let sound = GameEvent::Dino(c2_core::dino::DinoEvent::Sound {
        index: 0,
        sound: 2,
        pos: [lx, y, lz],
    });
    let mut events = Vec::new();
    let (sx, sz) = crate::world_fx::shared_xz([lx + 100.0, y, lz]);
    let (mut sounds, mut strikes) = (Vec::new(), Vec::new());
    for i in 0..60 {
        clock.advance_ms(16);
        if i == 20 {
            events.push(sound.clone());
        }
        if i == 40 {
            host.send_lightning(sx, sz, 0.8).expect("lightning");
        }
        host.step(
            &mut base.hunt,
            &base.area,
            &events,
            &species_ids,
            &[w_ref],
            &[],
        )
        .expect("host step");
        events.clear();
        let out = client
            .step(&mut client_herd, &base.terrain, &species_ids)
            .expect("client step");
        sounds.extend(out.creature_sounds);
        strikes.extend(out.lightning);
    }
    assert_eq!(sounds.len(), 1, "the host's creature sound arrives once");
    assert_eq!(sounds[0].sound, 2);
    assert_eq!(strikes.len(), 1);
    let evs = crate::world_fx::puppet_sound_events(&sounds, &client_herd);
    assert_eq!(evs.len(), 1, "the puppet of the sounding creature exists");
    let (pos, d) = crate::world_fx::strike_for(&strikes[0], [lx, y, lz]);
    assert!((d - 100.0).abs() < 1.0, "{pos:?} {d}");
}

/// A hunter and a host that never pick a loadout get the lobby's weapons by default. Without it the
/// authority refuses every shot as gross and kicks the hunter ("invalid hits") after ten.
#[test]
fn players_without_a_picked_loadout_get_the_lobby_weapons() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr: SocketAddr = "127.0.0.1:29203".parse().expect("addr");
    let client_addr: SocketAddr = "127.0.0.1:40103".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");

    let mut base = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["dh:area1"], &["dh:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);
    let mut cfg = HostAdapterConfig::dinohunter_apk("Loadout", "Host", "0.11.0", [2u8; 32], ids);
    cfg.weapon_rules.insert(w_ref, WeaponRules::new(500, 1));
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));
    let mut client = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        client_addr,
        "NoLoadout",
        Engine::Hd,
        "dinohunter-apk",
        [2u8; 32],
    );
    let mut client_herd = c2_core::dino::Herd::default();
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();
    for _ in 0..40 {
        clock.advance_ms(16);
        host.step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
        client
            .step(&mut client_herd, &base.terrain, &species_ids)
            .expect("client step");
    }
    assert_eq!(*client.state(), HunterState::Lobby);

    host.start_hunt(&[], &[]).expect("start hunt");
    let player = client.player().expect("player");
    let weapons_of = |host: &HostAdapter<_, _>, id: u8| {
        host.session()
            .roster()
            .into_iter()
            .find(|p| p.player == id)
            .map(|p| p.weapons)
    };
    assert_eq!(
        weapons_of(&host, player),
        Some(vec![w_ref]),
        "the hunter's default loadout reaches the host"
    );
    assert_eq!(
        weapons_of(&host, 0),
        Some(vec![w_ref]),
        "the host player's default loadout"
    );
}

#[test]
fn dinohunter_apk_host_populates_dh_rules_and_awards_kills() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr: SocketAddr = "127.0.0.1:29201".parse().expect("addr");
    let client_addr: SocketAddr = "127.0.0.1:40101".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");

    let mut base = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["dh:area1"], &["dh:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);

    let mut cfg = HostAdapterConfig::dinohunter_apk("DhHunt", "Host", "0.11.0", [2u8; 32], ids);
    cfg.weapon_rules.insert(w_ref, WeaponRules::new(500, 1));
    assert_eq!(cfg.base.engine(), Engine::Hd);
    assert_eq!(cfg.base.rule(), Rule::M);
    // DhSpecies score rules should be auto-populated for dh:velociraptor (Ref(1)).
    assert!(
        cfg.species_rules
            .get(&Ref(1))
            .and_then(|r| r.score)
            .is_some_and(|s| s.hunted && s.base_score > 0.0),
        "dinohunter-apk host should auto-populate DhSpecies score rules"
    );

    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));

    let mut client = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        client_addr,
        "DhBot",
        Engine::Hd,
        "dinohunter-apk",
        [2u8; 32],
    );
    let mut client_herd = c2_core::dino::Herd::default();
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();

    for _ in 0..30 {
        clock.advance_ms(16);
        host.step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
        client
            .step(&mut client_herd, &base.terrain, &species_ids)
            .expect("client step");
        if *client.state() == HunterState::Lobby {
            break;
        }
    }
    assert_eq!(*client.state(), HunterState::Lobby);

    // Set client loadout in lobby before starting hunt.
    client.set_loadout(&[w_ref], &[]).expect("client loadout");
    for _ in 0..10 {
        clock.advance_ms(16);
        host.step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
        client
            .step(&mut client_herd, &base.terrain, &species_ids)
            .expect("client step");
    }

    let (lx, lz) = local(512.0 * 256.0, 512.0 * 256.0);
    let y = base.terrain.ground(512.0 * 256.0, 512.0 * 256.0);
    base.hunt.herd.chars.push(Character {
        ctype: 1,
        pos: [lx, y, lz],
        health: 100,
        scale: 1.0,
        ..Default::default()
    });

    host.start_hunt(&[], &[]).expect("start hunt");
    pump_host_and_clients(
        &mut host,
        &mut [(&mut client, &mut client_herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        30,
    );
    assert_eq!(*client.state(), HunterState::Hunting);

    // Client arrives and fires a shot hitting creature 1.
    let (px, py, pz, palpha, pbeta) = {
        let p = &base.hunt.player;
        (p.x, p.y + p.head_y, p.z, p.alpha, p.beta)
    };
    let ps = shared([px, py, pz]);
    client.arrive([px, base.hunt.player.y, pz]).expect("arrive");
    client.sync_local_from_hunt(&base.hunt, &[w_ref]);
    pump_host_and_clients(
        &mut host,
        &mut [(&mut client, &mut client_herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        10,
    );
    let shot_id = client
        .send_shot(
            w_ref,
            Ammo::Regular,
            [px, py, pz],
            palpha,
            pbeta,
            vec![Impact {
                target: ImpactTarget::Creature {
                    creature: 1,
                    zone: Zone::Mortal,
                },
                point: Pos::from_units(ps[0], ps[1], ps[2]),
            }],
        )
        .expect("send shot");

    let outputs = pump_host_and_clients(
        &mut host,
        &mut [(&mut client, &mut client_herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        10,
    );
    let (_, seen, hits) = outputs
        .iter()
        .flat_map(|o| o.shots.iter())
        .find(|(p, _, _)| *p == client.player().expect("player"))
        .expect("host should accept client shot");
    assert!(!hits.is_empty(), "shot should have accepted creature hit");
    assert_eq!(seen.shot, shot_id);

    // Report kill using the accepted shot and verify DhSpecies score is awarded.
    let kill_res = host.report_kill(KillReport {
        creature: 1,
        species: Ref(1),
        scale: Scale::ONE,
        at: Pos::from_units(512.0 * 256.0, f64::from(y), 512.0 * 256.0),
        time: host.session().session_time(),
        killer: Some(hnet::authority::KillerShot {
            player: client.player().expect("player"),
            shot: shot_id,
        }),
    });
    match kill_res {
        Ok(k) => assert!(
            k.score > 0,
            "dinohunter-apk kill should award DhSpecies score"
        ),
        Err(e) => panic!("expected kill to succeed, got {e:?}"),
    }
    // Verify KillError is imported cleanly.
    let _ = std::any::type_name::<KillError>();
}

#[test]
fn drop_plan_shuffles_markers_per_seed_without_sharing() {
    let base = SyntheticBase::new().expect("synthetic base");
    let marker = |n: u32| Marker {
        id: format!("m{n}"),
        at: [100.0 + 40.0 * n as f32, 200.0 + 25.0 * n as f32],
    };
    let mut world = World {
        areas: vec![WorldArea {
            map: "area1".to_owned(),
            spawns: (0..6).map(marker).collect(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let plan = |w: &World, seed: u64| {
        drop_plan_from_world(
            w,
            "area1",
            None,
            &base.terrain,
            &[0, 1, 2],
            ([0.0; 3], 0.0),
            seed,
        )
    };
    let mut firsts = std::collections::HashSet::new();
    for seed in 0..16 {
        let p = plan(&world, seed);
        assert_eq!(p.drops.len(), 3);
        assert_ne!(p.drops[0].pos, p.drops[1].pos);
        assert_ne!(p.drops[0].pos, p.drops[2].pos);
        assert_ne!(p.drops[1].pos, p.drops[2].pos);
        assert_eq!(p, plan(&world, seed), "same seed, same plan");
        firsts.insert(format!("{:?}", p.drops[0].pos));
    }
    assert!(firsts.len() > 1, "starts vary across seeds");

    world.areas[0].fixed_start = Some("m3".to_owned());
    let a = plan(&world, 1);
    assert_eq!(a, plan(&world, 2), "a fixed start ignores the seed");
    assert_eq!(a.drops[0].pos, a.drops[1].pos);
}

#[test]
fn world_txt_drop_points_and_extractions_with_fallback() {
    let base = SyntheticBase::new().expect("synthetic base");
    let world = World {
        areas: vec![
            WorldArea {
                map: "area1".to_owned(),
                spawns: vec![
                    Marker {
                        id: "beach".to_owned(),
                        at: [100.0, 200.0],
                    },
                    Marker {
                        id: "ridge".to_owned(),
                        at: [300.0, 400.0],
                    },
                ],
                extractions: vec![Marker {
                    id: "pad".to_owned(),
                    at: [600.0, 600.0],
                }],
                fixed_start: None,
                fixed_exit: true,
                ..Default::default()
            },
            WorldArea {
                map: "area2".to_owned(),
                spawns: vec![
                    Marker {
                        id: "beach".to_owned(),
                        at: [120.0, 220.0],
                    },
                    Marker {
                        id: "camp".to_owned(),
                        at: [320.0, 420.0],
                    },
                ],
                fixed_start: Some("camp".to_owned()),
                fixed_exit: false,
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Round-robin spawns + fixed_exit extraction check for area1.
    let plan1 = drop_plan_from_world(
        &world,
        "AREA1",
        None,
        &base.terrain,
        &[0, 1, 2],
        ([0.0, 0.0, 0.0], 0.0),
        0,
    );
    assert_eq!(plan1.drops.len(), 3);
    assert_ne!(plan1.drops[0].pos, plan1.drops[1].pos);
    assert_eq!(plan1.drops[0].pos, plan1.drops[2].pos);
    assert!(plan1.fixed_exit);
    assert!(plan1.can_extract_at([600.0 * 256.0, 0.0, 600.0 * 256.0], 256.0));
    assert!(!plan1.can_extract_at([100.0 * 256.0, 0.0, 100.0 * 256.0], 256.0));

    // fixed_start = "camp" forces all players onto camp marker.
    let plan2 = drop_plan_from_world(
        &world,
        "area2",
        None,
        &base.terrain,
        &[0, 1],
        ([0.0, 0.0, 0.0], 90.0),
        0,
    );
    assert_eq!(plan2.drops[0].pos, plan2.drops[1].pos);
    let camp_s = shared([320.0 * 256.0, 0.0, 420.0 * 256.0]);
    assert!((f64::from(plan2.drops[0].pos.to_units()[0]) - camp_s[0]).abs() < 1.0);
    assert!(!plan2.fixed_exit);
    assert!(plan2.can_extract_at([100.0 * 256.0, 0.0, 100.0 * 256.0], 256.0));

    // Fallback when map is not in _WORLD.TXT.
    let plan_fb = drop_plan_from_world(
        &world,
        "area_missing",
        None,
        &base.terrain,
        &[0],
        ([512.0 * 256.0, 0.0, 512.0 * 256.0], 45.0),
        0,
    );
    assert_eq!(plan_fb.drops.len(), 1);
    let fb_s = shared([512.0 * 256.0, 0.0, 512.0 * 256.0]);
    assert!((f64::from(plan_fb.drops[0].pos.to_units()[0]) - fb_s[0]).abs() < 1.0);
    assert!(plan_fb.can_extract_at([100.0 * 256.0, 0.0, 100.0 * 256.0], 256.0));
}

#[test]
fn map_group_lobby_rules_filter_species_weapons_and_maps() {
    let ids = test_id_table(
        &[
            ("dh:parasaurolophus", 6),
            ("dh:velociraptor", 8),
            ("dh:trex", 8),
        ],
        &["dh:area1", "dh:area2", "dh:area3"],
        &["dh:rifle", "dh:crossbow"],
    );
    let mut lobby = hnet::session::default_lobby(&ids).expect("default lobby");
    let dhc = Dhc {
        groups: vec![MapGroup {
            name: "Group A".to_owned(),
            maps: vec!["area1".to_owned(), "area3".to_owned()],
            color: None,
        }],
        islands: vec![Island {
            area: "area1".to_owned(),
            animals: vec!["Parasaurolophus".to_owned(), "Velociraptor".to_owned()],
            hidden_animals: vec!["Velociraptor".to_owned()],
            weapons: vec!["Rifle".to_owned()],
            hidden_weapons: vec!["Crossbow".to_owned()],
            times: 0b100, // Night only
            ..Default::default()
        }],
        ..Default::default()
    };

    let group_maps = map_group_map_refs(&dhc, "area1", &ids);
    assert_eq!(group_maps.len(), 2);

    apply_map_group_lobby_rules(
        &dhc,
        "area1",
        &ids,
        &mut lobby,
        &[
            ("dh:parasaurolophus", "Parasaurolophus"),
            ("dh:velociraptor", "Velociraptor"),
            ("dh:trex", "T-Rex"),
        ],
        &[("dh:rifle", "Rifle"), ("dh:crossbow", "Crossbow")],
        &[],
    );

    assert_eq!(lobby.species, vec![Ref(0)]);
    assert_eq!(lobby.weapons, vec![Ref(6)]);
    assert_eq!(lobby.time_of_day, NetTimeOfDay::Night);
}

#[test]
fn multiple_bots_join_and_hunt_over_virtual_net() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr: SocketAddr = "127.0.0.1:29202".parse().expect("addr");
    let bot1_addr: SocketAddr = "127.0.0.1:40102".parse().expect("addr");
    let bot2_addr: SocketAddr = "127.0.0.1:40103".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");

    let mut base = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);

    let mut cfg = HostAdapterConfig::classic("MultiBot", "Host", "0.11.0", [3u8; 32], ids);
    cfg.weapon_rules.insert(w_ref, WeaponRules::new(500, 1));
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));

    let mut bot1 = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        bot1_addr,
        "Bot1",
        Engine::Classic,
        "c2",
        [3u8; 32],
    );
    let mut bot2 = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        bot2_addr,
        "Bot2",
        Engine::Classic,
        "c2",
        [3u8; 32],
    );
    let mut herd1 = c2_core::dino::Herd::default();
    let mut herd2 = c2_core::dino::Herd::default();
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();

    for _ in 0..40 {
        clock.advance_ms(16);
        host.step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
        bot1.step(&mut herd1, &base.terrain, &species_ids)
            .expect("bot1 step");
        bot2.step(&mut herd2, &base.terrain, &species_ids)
            .expect("bot2 step");
        if *bot1.state() == HunterState::Lobby && *bot2.state() == HunterState::Lobby {
            break;
        }
    }
    assert_eq!(*bot1.state(), HunterState::Lobby);
    assert_eq!(*bot2.state(), HunterState::Lobby);

    let (lx, lz) = local(512.0 * 256.0, 512.0 * 256.0);
    let y = base.terrain.ground(512.0 * 256.0, 512.0 * 256.0);
    base.hunt.herd.chars.push(Character {
        ctype: 0,
        pos: [lx, y, lz],
        health: 100,
        scale: 1.0,
        ..Default::default()
    });

    host.start_hunt(&[], &[]).expect("start hunt");
    pump_host_and_clients(
        &mut host,
        &mut [(&mut bot1, &mut herd1), (&mut bot2, &mut herd2)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        40,
    );

    assert_eq!(*bot1.state(), HunterState::Hunting);
    assert_eq!(*bot2.state(), HunterState::Hunting);

    bot1.arrive([lx, y, lz]).expect("bot1 arrive");
    bot2.arrive([lx, y, lz]).expect("bot2 arrive");
    bot1.sync_local_from_hunt(&base.hunt, &[w_ref]);
    bot2.sync_local_from_hunt(&base.hunt, &[w_ref]);

    pump_host_and_clients(
        &mut host,
        &mut [(&mut bot1, &mut herd1), (&mut bot2, &mut herd2)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        10,
    );

    assert!(
        host.remote_hunters().len() == 2,
        "host should track both remote bots, got {}",
        host.remote_hunters().len()
    );
    assert!(!bot1.remote_hunters().is_empty());
    assert!(!bot2.remote_hunters().is_empty());
}

/// After a death the client walks `Dead -> Spectating`, is refused `Arriving`
/// before the lobby's respawn delay, re-enters at its original drop point
/// afterwards, and the host shields it from creatures for ten seconds.
#[test]
fn respawn_follows_the_life_machine_at_the_drop_point_with_a_shield() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr: SocketAddr = "127.0.0.1:29210".parse().expect("addr");
    let bot_addr: SocketAddr = "127.0.0.1:40110".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");

    let mut base = SyntheticBase::new().expect("synthetic base");
    let mut base2 = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);
    let mut cfg = HostAdapterConfig::classic("Respawn", "Host", "0.11.0", [4u8; 32], ids);
    cfg.weapon_rules.insert(w_ref, WeaponRules::new(500, 1));
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));
    let mut bot = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        bot_addr,
        "Bot",
        Engine::Classic,
        "c2",
        [4u8; 32],
    );
    let mut herd = c2_core::dino::Herd::default();
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();
    for _ in 0..40 {
        clock.advance_ms(16);
        host.step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
        bot.step(&mut herd, &base.terrain, &species_ids)
            .expect("bot step");
        if *bot.state() == HunterState::Lobby {
            break;
        }
    }
    let mut lobby = host.host.session().lobby().clone();
    lobby.respawn_delay = 5;
    host.set_lobby(lobby).expect("lobby");
    let me = bot.player().expect("player");
    let (lx, y, lz) = {
        let p = &base2.hunt.player;
        (p.x, p.y, p.z)
    };
    let s = shared([lx, y, lz]);
    let pos = Pos::from_units(s[0], s[1], s[2]);
    let heading = Heading::from_degrees(0.0);
    host.start_hunt(
        &[DropPoint {
            player: me,
            pos,
            heading,
        }],
        &[],
    )
    .expect("start hunt");
    let drop = [lx, y, lz];
    bot.set_respawn_point(drop);
    let player = |bot: &HunterClient<VirtualSocket, SimClock>| bot.player().expect("player");

    let mut step = |host: &mut HostAdapter<VirtualSocket, SimClock>,
                    bot: &mut HunterClient<VirtualSocket, SimClock>,
                    hunt: &c2_core::game::Hunt,
                    host_hunt: &mut c2_core::game::Hunt,
                    n: usize| {
        for _ in 0..n {
            clock.advance_ms(16);
            host.step(host_hunt, &base.area, &[], &species_ids, &[w_ref], &[])
                .expect("host step");
            bot.sync_local_from_hunt(hunt, &[w_ref]);
            bot.step(&mut herd, &base.terrain, &species_ids)
                .expect("bot step");
        }
    };
    let host_life = |host: &HostAdapter<VirtualSocket, SimClock>, p: u8| {
        host.host.session().player(p).expect("player").life
    };

    step(&mut host, &mut bot, &base2.hunt, &mut base.hunt, 40);
    assert_eq!(*bot.state(), HunterState::Hunting);
    bot.arrive(drop).expect("arrive");
    step(&mut host, &mut bot, &base2.hunt, &mut base.hunt, 10);
    assert_eq!(host_life(&host, player(&bot)), Life::Alive);

    // Death: the client reports Dead (as the HunterDied event does) and spectates.
    base2.hunt.killed_by_host(&base.area, 0, &mut Vec::new());
    step(&mut host, &mut bot, &base2.hunt, &mut base.hunt, 10);
    assert_eq!(host_life(&host, player(&bot)), Life::Spectating);
    assert!(bot.respawn_held(), "the hunt waits");

    // Before the delay (5 s) the host takes no Arriving, so the hunt stays held.
    let t0 = clock.get_us();
    let mut early_arriving = false;
    let mut arrived_at = None;
    for _ in 0..600 {
        let death_ms = ((clock.get_us() - t0) / 1000) as i32;
        if let Some(d) = base2.hunt.death.as_mut() {
            d.time = death_ms + 2;
        }
        step(&mut host, &mut bot, &base2.hunt, &mut base.hunt, 1);
        if host_life(&host, player(&bot)) == Life::Arriving {
            arrived_at.get_or_insert(death_ms);
        }
        early_arriving |= death_ms < 5_000 && !bot.respawn_held();
        if arrived_at.is_some() {
            break;
        }
    }
    assert!(!early_arriving, "refused before the delay");
    let at = arrived_at.expect("the host took Arriving");
    assert!(at >= 5_000, "after the 5 s delay, got {at} ms");
    assert!(!bot.respawn_held(), "the hunt may restart now");

    // The restarted hunt stands at the drop point and goes Alive.
    base2.hunt.death = None;
    base2.hunt.health = 100;
    step(&mut host, &mut bot, &base2.hunt, &mut base.hunt, 20);
    assert_eq!(host_life(&host, player(&bot)), Life::Alive);
    let rh = host.remote_hunters().first().expect("remote hunter");
    assert!(
        rh.figure.is_some(),
        "the host draws a living hunter's figure"
    );
    assert!(
        (rh.pos[0] - drop[0]).abs() < 2.0 && (rh.pos[2] - drop[2]).abs() < 2.0,
        "respawned at {:?}, drop {:?}",
        rh.pos,
        drop
    );

    // Ten seconds of shield on the host: a creature's strike announces nothing.
    let now = host.host.session().session_time();
    host.announce_hunter_killed(&base.hunt, 0, 0, now);
    assert!(host.kill_sent.is_empty(), "shielded");
    step(&mut host, &mut bot, &base2.hunt, &mut base.hunt, 700);
    let now = host.host.session().session_time();
    host.announce_hunter_killed(&base.hunt, 0, 0, now);
    assert_eq!(host.kill_sent.len(), 1, "struck after the shield");
}

/// A client that confirms its exit shows as evacuating on the host, and the
/// host's end of the hunt reaches the client with the results.
#[test]
fn a_clients_exit_evacuates_it_and_the_hunt_end_brings_results() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr: SocketAddr = "127.0.0.1:29215".parse().expect("addr");
    let bot_addr: SocketAddr = "127.0.0.1:40115".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");
    let mut base = SyntheticBase::new().expect("synthetic base");
    let mut base2 = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);
    let cfg = HostAdapterConfig::classic("Exit", "Host", "0.11.0", [4u8; 32], ids);
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));
    let mut bot = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        bot_addr,
        "Bot",
        Engine::Classic,
        "c2",
        [4u8; 32],
    );
    let mut herd = c2_core::dino::Herd::default();
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();
    for _ in 0..40 {
        clock.advance_ms(16);
        host.step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
        bot.step(&mut herd, &base.terrain, &species_ids)
            .expect("bot step");
        if *bot.state() == HunterState::Lobby {
            break;
        }
    }
    let me = bot.player().expect("player");
    let p = &base2.hunt.player;
    let s = shared([p.x, p.y, p.z]);
    host.start_hunt(
        &[DropPoint {
            player: me,
            pos: Pos::from_units(s[0], s[1], s[2]),
            heading: Heading::from_degrees(0.0),
        }],
        &[],
    )
    .expect("start hunt");
    let drop = [p.x, p.y, p.z];
    let mut seen = Vec::new();
    let mut client_end = None;
    for i in 0..160 {
        clock.advance_ms(16);
        if i == 50 {
            bot.arrive(drop).expect("arrive");
        }
        if i == 80 {
            base2.hunt.exit_prompt = true;
            base2.hunt.confirm_exit();
        }
        if i == 130 {
            host.end_hunt().expect("end hunt");
        }
        let out = host
            .step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
        seen.extend(out.hunter_life.iter().map(|&(pl, l, _)| (pl, l)));
        bot.sync_local_from_hunt(&base2.hunt, &[w_ref]);
        let out = bot
            .step(&mut herd, &base.terrain, &species_ids)
            .expect("bot step");
        client_end = client_end.or(out.hunt_end);
    }
    assert!(seen.contains(&(me, Life::Evacuating)), "seen {seen:?}");
    let end = client_end.expect("the client got HUNT_END");
    assert!(end.results.iter().any(|r| r.player == me));
}

/// The host player's own death goes `Dead -> Spectating` and `Arriving` only
/// after the lobby's respawn delay; the hunt is held until then.
#[test]
fn host_player_respawn_waits_for_the_delay() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_sock = net
        .bind("127.0.0.1:29211".parse().expect("addr"))
        .expect("bind host");
    let mut base = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);
    let cfg = HostAdapterConfig::classic("HostRespawn", "Host", "0.11.0", [5u8; 32], ids);
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));
    let mut lobby = host.host.session().lobby().clone();
    lobby.respawn_delay = 5;
    host.set_lobby(lobby).expect("lobby");
    host.start_hunt(&[], &[]).expect("start hunt");
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();
    let life = |host: &HostAdapter<VirtualSocket, SimClock>| host.local_life();
    let step =
        |host: &mut HostAdapter<VirtualSocket, SimClock>, hunt: &mut Hunt, ev: &[GameEvent]| {
            clock.advance_ms(16);
            host.step(hunt, &base.area, ev, &species_ids, &[w_ref], &[])
                .expect("host step");
        };
    for _ in 0..20 {
        step(&mut host, &mut base.hunt, &[]);
    }
    assert_eq!(life(&host), Life::Alive);

    base.hunt.killed_by_host(&base.area, 0, &mut Vec::new());
    let died = [GameEvent::HunterDied {
        kind: 0,
        scream: false,
    }];
    step(&mut host, &mut base.hunt, &died);
    assert_eq!(life(&host), Life::Dead);
    step(&mut host, &mut base.hunt, &[]);
    assert_eq!(life(&host), Life::Spectating);
    assert!(host.respawn_held());

    let t0 = clock.get_us();
    let mut arrived = None;
    for _ in 0..600 {
        let ms = ((clock.get_us() - t0) / 1000) as i32;
        if let Some(d) = base.hunt.death.as_mut() {
            d.time = ms + 2;
        }
        step(&mut host, &mut base.hunt, &[]);
        if !host.respawn_held() {
            arrived = Some(ms);
            break;
        }
    }
    let at = arrived.expect("Arriving taken");
    assert!(at >= 5_000, "after the 5 s delay, got {at} ms");
    assert_eq!(life(&host), Life::Arriving);
    base.hunt.death = None;
    base.hunt.health = 100;
    step(&mut host, &mut base.hunt, &[]);
    assert_eq!(life(&host), Life::Alive);
}

#[test]
fn malformed_and_flooding_input_does_not_break_host_or_valid_hunters() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr: SocketAddr = "127.0.0.1:29203".parse().expect("addr");
    let valid_addr: SocketAddr = "127.0.0.1:40104".parse().expect("addr");
    let attacker_addr: SocketAddr = "127.0.0.1:49999".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");
    let attacker_sock = net.bind(attacker_addr).expect("bind attacker");

    let mut base = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);

    let cfg = HostAdapterConfig::classic("SafeHost", "Host", "0.11.0", [4u8; 32], ids);
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));

    let mut valid_bot = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        valid_addr,
        "ValidBot",
        Engine::Classic,
        "c2",
        [4u8; 32],
    );
    let mut herd = c2_core::dino::Herd::default();
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();

    // Flood host with malformed packets from attacker_sock.
    let malformed_payloads: [&[u8]; 4] = [
        b"",
        b"\x00\x01\x02",
        &[0xFF; 64],
        b"not-a-valid-hnet-packet-at-all-1234567890",
    ];
    for i in 0..200 {
        let payload = malformed_payloads[i % malformed_payloads.len()];
        let _ = attacker_sock.send_to(payload, host_addr);
    }

    // Host must process the flood without panicking and still let valid_bot join and hunt.
    for _ in 0..40 {
        clock.advance_ms(16);
        host.step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
        valid_bot
            .step(&mut herd, &base.terrain, &species_ids)
            .expect("valid bot step");
        if *valid_bot.state() == HunterState::Lobby {
            break;
        }
    }
    assert_eq!(*valid_bot.state(), HunterState::Lobby);

    host.start_hunt(&[], &[]).expect("start hunt");
    pump_host_and_clients(
        &mut host,
        &mut [(&mut valid_bot, &mut herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        30,
    );
    assert_eq!(*valid_bot.state(), HunterState::Hunting);
}

#[test]
fn host_base_kind_from_game_id_maps_known_and_custom_games() {
    assert_eq!(HostBaseKind::from_game_id("c2"), HostBaseKind::Classic);
    assert_eq!(
        HostBaseKind::from_game_id("dinohunter-apk"),
        HostBaseKind::DinoHunterApk
    );
    assert_eq!(
        HostBaseKind::from_game_id("iceage-apk"),
        HostBaseKind::Custom {
            game_id: "iceage-apk".to_owned(),
            engine: Engine::Hd,
            rule: Rule::M,
        }
    );
    assert_eq!(
        HostBaseKind::from_game_id("iceage-pc"),
        HostBaseKind::Custom {
            game_id: "iceage-pc".to_owned(),
            engine: Engine::Classic,
            rule: Rule::P,
        }
    );
}

#[test]
fn host_and_hunter_exchange_chat_messages() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr: SocketAddr = "127.0.0.1:29205".parse().expect("addr");
    let client_addr: SocketAddr = "127.0.0.1:40105".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");

    let mut base = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);

    let cfg = HostAdapterConfig::classic("Chat Test", "Host", "0.11.0", [7u8; 32], ids);
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));

    let mut bot = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        client_addr,
        "Chatter",
        Engine::Classic,
        "c2",
        [7u8; 32],
    );
    let mut herd = c2_core::dino::Herd::default();
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(id, _)| *id).collect();

    pump_host_and_clients(
        &mut host,
        &mut [(&mut bot, &mut herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        30,
    );
    assert_eq!(*bot.state(), HunterState::Lobby);

    host.chat("hello from host").expect("host chat");
    bot.chat("hello from hunter").expect("hunter chat");

    let mut host_got = Vec::new();
    let mut bot_got = Vec::new();
    for _ in 0..10 {
        clock.advance_ms(33);
        let h_out = host
            .step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
        host_got.extend(h_out.chat.into_iter().map(|(_, _, t)| t));
        let b_out = bot
            .step(&mut herd, &base.terrain, &species_ids)
            .expect("bot step");
        bot_got.extend(b_out.chat.into_iter().map(|(_, _, t)| t));
    }

    assert!(host_got.iter().any(|t| t == "hello from host"));
    assert!(host_got.iter().any(|t| t == "hello from hunter"));
    assert!(bot_got.iter().any(|t| t == "hello from host"));
    assert!(bot_got.iter().any(|t| t == "hello from hunter"));
    assert_eq!(host.player_name(0), Some("Host".to_owned()));
    assert_eq!(bot.player_name(0xFE), Some("NOTICE"));
}

#[test]
fn stable_uid_survives_character_removal() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr: SocketAddr = "127.0.0.1:29206".parse().expect("addr");
    let client_addr: SocketAddr = "127.0.0.1:40106".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");

    let mut base = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);

    let cfg = HostAdapterConfig::classic("UidTest", "Host", "0.11.0", [8u8; 32], ids);
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));

    let (lx, lz) = local(0.0, 0.0);
    base.hunt.herd.chars.push(Character {
        ctype: 0,
        pos: [lx, 0.0, lz],
        health: 100,
        ..Default::default()
    });
    base.hunt.herd.chars.push(Character {
        ctype: 1,
        pos: [lx + 100.0, 0.0, lz],
        health: 100,
        ..Default::default()
    });

    let mut bot = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        client_addr,
        "Hunter",
        Engine::Classic,
        "c2",
        [8u8; 32],
    );
    let mut herd = c2_core::dino::Herd::default();
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(id, _)| *id).collect();

    pump_host_and_clients(
        &mut host,
        &mut [(&mut bot, &mut herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        20,
    );
    host.start_hunt(&[], &[]).expect("start hunt");
    pump_host_and_clients(
        &mut host,
        &mut [(&mut bot, &mut herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        30,
    );

    let uid0 = base.hunt.herd.chars[0].uid();
    let uid1 = base.hunt.herd.chars[1].uid();
    assert_ne!(uid0, 0);
    assert_ne!(uid1, 0);
    assert_ne!(uid0, uid1);

    // Remove the first character, shifting indices in herd.chars.
    base.hunt.remove_character(0);
    assert_eq!(base.hunt.herd.chars.len(), 1);
    assert_eq!(base.hunt.herd.chars[0].uid(), uid1);

    pump_host_and_clients(
        &mut host,
        &mut [(&mut bot, &mut herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        15,
    );

    let surviving_wire_id = u16::try_from(uid1).expect("u16 uid");
    assert!(
        host.spawned_creatures.contains(&surviving_wire_id),
        "surviving creature should keep its original wire_id"
    );
    assert_eq!(host.spawned_creatures.len(), 1);
    assert_eq!(herd.chars.len(), 1);
    assert_eq!(
        (herd.chars[0].uid() & !c2_core::dino::PUPPET_UID) as u16,
        surviving_wire_id
    );
    assert_eq!(herd.chars[0].ctype, 1);
}

#[test]
fn remote_hunter_pitch_sign_matches_hunter_beta() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr: SocketAddr = "127.0.0.1:29207".parse().expect("addr");
    let client_addr: SocketAddr = "127.0.0.1:40107".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");

    let mut base = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);

    let cfg = HostAdapterConfig::classic("PitchTest", "Host", "0.11.0", [9u8; 32], ids);
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));

    let mut bot = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        client_addr,
        "Hunter",
        Engine::Classic,
        "c2",
        [9u8; 32],
    );
    let mut herd = c2_core::dino::Herd::default();
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(id, _)| *id).collect();

    pump_host_and_clients(
        &mut host,
        &mut [(&mut bot, &mut herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        20,
    );
    host.start_hunt(&[], &[]).expect("start hunt");
    pump_host_and_clients(
        &mut host,
        &mut [(&mut bot, &mut herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        30,
    );

    let (lx, lz) = local(0.0, 0.0);
    bot.arrive([lx, 0.0, lz]).expect("arrive");
    // Positive C2RS beta looks down; hunter_beta(20.0) is negative.
    let expected_beta = hunter_beta(20.0);
    base.hunt.player.x = lx;
    base.hunt.player.y = 0.0;
    base.hunt.player.z = lz;
    base.hunt.player.alpha = hunter_alpha(0.0);
    base.hunt.player.beta = expected_beta;
    bot.sync_local_from_hunt(&base.hunt, &[w_ref]);

    pump_host_and_clients(
        &mut host,
        &mut [(&mut bot, &mut herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        10,
    );

    let remote = host.remote_hunters();
    assert_eq!(remote.len(), 1);
    assert!(
        (remote[0].beta - expected_beta).abs() < 0.02,
        "remote[0].beta={} should match hunter_beta(20.0)={expected_beta}",
        remote[0].beta
    );
}

#[test]
fn a_dead_creature_is_sent_holding_its_last_frame() {
    let mut ch = Character {
        health: 0,
        ..Default::default()
    };
    let dead = creature_entry_from_character(&ch, 0);
    assert!(dead.flags.has(CreatureFlags::HOLD));
    ch.health = 50;
    let alive = creature_entry_from_character(&ch, 0);
    assert!(!alive.flags.has(CreatureFlags::HOLD));
}

#[test]
fn alt_skin_species_replicates_exact_ctype_to_client() {
    let mut base = SyntheticBase::new().expect("synthetic base");
    let net = VirtualNet::new();
    let clock = SimClock::new();
    let host_addr: SocketAddr = "127.0.0.1:29208".parse().expect("addr");
    let client_addr: SocketAddr = "127.0.0.1:40108".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");

    // Base species (index 0) and alt-skin variant (index 1) share the same
    // clip count but carry distinct wire ContentIds.
    let species_table = [
        ("c2:velociraptor", base.cars[0].animations.len()),
        ("c2:velociraptor.alt", base.cars[0].animations.len()),
    ];
    let species_ids: Vec<&str> = species_table.iter().map(|(id, _)| *id).collect();
    let ids = test_id_table(&species_table, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((species_table.len() + 1) as u16);

    // Populate host herd with base (ctype 0) and alt-skin (ctype 1) species.
    let sp = c2_core::dino::Species::new(
        c2_core::dino::DinoInfo::from_def(&c2_formats::res_txt::CharacterDef::default()),
        &base.cars[0],
    );
    base.hunt.herd.species = vec![sp.clone(), sp];

    let cfg = HostAdapterConfig::classic("AltSkinTest", "Host", "0.11.0", [10u8; 32], ids);
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));

    let mut bot = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        client_addr,
        "Hunter",
        Engine::Classic,
        "c2",
        [10u8; 32],
    );
    let mut client_herd = c2_core::dino::Herd {
        species: base.hunt.herd.species.clone(),
        ..Default::default()
    };

    // Pump until client reaches lobby, then start hunt.
    pump_host_and_clients(
        &mut host,
        &mut [(&mut bot, &mut client_herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        20,
    );
    host.start_hunt(&[], &[]).expect("start_hunt");

    // Spawn a dino with alt-skin ctype = 1 on host.
    let mut alt_dino = Character {
        ctype: 1,
        ai: base.hunt.herd.species[1].info.ai,
        health: 100,
        scale: 1.0,
        ..Default::default()
    };
    let (lx, lz) = local(100.0, 100.0);
    alt_dino.pos = [lx, 0.0, lz];
    base.hunt.herd.chars.clear();
    base.hunt.herd.chars.push(alt_dino);
    let uid = base.hunt.herd.uid_of(0);
    let wire_id = u16::try_from(uid).expect("wire id");

    pump_host_and_clients(
        &mut host,
        &mut [(&mut bot, &mut client_herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        30,
    );

    let target_uid = c2_core::dino::PUPPET_UID | u32::from(wire_id);
    let puppet = client_herd
        .chars
        .iter()
        .find(|c| c.uid() == target_uid)
        .expect("alt-skin puppet replicated");
    assert_eq!(
        puppet.ctype, 1,
        "expected client puppet to keep alt-skin ctype 1, got {}",
        puppet.ctype
    );
}

#[test]
fn eating_dino_exits_on_victim_respawn_timer_and_damage() {
    use c2_core::dino::{ai, is_eating_player, CarnivoreParams};
    use hnet_proto::types::{Stance, WeaponState};

    let mut base = SyntheticBase::new().expect("synthetic base");
    let net = VirtualNet::new();
    let clock = SimClock::new();
    let host_addr: SocketAddr = "127.0.0.1:29209".parse().expect("addr");
    let host_sock = net.bind(host_addr).expect("bind host");

    let params = CarnivoreParams::for_ai(ai::ALLO).expect("allo params");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);

    let def = c2_formats::res_txt::CharacterDef {
        ai: Some(ai::ALLO),
        ..Default::default()
    };
    let sp = c2_core::dino::Species::new(
        c2_core::dino::DinoInfo::from_def(&def),
        &base.cars[0],
    );
    base.hunt.herd.species = vec![sp];
    let wdef = c2_formats::res_txt::WeaponDef {
        power: Some(10.0),
        ..Default::default()
    };
    base.hunt
        .weapons
        .info
        .push(c2_core::game::WeaponInfo::from_def(&wdef));

    let make_eating_dino = |herd: &mut c2_core::dino::Herd| -> (usize, u32) {
        herd.chars.clear();
        let ch = Character {
            ctype: 0,
            ai: ai::ALLO,
            health: 100,
            state: 1,
            phase: params.eat,
            scale: 1.0,
            ..Default::default()
        };
        herd.chars.push(ch);
        let uid = herd.uid_of(0);
        (0, uid)
    };

    let cfg = HostAdapterConfig::classic("EatExitTest", "Host", "0.11.0", [11u8; 32], ids);
    let mut host = HostAdapter::open(cfg, host_sock, clock).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));
    host.start_hunt(&[], &[]).expect("start_hunt");

    // (1) Exit when eaten player respawns (Dead -> Alive).
    let (idx, killer_uid) = make_eating_dino(&mut base.hunt.herd);
    let victim = 1u8;
    let start_t = host.host().session().session_time();
    host.feeding_on_player.insert(
        killer_uid,
        PlayerFeeding {
            victim,
            started_at: start_t,
            victim_seen_dead: false,
        },
    );
    host.remote_hunters.push(RemoteHunter {
        player: victim,
        name: "Victim".into(),
        pos: [0.0; 3],
        alpha: 0.0,
        beta: 0.0,
        stance: Stance::Stand,
        life: Life::Dead,
        health: 0,
        weapon: Ref::NONE,
        weapon_state: WeaponState::Ready,
        gear: hnet_proto::types::Gear(0),
        speed: 0,
        figure: None,
    });
    host.tick_feeding_exits(&mut base.hunt, start_t.wrapping_add(500));
    assert!(
        is_eating_player(&base.hunt.herd.chars[idx], &base.hunt.herd.species[0]),
        "dino should keep eating while victim is still dead"
    );
    host.remote_hunters[0].life = Life::Alive;
    host.remote_hunters[0].health = 255;
    host.tick_feeding_exits(&mut base.hunt, start_t.wrapping_add(1_000));
    assert!(
        !is_eating_player(&base.hunt.herd.chars[idx], &base.hunt.herd.species[0]),
        "dino should stop eating when victim respawns"
    );
    assert_eq!(base.hunt.herd.chars[idx].state, 0);
    assert_eq!(base.hunt.herd.chars[idx].phase, params.walk);

    // (2) Exit when MAX_PLAYER_FEED_MS timer expires.
    let (idx, killer_uid) = make_eating_dino(&mut base.hunt.herd);
    host.feeding_on_player.insert(
        killer_uid,
        PlayerFeeding {
            victim,
            started_at: start_t,
            victim_seen_dead: true,
        },
    );
    host.remote_hunters[0].life = Life::Dead;
    host.tick_feeding_exits(
        &mut base.hunt,
        start_t.wrapping_add(MAX_PLAYER_FEED_MS - 1),
    );
    assert!(
        is_eating_player(&base.hunt.herd.chars[idx], &base.hunt.herd.species[0]),
        "dino should keep eating before max feed timer expires"
    );
    host.tick_feeding_exits(&mut base.hunt, start_t.wrapping_add(MAX_PLAYER_FEED_MS));
    assert!(
        !is_eating_player(&base.hunt.herd.chars[idx], &base.hunt.herd.species[0]),
        "dino should stop eating when max feed timer expires"
    );
    assert_eq!(base.hunt.herd.chars[idx].state, 0);
    assert_eq!(base.hunt.herd.chars[idx].phase, params.walk);

    // (3) Exit immediately on incoming shot/damage (aggro/flee reaction kept).
    let (idx, _killer_uid) = make_eating_dino(&mut base.hunt.herd);
    let mut events = Vec::new();
    base.hunt.apply_remote_hit(&base.area, 0, idx, false, false, &mut events);
    assert!(
        !is_eating_player(&base.hunt.herd.chars[idx], &base.hunt.herd.species[0]),
        "dino should stop eating when damaged"
    );
    assert!(base.hunt.herd.chars[idx].aware_hunter);
    assert_ne!(base.hunt.herd.chars[idx].state, 0);
    assert_eq!(base.hunt.herd.chars[idx].phase, params.walk);
}
