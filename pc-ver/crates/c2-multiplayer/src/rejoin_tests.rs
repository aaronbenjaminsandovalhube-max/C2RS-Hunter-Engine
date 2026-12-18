//! Late join and reconnect over the virtual network.

use std::net::SocketAddr;

use hnet::authority::WeaponRules;
use hnet_proto::ground::Ground;
use hnet_proto::types::{Engine, Ref};

use crate::host::tests::{connect_virtual_hunter, pump_host_and_clients, test_id_table};
use crate::host::{HostAdapter, HostAdapterConfig};
use crate::hunter::HunterState;
use crate::sim::{SimClock, VirtualNet};
use crate::synthetic::{SyntheticBase, SYNTHETIC_SPECIES};

fn addr(s: &str) -> SocketAddr {
    s.parse().expect("addr")
}

#[test]
fn a_late_joiner_gets_a_drop_point_and_a_loadout_in_the_running_hunt() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr = addr("127.0.0.1:29240");
    let host_sock = net.bind(host_addr).expect("bind host");
    let mut base = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);
    let mut cfg = HostAdapterConfig::classic("Late", "Host", "0.11.0", [4u8; 32], ids);
    cfg.weapon_rules.insert(w_ref, WeaponRules::new(500, 1));
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();

    let mut first = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        addr("127.0.0.1:40240"),
        "First",
        Engine::Classic,
        "c2",
        [4u8; 32],
    );
    let mut herd1 = c2_core::dino::Herd::default();
    pump_host_and_clients(
        &mut host,
        &mut [(&mut first, &mut herd1)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        40,
    );
    assert_eq!(*first.state(), HunterState::Lobby);
    let drop = hnet_proto::msg::DropPoint {
        player: first.player().expect("player"),
        pos: hnet_proto::types::Pos::from_units(600.0 * 256.0, 40.0, 600.0 * 256.0),
        heading: hnet_proto::types::Heading::from_degrees(90.0),
    };
    host.start_hunt(&[drop], &[]).expect("start hunt");
    pump_host_and_clients(
        &mut host,
        &mut [(&mut first, &mut herd1)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        40,
    );
    assert_eq!(*first.state(), HunterState::Hunting);

    // A second hunter joins while the hunt runs.
    let mut late = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        addr("127.0.0.1:40241"),
        "Late",
        Engine::Classic,
        "c2",
        [4u8; 32],
    );
    let mut herd2 = c2_core::dino::Herd::default();
    pump_host_and_clients(
        &mut host,
        &mut [(&mut first, &mut herd1), (&mut late, &mut herd2)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        80,
    );
    assert_eq!(
        *late.state(),
        HunterState::Hunting,
        "the late joiner enters the hunt"
    );
    let me = late.player().expect("player");
    let start = late.client().hunt().expect("the hunt's start");
    let own = start
        .drops
        .iter()
        .find(|d| d.player == me)
        .expect("a drop point for the late joiner");
    let first_drop = start
        .drops
        .iter()
        .find(|d| d.player == first.player().unwrap())
        .unwrap();
    assert_eq!(
        own.pos, first_drop.pos,
        "it lands at the first player's drop point"
    );
    let weapons = late
        .client()
        .roster()
        .get(&me)
        .map(|p| p.weapons.clone())
        .unwrap_or_default();
    assert!(!weapons.is_empty(), "it has a loadout");
}

#[test]
fn a_dropped_client_rejoins_its_slot_and_the_hunt_resumes() {
    let clock = SimClock::new();
    let net = VirtualNet::new();
    let host_addr = addr("127.0.0.1:29241");
    let host_sock = net.bind(host_addr).expect("bind host");
    let mut base = SyntheticBase::new().expect("synthetic base");
    let ids = test_id_table(&SYNTHETIC_SPECIES, &["c2:area1"], &["c2:rifle"]);
    let w_ref = Ref((SYNTHETIC_SPECIES.len() + 1) as u16);
    let mut cfg = HostAdapterConfig::classic("Rejoin", "Host", "0.11.0", [5u8; 32], ids);
    cfg.weapon_rules.insert(w_ref, WeaponRules::new(500, 1));
    let mut host = HostAdapter::open(cfg, host_sock, clock.clone()).expect("open host");
    host.set_ground(Box::new(base.terrain.clone()));
    let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();
    let mut bot = connect_virtual_hunter(
        &net,
        &clock,
        host_addr,
        addr("127.0.0.1:40242"),
        "Drop",
        Engine::Classic,
        "c2",
        [5u8; 32],
    );
    let mut herd = c2_core::dino::Herd::default();
    pump_host_and_clients(
        &mut host,
        &mut [(&mut bot, &mut herd)],
        &mut base.hunt,
        &base.area,
        &base.terrain,
        &species_ids,
        &[w_ref],
        &clock,
        40,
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
        40,
    );
    assert_eq!(*bot.state(), HunterState::Hunting);
    let slot = bot.player().expect("player");
    let (lx, lz) = c2_core::frame::local(512.0 * 256.0, 512.0 * 256.0);
    let y = base.terrain.ground(512.0 * 256.0, 512.0 * 256.0);
    bot.arrive([lx, y, lz]).expect("arrive");

    // The client goes silent for ten seconds while the host carries on.
    for _ in 0..625 {
        clock.advance_ms(16);
        host.step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
    }
    // It comes back, finds the connection gone and takes its slot again.
    let mut states = Vec::new();
    let mut reconnecting = false;
    for _ in 0..400 {
        clock.advance_ms(16);
        host.step(&mut base.hunt, &base.area, &[], &species_ids, &[w_ref], &[])
            .expect("host step");
        bot.step(&mut herd, &base.terrain, &species_ids)
            .expect("bot step");
        if *bot.state() == HunterState::Hunting {
            bot.sync_local_from_hunt(&base.hunt, &[w_ref]);
        }
        states.push(bot.state().clone());
        reconnecting |= bot.client().phase() == hnet::session::ClientPhase::Reconnecting;
    }
    assert_eq!(
        *bot.state(),
        HunterState::Hunting,
        "states: {:?}",
        states.iter().step_by(40).collect::<Vec<_>>()
    );
    assert!(reconnecting, "the client noticed the lost connection");
    assert_eq!(bot.player(), Some(slot), "the same slot");
    assert_eq!(host.remote_hunters().len(), 1, "no second hunter appeared");
}
