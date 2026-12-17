//! Read-only observer client (P6): connects to an `hnet` host as [`Role::Observer`],
//! receives world/creature/weather state, and updates C2RS puppets on [`Herd`].

use std::io;
use std::net::{SocketAddr, UdpSocket};

use c2_core::dino::Herd;
use hnet::clock::{Clock, RealClock};
use hnet::session::{Client, ClientConfig, ClientEvent, ClientPhase};
use hnet::socket::DatagramSocket;
use hnet_mods::decision::JoinDecision;
use hnet_proto::ground::Ground;
use hnet_proto::interp::WorldView;
use hnet_proto::msg::LoadResult;
use hnet_proto::types::{Engine, Hash33, Reason, Time32};

use crate::mod_join::{apply_client_caps, ModJoinConfig, ModJoinState};
use crate::puppets::PuppetBridge;
use crate::stats::{client_net_stats, BandwidthMeter, ClientNetStats};
use crate::synthetic::SpeciesMap;
use crate::Error;

/// Configuration for connecting an [`ObserverClient`].
#[derive(Clone, Debug)]
pub struct ObserverConfig {
    /// Player name shown in the host's roster.
    pub name: String,
    /// Engine identifier sent in `HELLO`.
    pub engine: Engine,
    /// Engine version string sent in `HELLO`.
    pub engine_version: String,
    /// Base game id (`c2`, `dinohunter-apk`, etc.).
    pub game_id: String,
    /// SHA-256 of the base game file.
    pub base_hash: [u8; 32],
    /// Optional session password.
    pub password: Option<String>,
    /// Draw distance in 16-unit steps (relevance).
    pub view_distance: u16,
    /// Client-side mod policy and capabilities.
    pub mods: ModJoinConfig,
}

impl ObserverConfig {
    /// Builds a default observer configuration for C2RS PC.
    pub fn new(name: &str, engine_version: &str, game_id: &str, base_hash: [u8; 32]) -> Self {
        Self {
            name: name.to_owned(),
            engine: Engine::Classic,
            engine_version: engine_version.to_owned(),
            game_id: game_id.to_owned(),
            base_hash,
            password: None,
            view_distance: 512,
            mods: ModJoinConfig::for_game(game_id),
        }
    }
}

/// High-level connection lifecycle state of an [`ObserverClient`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObserverState {
    /// Handshake / `SESSION_INFO` in progress.
    Connecting,
    /// `HELLO` / `JOIN_REPORT` / `ENTER` in progress.
    Joining,
    /// In the session lobby, awaiting `HUNT_START`.
    Lobby,
    /// In an active hunt, receiving creature and world snapshots.
    Hunting,
    /// Session ended with reason and diagnostic text.
    Ended(Reason, String),
}

/// Type-erased [`ObserverClient`] usable with either real UDP sockets or virtual links.
pub type BoxedObserverClient = ObserverClient<Box<dyn DatagramSocket>, Box<dyn Clock>>;

/// Read-only observer client driving [`hnet::Client`] and [`PuppetBridge`].
///
/// Never sends hunter state or shot messages (hunter client is P9).
pub struct ObserverClient<S: DatagramSocket, C: Clock> {
    client: Client<S, C>,
    password: Option<String>,
    set_hash: Hash33,
    mod_join: ModJoinState,
    state: ObserverState,
    puppets: PuppetBridge,
    species: SpeciesMap,
    world: Option<WorldView>,
    last_render_time: Option<Time32>,
    connection_problem: bool,
    bandwidth: BandwidthMeter,
}

impl<S: DatagramSocket, C: Clock> ObserverClient<S, C> {
    /// Connects to `host` as an observer over `socket` and `clock`.
    pub fn connect(
        host: SocketAddr,
        config: ObserverConfig,
        socket: S,
        clock: C,
    ) -> io::Result<Self> {
        let mut client_cfg = ClientConfig::new(
            &config.name,
            config.engine,
            &config.engine_version,
            &config.game_id,
            config.base_hash,
        );
        client_cfg.view_distance = config.view_distance;
        apply_client_caps(&mut client_cfg, &config.mods);
        let mod_join = ModJoinState::new(config.engine, &config.engine_version, config.mods);
        let client = Client::connect(host, client_cfg, socket, clock)?;
        Ok(Self {
            client,
            password: config.password,
            set_hash: Hash33::default(),
            mod_join,
            state: ObserverState::Connecting,
            puppets: PuppetBridge::default(),
            species: SpeciesMap::default(),
            world: None,
            last_render_time: None,
            connection_problem: false,
            bandwidth: BandwidthMeter::default(),
        })
    }

    /// Receives datagrams, processes session events, samples creatures & world at the
    /// current render time, updates puppets on `herd`, and flushes outgoing packets.
    pub fn step(
        &mut self,
        herd: &mut Herd,
        ground: &dyn Ground,
        species_ids: &[&str],
    ) -> Result<(), Error> {
        self.client.update()?;

        while let Some(ev) = self.client.poll_event() {
            match ev {
                ClientEvent::SessionInfo(info) => {
                    self.set_hash = info.set_hash;
                    if let Some((reason, text)) = self.mod_join.on_session_info(
                        &mut self.client,
                        self.password.clone(),
                        true,
                    )? {
                        self.state = ObserverState::Ended(reason, text);
                    } else {
                        self.state = ObserverState::Joining;
                    }
                }
                ClientEvent::Welcome { .. } => {
                    let report = self.mod_join.build_join_report(&self.set_hash)?;
                    self.client
                        .join_report(&report)
                        .map_err(|e| Error::Session(e.to_string()))?;
                }
                ClientEvent::Enter => {
                    let unknown = if let Some(ids) = self.client.ids() {
                        let (map, unknown) = SpeciesMap::bind_with_unknown(ids, species_ids);
                        self.species = map;
                        unknown
                    } else {
                        Vec::new()
                    };
                    self.client
                        .confirm_ids(&unknown)
                        .map_err(|e| Error::Session(e.to_string()))?;
                }
                ClientEvent::Joined | ClientEvent::Reconnected => {
                    if self.client.phase() == ClientPhase::Lobby {
                        self.state = ObserverState::Lobby;
                    }
                }
                ClientEvent::HuntStart {
                    missing, resumed, ..
                } => {
                    self.puppets.clear(herd);
                    self.last_render_time = None;
                    self.world = None;
                    if let Some(ids) = self.client.ids() {
                        let (map, _) = SpeciesMap::bind_with_unknown(ids, species_ids);
                        self.species = map;
                    }
                    if !resumed {
                        let result = if missing.is_empty() {
                            LoadResult::Ok
                        } else {
                            LoadResult::MissingContent
                        };
                        self.client
                            .hunt_loaded(result, &missing)
                            .map_err(|e| Error::Session(e.to_string()))?;
                    }
                    if missing.is_empty() {
                        self.state = ObserverState::Hunting;
                    }
                }
                ClientEvent::HuntEnd(_) => {
                    self.puppets.clear(herd);
                    self.last_render_time = None;
                    self.world = None;
                    self.state = ObserverState::Lobby;
                }
                ClientEvent::Spawn(s) => {
                    if let Some(ctype) = self.species.ctype_for(s.species) {
                        self.puppets.ensure_puppet(herd, s.creature, ctype);
                    }
                }
                ClientEvent::Despawn(d) => {
                    self.puppets.despawn(herd, d.creature);
                }
                ClientEvent::ConnectionProblem { on } => {
                    self.connection_problem = on;
                }
                ClientEvent::Ended { reason, text } => {
                    self.puppets.clear(herd);
                    self.world = None;
                    self.last_render_time = None;
                    self.state = ObserverState::Ended(reason, text);
                }
                _ => {}
            }
        }

        if self.client.phase() == ClientPhase::Hunting {
            if let Some(rt) = self.client.render_time() {
                if self.last_render_time.is_none_or(|prev| rt >= prev) {
                    let sampled = self.client.creatures_at(rt, ground);
                    self.puppets.apply_samples(herd, &self.species, &sampled);
                    self.world = self.client.world_at(rt);
                    self.last_render_time = Some(rt);
                }
            }
        }

        self.client.flush();
        if let Some(c) = self.client.stats() {
            self.bandwidth
                .update(self.client.now_us(), c.bytes_sent, c.bytes_received);
        }
        Ok(())
    }

    /// Current network and interpolation diagnostics for this observer client.
    pub fn stats(&self) -> ClientNetStats {
        client_net_stats(&self.client, &self.bandwidth, self.connection_problem)
    }

    /// Current high-level observer state.
    pub fn state(&self) -> &ObserverState {
        &self.state
    }

    /// Underlying `hnet` client phase.
    pub fn phase(&self) -> ClientPhase {
        self.client.phase()
    }

    /// Last mod join decision computed on `SESSION_INFO`, if any.
    pub fn last_decision(&self) -> Option<&JoinDecision> {
        self.mod_join.decision()
    }

    /// Latest sampled world/weather state at the current render time, if hunting.
    pub fn world(&self) -> Option<&WorldView> {
        self.world.as_ref()
    }

    /// Puppet bridge tracking active wire-to-C2RS puppets.
    pub fn puppets(&self) -> &PuppetBridge {
        &self.puppets
    }

    /// Bound wire-to-C2RS species table.
    pub fn species(&self) -> &SpeciesMap {
        &self.species
    }

    /// Underlying `hnet::Client`.
    pub fn client(&self) -> &Client<S, C> {
        &self.client
    }

    /// Mutable access to the underlying `hnet::Client`.
    pub fn client_mut(&mut self) -> &mut Client<S, C> {
        &mut self.client
    }
}

/// Connects an [`ObserverClient`] over a non-blocking UDP socket and [`RealClock`].
pub fn connect_udp(host: SocketAddr, config: ObserverConfig) -> io::Result<BoxedObserverClient> {
    let bind_addr = if host.is_ipv6() {
        "[::]:0"
    } else {
        "0.0.0.0:0"
    };
    let udp = UdpSocket::bind(bind_addr)?;
    udp.set_nonblocking(true)?;
    let socket: Box<dyn DatagramSocket> = Box::new(udp);
    let clock: Box<dyn Clock> = Box::new(RealClock::new());
    ObserverClient::connect(host, config, socket, clock)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::{SimClock, VirtualNet, VirtualSocket};
    use crate::synthetic::{SyntheticBase, SYNTHETIC_SPECIES};
    use hnet::session::{Host, HostConfig, SessionData};
    use hnet_mods::ModSettings;
    use hnet_proto::clip::ClipTriple;
    use hnet_proto::msg::{
        CreatureFlags, DespawnReason, IdEntry, IdKind, IdTable, SoundMode, SpeciesClips,
        BASE_GAME_MOD,
    };
    use hnet_proto::snapshot::{AiFlags, CreatureEntry, WorldState};
    use hnet_proto::types::{ContentId, Frac8, Heading, Life, Pos, Ref, Scale, Tilt, TimeOfDay};

    fn test_ids() -> IdTable {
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
            panic!("valid map content id");
        };
        entries.push(IdEntry {
            kind: IdKind::Map,
            mod_index: BASE_GAME_MOD,
            id: map_id,
            species: None,
        });
        IdTable { entries }
    }

    fn test_host_config() -> HostConfig {
        let data = SessionData {
            game_id: "c2-test".to_owned(),
            base_hash: [7u8; 32],
            engine: Engine::Test,
            engine_version: "0.11.0".to_owned(),
            mod_settings: ModSettings::default(),
            mods: Vec::new(),
        };
        HostConfig::new("TestHost", "Host", data, test_ids())
    }

    #[test]
    fn observer_connects_and_syncs_puppets_and_weather_over_virtual_link() {
        let clock = SimClock::new();
        let net = VirtualNet::new();
        let Ok(host_addr) = "127.0.0.1:29170".parse() else {
            panic!("valid host addr");
        };
        let Ok(client_addr) = "127.0.0.1:40001".parse() else {
            panic!("valid client addr");
        };
        let Ok(host_sock) = net.bind(host_addr) else {
            panic!("bind host");
        };
        let Ok(client_sock) = net.bind(client_addr) else {
            panic!("bind client");
        };

        let Ok(mut host) =
            Host::<VirtualSocket, SimClock>::open(test_host_config(), host_sock, clock.clone())
        else {
            panic!("open host");
        };

        let mut cfg = ObserverConfig::new("Obs", "0.11.0", "c2-test", [7u8; 32]);
        cfg.engine = Engine::Test;
        let Ok(mut observer) = ObserverClient::connect(host_addr, cfg, client_sock, clock.clone())
        else {
            panic!("connect observer");
        };

        let Ok(mut base) = SyntheticBase::new() else {
            panic!("synthetic base");
        };
        let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();

        // Pump until observer joins lobby.
        for _ in 0..100 {
            clock.advance_ms(10);
            if let Err(e) = host.update() {
                panic!("host update: {e}");
            }
            while host.poll_event().is_some() {}
            if let Err(e) = observer.step(&mut base.hunt.herd, &base.terrain, &species_ids) {
                panic!("observer step: {e}");
            }
            host.flush();
            if *observer.state() == ObserverState::Lobby {
                break;
            }
        }
        assert_eq!(*observer.state(), ObserverState::Lobby);

        // Start hunt, spawn creature 42 (dh:velociraptor = Ref(1)), and set weather.
        if let Err(e) = host.session_mut().start_hunt(&[], &[]) {
            panic!("start hunt: {e}");
        }
        let creature = CreatureEntry {
            flags: CreatureFlags(u8::from(Life::Alive) | CreatureFlags::GROUNDED),
            pos: Pos::from_units(128.0, 0.0, 256.0),
            heading: Heading::from_degrees(90.0),
            tilt_pitch: Tilt::default(),
            tilt_roll: Tilt::default(),
            clip: ClipTriple {
                clip: 2,
                time: 100,
                at: 0,
            },
            health: Frac8(85),
            ai: AiFlags::default(),
            ai_player: hnet_proto::snapshot::NO_AI_PLAYER,
            scale: Scale::ONE,
        };
        if let Err(e) = host.session_mut().spawn(42, Ref(1), 0, creature) {
            panic!("spawn: {e}");
        }
        if let Err(e) = host.session_mut().set_world(WorldState {
            time_of_day: TimeOfDay::Dawn,
            wind_speed: 10,
            rain: Frac8(192),
            cover: Frac8(128),
            fog: Frac8(128),
            clouds_speed: 256,
            ..Default::default()
        }) {
            panic!("set_world: {e}");
        }

        // Step in 10ms ticks until observer is hunting and receives puppet + world.
        for _ in 0..150 {
            clock.advance_ms(10);
            if let Err(e) = host.update() {
                panic!("host update: {e}");
            }
            while host.poll_event().is_some() {}
            if let Err(e) = observer.step(&mut base.hunt.herd, &base.terrain, &species_ids) {
                panic!("observer step: {e}");
            }
            host.flush();
        }

        assert_eq!(*observer.state(), ObserverState::Hunting);
        assert_eq!(base.hunt.herd.chars.len(), 1);
        let ch = &base.hunt.herd.chars[0];
        assert!(ch.puppet);
        assert_eq!(ch.ctype, 1);
        assert_eq!(ch.phase, 2);
        assert_eq!(ch.health, 85);
        let Some(world) = observer.world() else {
            panic!("expected world view");
        };
        assert_eq!(world.time_of_day, TimeOfDay::Dawn);
        assert!(world.rain > 0.7);
        assert!(world.fog > 0.45);

        // Despawn creature 42 and pump until removed.
        if let Err(e) = host.session_mut().despawn(42, DespawnReason::LeftMap) {
            panic!("despawn: {e}");
        }
        for _ in 0..50 {
            clock.advance_ms(10);
            if let Err(e) = host.update() {
                panic!("host update: {e}");
            }
            while host.poll_event().is_some() {}
            if let Err(e) = observer.step(&mut base.hunt.herd, &base.terrain, &species_ids) {
                panic!("observer step: {e}");
            }
            host.flush();
        }
        assert!(base.hunt.herd.chars.is_empty());
    }
}
