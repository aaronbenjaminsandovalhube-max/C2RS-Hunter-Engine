//! Integration tests for P13 (Mods in sessions): `hc1:` hashes, decision tables,
//! `JoinReport`, `IdTable` / `confirm_ids`, and cross-edition negotiation over `VirtualNet`.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use c2_core::dino::Herd;
use c2_multiplayer::host::{HostAdapter, HostAdapterConfig, HostBaseKind};
use c2_multiplayer::hunter::{HunterClient, HunterConfig, HunterState};
use c2_multiplayer::observer::{ObserverClient, ObserverConfig, ObserverState};
use c2_multiplayer::sim::{SimClock, VirtualNet, VirtualSocket};
use hnet::session::HostPhase;
use hnet_mods::codes::{Edition, Kind, Policy, Role};
use hnet_mods::content::{hash_mod, HashOptions};
use hnet_mods::decision::{Blocker, ModOutcome, Outcome, OwnMod, OwnState, RowA, RowB};
use hnet_mods::entry::{ModRef, ModSettings, SessionModEntry};
use hnet_mods::tree::MemTree;
use hnet_mods::{session_set_hash, ContentHash};
use hnet_proto::ground::{Flat, Ground};
use hnet_proto::msg::{
    DropPoint, IdEntry, IdKind, IdTable, SoundMode, SpeciesClips, BASE_GAME_MOD,
};
use hnet_proto::types::{ContentId, Engine, Heading, Pos, Reason};

fn addr(port: u16) -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port)
}

fn base_ids(species_id: &str) -> IdTable {
    let Some(sp) = ContentId::new(species_id) else {
        panic!("valid species id");
    };
    let Some(map) = ContentId::new("dh:area1") else {
        panic!("valid map id");
    };
    let Some(wpn) = ContentId::new("dh:rifle") else {
        panic!("valid weapon id");
    };
    IdTable {
        entries: vec![
            IdEntry {
                kind: IdKind::Species,
                mod_index: BASE_GAME_MOD,
                id: sp,
                species: Some(SpeciesClips {
                    clips: vec![6, 8, 4],
                    sounds: SoundMode::Derived,
                }),
            },
            IdEntry {
                kind: IdKind::Map,
                mod_index: BASE_GAME_MOD,
                id: map,
                species: None,
            },
            IdEntry {
                kind: IdKind::Weapon,
                mod_index: BASE_GAME_MOD,
                id: wpn,
                species: None,
            },
        ],
    }
}

fn pump_lobby(
    host: &mut HostAdapter<VirtualSocket, SimClock>,
    hunters: &mut [(
        &mut HunterClient<VirtualSocket, SimClock>,
        &mut Herd,
        &[&str],
    )],
    observers: &mut [(
        &mut ObserverClient<VirtualSocket, SimClock>,
        &mut Herd,
        &[&str],
    )],
    ground: &dyn Ground,
    clock: &SimClock,
    steps: usize,
) {
    for _ in 0..steps {
        clock.advance_ms(16);
        let Ok(_) = host.step_lobby() else {
            panic!("host step_lobby");
        };
        for (client, herd, species) in hunters.iter_mut() {
            let Ok(_) = client.step(herd, ground, species) else {
                panic!("hunter step");
            };
        }
        for (client, herd, species) in observers.iter_mut() {
            let Ok(()) = client.step(herd, ground, species) else {
                panic!("observer step");
            };
        }
    }
}

#[test]
fn cross_edition_hd_host_with_c2_world_mod_accepts_classic_hunter_over_virtual_net() {
    let mod_tree = MemTree::new()
        .with_file("raptors/HUNTDAT/_RES.TXT", "weapons {}\n")
        .with_file("raptors/HUNTDAT/DINO/RAPTOR.CAR", [1u8, 2, 3, 4]);
    let Ok(hashed) = hash_mod(&mod_tree, &HashOptions::new(Kind::C2)) else {
        panic!("hash c2 mod");
    };
    assert_eq!(hashed.layout.kind, Kind::C2);

    let host_mod = SessionModEntry::new(
        "raptors-c2",
        "Raptors C2",
        "1.0",
        hashed.hash,
        Kind::C2,
        Role::World,
    );
    let own_mod = OwnMod::new(
        "raptors-folder",
        "Raptors C2",
        "1.0",
        hashed.hash,
        Kind::C2,
        Role::World,
    );
    let client_hud = OwnMod::new(
        "classic-hud",
        "Classic HUD",
        "1.0",
        ContentHash::from_bytes([0x44; 32]),
        Kind::Classic,
        Role::Client,
    );

    let net = VirtualNet::new();
    let clock = SimClock::new();
    let host_addr = addr(41001);
    let hunter_addr = addr(41002);

    let mut host_cfg = HostAdapterConfig::dinohunter_apk(
        "CrossEdition",
        "HdHost",
        "2.8.0",
        [9u8; 32],
        base_ids("dh:t_rex"),
    );
    host_cfg.mods = vec![host_mod.clone()];
    host_cfg.mod_settings = ModSettings {
        policy: Policy::Client,
        advantage: false,
        raised: Vec::new(),
        allow: Vec::new(),
        deny: Vec::new(),
    };
    let expected_set_hash = session_set_hash("dinohunter-apk", &host_cfg.mod_settings, &[host_mod]);

    let Ok(host_sock) = net.bind(host_addr) else {
        panic!("bind host");
    };
    let Ok(mut host) = HostAdapter::open(host_cfg, host_sock, clock.clone()) else {
        panic!("open host");
    };
    let terrain = Flat(0.0);
    host.set_ground(Box::new(terrain));

    let mut hunter_cfg = HunterConfig::new("ClassicJoiner", "0.11.0", "dinohunter-apk", [9u8; 32]);
    hunter_cfg.engine = Engine::Classic;
    hunter_cfg.mods.own_mods = vec![own_mod, client_hud];
    let Ok(hunter_sock) = net.bind(hunter_addr) else {
        panic!("bind hunter");
    };
    let Ok(mut hunter) = HunterClient::connect(host_addr, hunter_cfg, hunter_sock, clock.clone())
    else {
        panic!("connect hunter");
    };

    let mut herd = Herd::default();
    let species = ["dh:t_rex"];
    pump_lobby(
        &mut host,
        &mut [(&mut hunter, &mut herd, &species)],
        &mut [],
        &terrain,
        &clock,
        40,
    );

    assert_eq!(host.phase(), HostPhase::Lobby);
    assert_eq!(*hunter.state(), HunterState::Lobby);
    assert_eq!(host.set_hash(), Some(expected_set_hash));

    let Some(decision) = hunter.last_decision() else {
        panic!("expected JoinDecision");
    };
    assert_eq!(decision.outcome, Outcome::Join);
    assert_eq!(decision.host_mod(0).row, Some(RowA::A1));
    assert!(decision.host_mod(0).notes.contains(&RowA::A11));
    let Some(own_0) = decision.own_mod(0) else {
        panic!("own_mod 0");
    };
    assert_eq!(own_0.row, RowB::B1);
    assert_eq!(own_0.state, OwnState::SessionMod(0));
    let Some(own_1) = decision.own_mod(1) else {
        panic!("own_mod 1");
    };
    assert_eq!(own_1.state, OwnState::Kept);

    // Host received the kept own mod in JOIN_REPORT.
    let kept = host.player_mods(1);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].id.as_str(), "classic-hud");

    // Start hunt to verify full session progression.
    let Ok(()) = hunter.set_ready(true) else {
        panic!("set_ready");
    };
    pump_lobby(
        &mut host,
        &mut [(&mut hunter, &mut herd, &species)],
        &mut [],
        &terrain,
        &clock,
        5,
    );
    let Ok(_) = host.start_hunt(
        &[
            DropPoint {
                player: 0,
                pos: Pos::from_units(32.0, 0.0, 32.0),
                heading: Heading(0),
            },
            DropPoint {
                player: 1,
                pos: Pos::from_units(36.0, 0.0, 32.0),
                heading: Heading(0),
            },
        ],
        &[],
    ) else {
        panic!("start_hunt");
    };
    pump_lobby(
        &mut host,
        &mut [(&mut hunter, &mut herd, &species)],
        &mut [],
        &terrain,
        &clock,
        40,
    );
    assert_eq!(*hunter.state(), HunterState::Hunting);
}

#[test]
fn cross_edition_hd_only_mod_blocks_classic_hunter_with_row_a8() {
    let hd_only = SessionModEntry::new(
        "hd-shaders",
        "HD Shaders",
        "1.0",
        ContentHash::from_bytes([0x55; 32]),
        Kind::Hd,
        Role::World,
    );
    let own_hd = OwnMod::new(
        "hd-shaders",
        "HD Shaders",
        "1.0",
        ContentHash::from_bytes([0x55; 32]),
        Kind::Hd,
        Role::World,
    );

    let net = VirtualNet::new();
    let clock = SimClock::new();
    let host_addr = addr(41011);
    let hunter_addr = addr(41012);

    let mut host_cfg = HostAdapterConfig::dinohunter_apk(
        "HdOnly",
        "HdHost",
        "2.8.0",
        [9u8; 32],
        base_ids("dh:t_rex"),
    );
    host_cfg.mods = vec![hd_only];
    let Ok(host_sock) = net.bind(host_addr) else {
        panic!("bind host");
    };
    let Ok(mut host) = HostAdapter::open(host_cfg, host_sock, clock.clone()) else {
        panic!("open host");
    };
    let terrain = Flat(0.0);
    host.set_ground(Box::new(terrain));

    let mut hunter_cfg = HunterConfig::new("ClassicJoiner", "0.11.0", "dinohunter-apk", [9u8; 32]);
    hunter_cfg.engine = Engine::Classic;
    hunter_cfg.mods.own_mods = vec![own_hd];
    let Ok(hunter_sock) = net.bind(hunter_addr) else {
        panic!("bind hunter");
    };
    let Ok(mut hunter) = HunterClient::connect(host_addr, hunter_cfg, hunter_sock, clock.clone())
    else {
        panic!("connect hunter");
    };

    let mut herd = Herd::default();
    let species = ["dh:t_rex"];
    pump_lobby(
        &mut host,
        &mut [(&mut hunter, &mut herd, &species)],
        &mut [],
        &terrain,
        &clock,
        15,
    );

    assert!(matches!(hunter.state(), HunterState::Ended(_, _)));
    let Some(decision) = hunter.last_decision() else {
        panic!("expected JoinDecision");
    };
    assert_eq!(decision.outcome, Outcome::CannotJoin);
    assert_eq!(decision.host_mod(0).row, Some(RowA::A8));
    assert!(matches!(
        decision.host_mod(0).outcome,
        ModOutcome::Blocked {
            blocker: Blocker::Edition(Edition::Hd),
            ..
        }
    ));
}

#[test]
fn decision_table_policy_exact_and_deny_rules_enforced_over_virtual_net() {
    let net = VirtualNet::new();
    let clock = SimClock::new();
    let host_addr = addr(41021);
    let obs_addr = addr(41022);

    let mut host_cfg = HostAdapterConfig::with_base(
        "DenyHost",
        "Host",
        HostBaseKind::Classic,
        "0.11.0",
        [3u8; 32],
        base_ids("dh:t_rex"),
    );
    host_cfg.mod_settings = ModSettings {
        policy: Policy::Exact,
        advantage: false,
        raised: Vec::new(),
        allow: Vec::new(),
        deny: vec![ModRef::any("radar")],
    };

    let Ok(host_sock) = net.bind(host_addr) else {
        panic!("bind host");
    };
    let Ok(mut host) = HostAdapter::open(host_cfg, host_sock, clock.clone()) else {
        panic!("open host");
    };
    let terrain = Flat(0.0);
    host.set_ground(Box::new(terrain));

    // Observer has a denied client mod (`radar`); under Policy::Exact it is turned off (RowB::B4)
    // and the observer still joins cleanly without sending it as kept.
    let mut obs_cfg = ObserverConfig::new("Observer", "0.11.0", "c2", [3u8; 32]);
    obs_cfg.mods.own_mods = vec![OwnMod::new(
        "radar",
        "Radar",
        "1.0",
        ContentHash::from_bytes([0x12; 32]),
        Kind::Classic,
        Role::Client,
    )];
    let Ok(obs_sock) = net.bind(obs_addr) else {
        panic!("bind observer");
    };
    let Ok(mut obs) = ObserverClient::connect(host_addr, obs_cfg, obs_sock, clock.clone()) else {
        panic!("connect observer");
    };

    let mut herd = Herd::default();
    let species = ["dh:t_rex"];
    pump_lobby(
        &mut host,
        &mut [],
        &mut [(&mut obs, &mut herd, &species)],
        &terrain,
        &clock,
        40,
    );

    assert_eq!(*obs.state(), ObserverState::Lobby);
    let Some(decision) = obs.last_decision() else {
        panic!("expected JoinDecision");
    };
    assert_eq!(decision.outcome, Outcome::Join);
    let Some(own_0) = decision.own_mod(0) else {
        panic!("own_mod 0");
    };
    assert_eq!(own_0.state, OwnState::Off);
    assert!(host.player_mods(1).is_empty());
}

#[test]
fn confirm_ids_rejects_unknown_mod_species_but_allows_unknown_base_species() {
    let net = VirtualNet::new();
    let clock = SimClock::new();
    let host_addr = addr(41031);
    let bad_hunter_addr = addr(41032);
    let ok_hunter_addr = addr(41033);

    // IdTable has: [0] base species (unknown to client), [1] mod species (unknown to client),
    // [2] base species (known to client).
    let Some(s0) = ContentId::new("dh:base_unknown") else {
        panic!("s0");
    };
    let Some(s1) = ContentId::new("dh:mod_unknown") else {
        panic!("s1");
    };
    let Some(s2) = ContentId::new("dh:t_rex") else {
        panic!("s2");
    };
    let Some(m0) = ContentId::new("dh:area1") else {
        panic!("m0");
    };
    let ids = IdTable {
        entries: vec![
            IdEntry {
                kind: IdKind::Species,
                mod_index: BASE_GAME_MOD,
                id: s0,
                species: Some(SpeciesClips {
                    clips: vec![6, 8, 4],
                    sounds: SoundMode::Derived,
                }),
            },
            IdEntry {
                kind: IdKind::Species,
                mod_index: 0,
                id: s1,
                species: Some(SpeciesClips {
                    clips: vec![6, 8, 4],
                    sounds: SoundMode::Derived,
                }),
            },
            IdEntry {
                kind: IdKind::Species,
                mod_index: BASE_GAME_MOD,
                id: s2,
                species: Some(SpeciesClips {
                    clips: vec![6, 8, 4],
                    sounds: SoundMode::Derived,
                }),
            },
            IdEntry {
                kind: IdKind::Map,
                mod_index: BASE_GAME_MOD,
                id: m0,
                species: None,
            },
        ],
    };

    let mut host_cfg =
        HostAdapterConfig::dinohunter_apk("IdCheck", "Host", "2.8.0", [5u8; 32], ids);
    host_cfg.mods = vec![SessionModEntry::new(
        "extra-dino",
        "Extra Dino",
        "1.0",
        ContentHash::from_bytes([0x22; 32]),
        Kind::Package,
        Role::World,
    )];
    let Ok(host_sock) = net.bind(host_addr) else {
        panic!("bind host");
    };
    let Ok(mut host) = HostAdapter::open(host_cfg, host_sock, clock.clone()) else {
        panic!("open host");
    };
    let terrain = Flat(0.0);
    host.set_ground(Box::new(terrain));

    // Client 1 only knows `dh:species/t_rex` -> missing mod species at index 1 -> Reason::IdTable.
    let mut bad_cfg = HunterConfig::new("MissingModDino", "0.11.0", "dinohunter-apk", [5u8; 32]);
    bad_cfg.mods.own_mods = vec![OwnMod::new(
        "extra-dino",
        "Extra Dino",
        "1.0",
        ContentHash::from_bytes([0x22; 32]),
        Kind::Package,
        Role::World,
    )];
    let Ok(bad_sock) = net.bind(bad_hunter_addr) else {
        panic!("bind bad");
    };
    let Ok(mut bad_hunter) = HunterClient::connect(host_addr, bad_cfg, bad_sock, clock.clone())
    else {
        panic!("connect bad");
    };

    // Client 2 knows `dh:species/mod_unknown` and `dh:species/t_rex` (still missing base_unknown)
    // -> allowed into Lobby.
    let mut ok_cfg = HunterConfig::new("HasModDino", "0.11.0", "dinohunter-apk", [5u8; 32]);
    ok_cfg.mods.own_mods = vec![OwnMod::new(
        "extra-dino",
        "Extra Dino",
        "1.0",
        ContentHash::from_bytes([0x22; 32]),
        Kind::Package,
        Role::World,
    )];
    let Ok(ok_sock) = net.bind(ok_hunter_addr) else {
        panic!("bind ok");
    };
    let Ok(mut ok_hunter) = HunterClient::connect(host_addr, ok_cfg, ok_sock, clock.clone()) else {
        panic!("connect ok");
    };

    let mut bad_herd = Herd::default();
    let mut ok_herd = Herd::default();
    let bad_species = ["dh:t_rex"];
    let ok_species = ["dh:mod_unknown", "dh:t_rex"];
    pump_lobby(
        &mut host,
        &mut [
            (&mut bad_hunter, &mut bad_herd, &bad_species),
            (&mut ok_hunter, &mut ok_herd, &ok_species),
        ],
        &mut [],
        &terrain,
        &clock,
        25,
    );

    assert!(matches!(
        bad_hunter.state(),
        HunterState::Ended(Reason::IdTable, _)
    ));
    assert_eq!(*ok_hunter.state(), HunterState::Lobby);
}
