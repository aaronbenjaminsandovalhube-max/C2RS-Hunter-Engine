//! Authoritative multiplayer host adapter (P10).
//!
//! Drives [`hnet::session::Host`] for Classic (`c2`, `Engine::Classic`) and
//! `dinohunter-apk` (`Engine::Hd`) sessions, builds [`DropPoint`]s and extraction
//! zones from `_WORLD.TXT` ([`c2_formats::world::World`]), applies map-group
//! lobby rules from `_DHC.TXT` ([`c2_formats::dhc::Dhc`]), syncs C2RS
//! `Hunt::herd` creatures and weather to the host, records local hunter
//! pose/shots/kills/evacuation, and tracks remote hunters.
//!
//! Never logs peer IP addresses.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::net::{SocketAddr, UdpSocket};

use c2_core::area::{Area, TimeOfDay};
use c2_core::dino::Character;
use c2_core::frame::{
    creature_yaw, hunter_alpha, hunter_beta, hunter_pitch, hunter_yaw, local, shared,
};
use c2_core::game::{GameEvent, Hunt, KNIFE_WEAPON, RESPAWN_SHIELD_MS};
use c2_core::trace::Hit;
use c2_formats::dhc::Dhc;
use c2_formats::world::World;
use hnet::authority::{AcceptedShot, CreatureHit, KillReport, Settled, SpeciesRules, WeaponRules};
use hnet::clock::{Clock, RealClock};
use hnet::session::data::set_hash;
use hnet::session::{
    EquipmentRefs, Host, HostConfig, HostEvent, HostPhase, HostSession, SessionData,
};
use hnet::socket::DatagramSocket;
use hnet_mods::{ModSettings, SessionModEntry, SetHash};
use hnet_proto::clip::ClipTriple;
use hnet_proto::figure::FIGURE_LENGTHS;
use hnet_proto::ground::{Ground, Rule};
use hnet_proto::msg::{
    Ammo, Call, CreatureFlags, CreatureLife, DespawnReason, DropPoint, HunterKilled, IdKind,
    IdTable, Impact, ImpactTarget, Kill, LifeCause, LobbySettings, Message, Shot, ShotSeen, Zone,
};
use hnet_proto::rules::base_species;
use hnet_proto::snapshot::{
    AiFlags, CreatureEntry, FogVolume, Water, WeatherTarget, WorldState, NO_AI_PLAYER,
};
use hnet_proto::types::{
    Engine, Frac8, Heading, Life, Pitch, Pos, Reason, Ref, Scale, Tilt, Time32,
    TimeOfDay as NetTimeOfDay,
};

use crate::extraction::exit_step_for;
use crate::hunter::{hunter_entry_from_hunt, RemoteHunter};
use crate::respawn::{respawn_wait_ms, Respawn};
use crate::Error;

/// Host player wire id (`0`).
pub const HOST_PLAYER_ID: u8 = 0;

/// Base game ruleset for a hosted session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostBaseKind {
    /// Classic PC (`c2`, `Engine::Classic`, ground/clip `Rule::P`).
    Classic,
    /// Mobile Dinosaur Hunter (`dinohunter-apk`, `Engine::Hd`, ground/clip `Rule::M`).
    DinoHunterApk,
    /// Custom or test game ruleset.
    Custom {
        game_id: String,
        engine: Engine,
        rule: Rule,
    },
}

impl HostBaseKind {
    /// Wire `game_id` string.
    pub fn game_id(&self) -> &str {
        match self {
            Self::Classic => "c2",
            Self::DinoHunterApk => "dinohunter-apk",
            Self::Custom { game_id, .. } => game_id.as_str(),
        }
    }

    /// Wire [`Engine`] identifier.
    pub fn engine(&self) -> Engine {
        match self {
            Self::Classic => Engine::Classic,
            Self::DinoHunterApk => Engine::Hd,
            Self::Custom { engine, .. } => *engine,
        }
    }

    /// Ground and clip-length [`Rule`].
    pub fn rule(&self) -> Rule {
        match self {
            Self::Classic => Rule::P,
            Self::DinoHunterApk => Rule::M,
            Self::Custom { rule, .. } => *rule,
        }
    }

    /// Resolves a [`HostBaseKind`] from a wire `game_id` string (such as one
    /// read from `from-apk.txt` or `scripts::game_id`).
    pub fn from_game_id(game_id: &str) -> Self {
        match game_id {
            "c2" => Self::Classic,
            "dinohunter-apk" => Self::DinoHunterApk,
            "iceage-apk" => Self::Custom {
                game_id: "iceage-apk".to_owned(),
                engine: Engine::Hd,
                rule: Rule::M,
            },
            "iceage-pc" => Self::Custom {
                game_id: "iceage-pc".to_owned(),
                engine: Engine::Classic,
                rule: Rule::P,
            },
            other => Self::Custom {
                game_id: other.to_owned(),
                engine: Engine::Classic,
                rule: Rule::P,
            },
        }
    }
}

/// Configuration for opening a [`HostAdapter`].
#[derive(Clone, Debug)]
pub struct HostAdapterConfig {
    /// Session name shown in discovery and `SESSION_INFO`.
    pub session_name: String,
    /// Host player name shown in the roster.
    pub host_name: String,
    /// Base game kind (`Classic`, `DinoHunterApk`, or `Custom`).
    pub base: HostBaseKind,
    /// Engine version string sent in `HELLO` / `SESSION_INFO`.
    pub engine_version: String,
    /// SHA-256 of the base game file.
    pub base_hash: [u8; 32],
    /// Maximum players (`2..=16`, host included).
    pub max_players: u8,
    /// Optional session password.
    pub password: Option<String>,
    /// Answer LAN `DISCOVER` probes.
    pub lan_visible: bool,
    /// Restrict connections to LAN/loopback addresses.
    pub lan_only: bool,
    /// Host plays as an observer rather than a hunter.
    pub host_observer: bool,
    /// Allow joining observers.
    pub observers: bool,
    /// Session ID table (maps, species, weapons, equipment).
    pub ids: IdTable,
    /// Optional initial lobby settings (`None` uses `hnet`'s default lobby).
    pub lobby: Option<LobbySettings>,
    /// Authority species rules keyed by `Ref`.
    pub species_rules: BTreeMap<Ref, SpeciesRules>,
    /// Authority weapon rules keyed by `Ref`.
    pub weapon_rules: BTreeMap<Ref, WeaponRules>,
    /// Equipment refs recognized by the authority.
    pub equipment: EquipmentRefs,
    /// Optional stand-in AI species ids.
    pub stand_ins: Vec<String>,
    /// Host mod policy settings.
    pub mod_settings: ModSettings,
    /// Session mod list in load order.
    pub mods: Vec<SessionModEntry>,
}

impl HostAdapterConfig {
    /// Builds a Classic (`c2`, `Engine::Classic`, `Rule::P`) host configuration.
    pub fn classic(
        session_name: &str,
        host_name: &str,
        engine_version: &str,
        base_hash: [u8; 32],
        ids: IdTable,
    ) -> Self {
        Self::with_base(
            session_name,
            host_name,
            HostBaseKind::Classic,
            engine_version,
            base_hash,
            ids,
        )
    }

    /// Builds a `dinohunter-apk` (`Engine::Hd`, `Rule::M`) host configuration,
    /// automatically filling `DhSpecies` score/weight rules for known `dh:` species.
    pub fn dinohunter_apk(
        session_name: &str,
        host_name: &str,
        engine_version: &str,
        base_hash: [u8; 32],
        ids: IdTable,
    ) -> Self {
        let mut cfg = Self::with_base(
            session_name,
            host_name,
            HostBaseKind::DinoHunterApk,
            engine_version,
            base_hash,
            ids,
        );
        for (i, entry) in cfg.ids.entries.iter().enumerate() {
            if entry.kind == IdKind::Species {
                if let Some(score) = base_species("dinohunter-apk", entry.id.as_str()) {
                    cfg.species_rules
                        .entry(Ref(i as u16))
                        .or_default()
                        .score
                        .get_or_insert(*score);
                }
            }
        }
        cfg
    }

    /// Builds a host configuration for the given [`HostBaseKind`].
    pub fn with_base(
        session_name: &str,
        host_name: &str,
        base: HostBaseKind,
        engine_version: &str,
        base_hash: [u8; 32],
        ids: IdTable,
    ) -> Self {
        Self {
            session_name: session_name.to_owned(),
            host_name: host_name.to_owned(),
            base,
            engine_version: engine_version.to_owned(),
            base_hash,
            max_players: 8,
            password: None,
            lan_visible: true,
            lan_only: false,
            host_observer: false,
            observers: true,
            ids,
            lobby: None,
            species_rules: BTreeMap::new(),
            weapon_rules: BTreeMap::new(),
            equipment: EquipmentRefs::default(),
            stand_ins: Vec::new(),
            mod_settings: ModSettings::default(),
            mods: Vec::new(),
        }
    }

    fn into_hnet_config(self) -> HostConfig {
        let data = SessionData {
            game_id: self.base.game_id().to_owned(),
            base_hash: self.base_hash,
            engine: self.base.engine(),
            engine_version: self.engine_version,
            mod_settings: self.mod_settings,
            mods: self.mods,
        };
        let mut cfg = HostConfig::new(&self.session_name, &self.host_name, data, self.ids);
        cfg.max_players = self.max_players;
        cfg.password = self.password;
        cfg.lan_visible = self.lan_visible;
        cfg.lan_only = self.lan_only;
        cfg.host_observer = self.host_observer;
        cfg.observers = self.observers;
        cfg.lobby = self.lobby;
        cfg.species = self.species_rules;
        cfg.weapons = self.weapon_rules;
        cfg.equipment = self.equipment;
        cfg.stand_ins = self.stand_ins;
        cfg
    }
}

/// Drop points and extraction points resolved from `_WORLD.TXT` for a map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapDropPlan {
    /// Per-player drop points for `HUNT_START`.
    pub drops: Vec<DropPoint>,
    /// Extraction positions in shared wire coordinates.
    pub extractions: Vec<Pos>,
    /// Whether extraction is restricted to `extractions` (`fixed_exit` in `_WORLD.TXT`).
    pub fixed_exit: bool,
}

impl MapDropPlan {
    /// Returns `true` if a hunter at local C2RS `pos` is allowed to extract
    /// (always `true` when `!self.fixed_exit` or `self.extractions.is_empty()`).
    pub fn can_extract_at(&self, pos_local: [f32; 3], radius_units: f32) -> bool {
        if !self.fixed_exit || self.extractions.is_empty() {
            return true;
        }
        let s = shared(pos_local);
        let r_sq = f64::from(radius_units) * f64::from(radius_units);
        self.extractions.iter().any(|ex| {
            let eu = ex.to_units();
            let dx = s[0] - f64::from(eu[0]);
            let dz = s[2] - f64::from(eu[2]);
            dx * dx + dz * dz <= r_sq
        })
    }
}

fn cell_to_shared_pos(cell: [f32; 2], ground: &dyn Ground) -> Pos {
    let s = shared([cell[0] * 256.0, 0.0, cell[1] * 256.0]);
    let y = ground.ground(s[0], s[2]);
    Pos::from_units(s[0], f64::from(y), s[2])
}

/// Builds [`MapDropPlan`] from `_WORLD.TXT` (`Area.spawns`, `Area.fixed_start`,
/// `Area.extractions`, `Area.fixed_exit`), falling back to `fallback_local`
/// when `_WORLD.TXT` defines no starts for `map_stem`.
///
/// Without a `fixed_start`, the map's spawn markers are shuffled by `seed` so
/// each hunt starts in different places; players take consecutive markers, so
/// none share one unless there are more players than markers.
pub fn drop_plan_from_world(
    world: &World,
    map_stem: &str,
    ground: &dyn Ground,
    players: &[u8],
    fallback_local: [f32; 3],
    fallback_heading_deg: f32,
    seed: u64,
) -> MapDropPlan {
    let area = world
        .areas
        .iter()
        .find(|a| a.map.trim().eq_ignore_ascii_case(map_stem.trim()));

    let mut drops = Vec::new();
    let heading = Heading::from_degrees(f64::from(fallback_heading_deg));

    let mut spawn_positions: Vec<Pos> = match area {
        Some(a) => {
            if let Some(fixed_id) = &a.fixed_start {
                if let Some(marker) = a
                    .spawns
                    .iter()
                    .find(|m| m.id.trim().eq_ignore_ascii_case(fixed_id.trim()))
                {
                    vec![cell_to_shared_pos(marker.at, ground)]
                } else {
                    a.spawns
                        .iter()
                        .map(|m| cell_to_shared_pos(m.at, ground))
                        .collect()
                }
            } else {
                a.spawns
                    .iter()
                    .map(|m| cell_to_shared_pos(m.at, ground))
                    .collect()
            }
        }
        None => Vec::new(),
    };
    if area.is_some_and(|a| a.fixed_start.is_none()) {
        shuffle(&mut spawn_positions, seed);
    }

    let fallback_s = shared(fallback_local);
    let fallback_y = ground.ground(fallback_s[0], fallback_s[2]);
    let fallback_pos = Pos::from_units(fallback_s[0], f64::from(fallback_y), fallback_s[2]);

    let target_players: Vec<u8> = if players.is_empty() {
        vec![HOST_PLAYER_ID]
    } else {
        players.to_vec()
    };

    for (i, &player) in target_players.iter().enumerate() {
        let pos = if spawn_positions.is_empty() {
            fallback_pos
        } else {
            spawn_positions[i % spawn_positions.len()]
        };
        drops.push(DropPoint {
            player,
            pos,
            heading,
        });
    }

    let (extractions, fixed_exit) = match area {
        Some(a) => (
            a.extractions
                .iter()
                .map(|m| cell_to_shared_pos(m.at, ground))
                .collect(),
            a.fixed_exit,
        ),
        None => (Vec::new(), false),
    };

    MapDropPlan {
        drops,
        extractions,
        fixed_exit,
    }
}

/// Fisher-Yates shuffle driven by a splitmix64 stream seeded with `seed`.
fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut state = seed;
    let mut next = move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    for i in (1..items.len()).rev() {
        let j = (next() % (i as u64 + 1)) as usize;
        items.swap(i, j);
    }
}

fn content_stem(id: &str) -> &str {
    id.split_once(':').map_or(id, |(_, rest)| rest)
}

fn resolve_display_name<'a>(content_id: &'a str, name_map: &'a [(&str, &str)]) -> &'a str {
    name_map
        .iter()
        .find(|(cid, _)| cid.trim().eq_ignore_ascii_case(content_id.trim()))
        .map(|(_, name)| *name)
        .unwrap_or_else(|| content_stem(content_id))
}

fn net_time_index(t: NetTimeOfDay) -> usize {
    match t {
        NetTimeOfDay::Dawn => 0,
        NetTimeOfDay::Day => 1,
        NetTimeOfDay::Night => 2,
    }
}

fn net_time_from_index(i: usize) -> Option<NetTimeOfDay> {
    match i {
        0 => Some(NetTimeOfDay::Dawn),
        1 => Some(NetTimeOfDay::Day),
        2 => Some(NetTimeOfDay::Night),
        _ => None,
    }
}

/// Applies `_DHC.TXT` island and map-group exclusivity rules to `lobby` for `map_stem`.
///
/// Filters `lobby.species`, `lobby.weapons`, and `lobby.equipment` against
/// `dhc.island(map_stem)` (which holds both per-island lists and map-group hidden
/// exclusives), and adjusts `lobby.time_of_day` if the current time is disallowed.
pub fn apply_map_group_lobby_rules(
    dhc: &Dhc,
    map_stem: &str,
    ids: &IdTable,
    lobby: &mut LobbySettings,
    species_names: &[(&str, &str)],
    weapon_names: &[(&str, &str)],
    equipment_names: &[(&str, &str)],
) {
    let Some(island) = dhc.island(map_stem) else {
        return;
    };

    lobby.species.retain(|&r| {
        ids.get(r).is_some_and(|e| {
            let name = resolve_display_name(e.id.as_str(), species_names);
            island.allows_animal(name) || island.allows_animal(e.id.as_str())
        })
    });

    lobby.weapons.retain(|&r| {
        ids.get(r).is_some_and(|e| {
            let name = resolve_display_name(e.id.as_str(), weapon_names);
            island.allows_weapon(name) || island.allows_weapon(e.id.as_str())
        })
    });

    lobby.equipment.retain(|&r| {
        ids.get(r).is_some_and(|e| {
            let name = resolve_display_name(e.id.as_str(), equipment_names);
            island.allows_equipment(name) || island.allows_equipment(e.id.as_str())
        })
    });

    if !island.allows_time(net_time_index(lobby.time_of_day)) {
        if let Some(allowed) = (0..3).find(|&t| island.allows_time(t)) {
            if let Some(t) = net_time_from_index(allowed) {
                lobby.time_of_day = t;
            }
        }
    }
}

/// Returns the map `Ref`s in `ids` that belong to the same map group as `map_stem`
/// (or all maps in `ids` if `map_stem` is not in any named map group).
pub fn map_group_map_refs(dhc: &Dhc, map_stem: &str, ids: &IdTable) -> Vec<Ref> {
    let group = dhc.group_of(map_stem);
    ids.entries
        .iter()
        .enumerate()
        .filter(|(_, e)| e.kind == IdKind::Map)
        .filter(|(_, e)| match group {
            Some(g) => g.has(content_stem(e.id.as_str())) || g.has(e.id.as_str()),
            None => true,
        })
        .map(|(i, _)| Ref(i as u16))
        .collect()
}

/// Events drained during a single [`HostAdapter::step`] call.
#[derive(Clone, Debug, Default)]
pub struct HostStepOutput {
    /// Players who joined or reconnected this step (`(player, reconnected)`).
    pub joined: Vec<(u8, bool)>,
    /// Players who left this step (`(player, reason)`).
    pub left: Vec<(u8, Reason)>,
    /// Remote hunter shots accepted by the authority (`(player, seen, hits)`).
    pub shots: Vec<(u8, ShotSeen, Vec<CreatureHit>)>,
    /// Host's own accepted shots this step.
    pub host_shots: Vec<AcceptedShot>,
    /// Confirmed creature kills (`(Kill, host_trophy_check)`).
    pub kills: Vec<(Kill, hnet::authority::KillCheck)>,
    /// Settled trophies for the host player.
    pub trophies: Vec<Settled>,
    /// Whether `HuntRunning` fired this step.
    pub hunt_running: bool,
    /// Hunt id if `HuntEnded` fired this step.
    pub hunt_ended: Option<u8>,
    /// Chat lines `(player, time, text)` received this step.
    pub chat: Vec<(u8, Time32, String)>,
    /// Hunter life changes of remote players this step.
    pub hunter_life: Vec<(u8, Life, LifeCause)>,
    /// Remote hunters' actions this step.
    pub actions: Vec<hnet_proto::msg::HunterAction>,
    /// Remote hunters' calls this step.
    pub calls: Vec<hnet_proto::msg::Call>,
    /// Supply drops called this step.
    pub supply_drops: Vec<hnet_proto::msg::SupplyDrop>,
    /// The hunt's end (reason, length, results), if it ended this step.
    pub hunt_end: Option<hnet_proto::msg::HuntEnd>,
}

impl HostStepOutput {
    /// What this step's output means for the view, as [`SessionEvent`]s.
    pub fn session_events(&self) -> Vec<crate::feed::SessionEvent> {
        use crate::feed::SessionEvent as E;
        let mut v = Vec::new();
        v.extend(self.joined.iter().map(|&(player, _)| E::Roster {
            player,
            joined: true,
        }));
        v.extend(self.left.iter().map(|&(player, _)| E::Roster {
            player,
            joined: false,
        }));
        v.extend(self.kills.iter().map(|(k, _)| E::Kill(*k)));
        v.extend(self.hunter_life.iter().map(|&(player, state, cause)| {
            E::HunterLife(hnet_proto::msg::HunterLife {
                hunt: 0,
                player,
                state,
                cause,
                pos: Pos::from_units(0.0, 0.0, 0.0),
                heading: Heading::from_degrees(0.0),
                time: 0,
            })
        }));
        v.extend(self.actions.iter().map(|a| E::Action(*a)));
        v.extend(self.calls.iter().map(|c| E::Call(*c)));
        v.extend(self.supply_drops.iter().map(|s| E::SupplyDrop(*s)));
        v.extend(self.hunt_end.iter().map(|e| E::HuntEnd(e.clone())));
        v
    }
}

/// Type-erased [`HostAdapter`] usable with either real UDP sockets or virtual links.
pub type BoxedHostAdapter = HostAdapter<Box<dyn DatagramSocket>, Box<dyn Clock>>;

/// Authoritative host adapter driving [`Host<S, C>`] against C2RS `Hunt` and `Area`.
pub struct HostAdapter<S: DatagramSocket, C: Clock> {
    host: Host<S, C>,
    base: HostBaseKind,
    spawned_creatures: BTreeSet<u16>,
    remote_hunters: Vec<RemoteHunter>,
    last_fired_weapon: Option<usize>,
    /// Cached `ctype -> Ref` lookup into `ids.entries`.
    ctype_refs: Vec<Option<Option<Ref>>>,
    /// Last `WorldState` sent via `set_world` to skip redundant updates/allocations.
    last_world_state: Option<WorldState>,
    /// Scratch buffers reused across `sync_herd` ticks.
    active_ids_scratch: BTreeSet<u16>,
    removed_scratch: Vec<u16>,
    /// Set once the caller picks the host's loadout, so the lobby default no longer replaces it.
    loadout_chosen: bool,
    /// When each remote hunter's death was last announced, so a creature
    /// striking again before the client reports it dead does not repeat it.
    kill_sent: BTreeMap<u8, Time32>,
    /// Where the host player re-enters after a death, and when to ask.
    respawn: Respawn,
    /// Remote hunters seen dead, awaiting their respawn.
    died: BTreeSet<u8>,
    /// Until when (session ms) a respawned remote hunter cannot be struck.
    shield_until: BTreeMap<u8, Time32>,
    /// The life each remote hunter had at the last refresh.
    last_life: BTreeMap<u8, Life>,
    /// Each remote hunter's figure clip, from its states and shots.
    figures: crate::host_figures::HostFigures,
}

impl<S: DatagramSocket, C: Clock> HostAdapter<S, C> {
    /// Opens a host session over `socket` and `clock`.
    pub fn open(config: HostAdapterConfig, socket: S, clock: C) -> Result<Self, Error> {
        let base = config.base.clone();
        let host = Host::open(config.into_hnet_config(), socket, clock)?;
        Ok(Self {
            host,
            base,
            spawned_creatures: BTreeSet::new(),
            remote_hunters: Vec::new(),
            last_fired_weapon: None,
            ctype_refs: Vec::new(),
            last_world_state: None,
            active_ids_scratch: BTreeSet::new(),
            removed_scratch: Vec::new(),
            loadout_chosen: false,
            kill_sent: BTreeMap::new(),
            respawn: Respawn::default(),
            died: BTreeSet::new(),
            shield_until: BTreeMap::new(),
            last_life: BTreeMap::new(),
            figures: Default::default(),
        })
    }

    /// Installs the shared-protocol ground evaluator on the host authority.
    pub fn set_ground(&mut self, ground: Box<dyn Ground>) {
        self.host.session_mut().set_ground(ground);
    }

    /// Returns the session's `hs1:` set hash.
    pub fn set_hash(&self) -> Option<SetHash> {
        let h = self.host.session().set_hash();
        set_hash(&h)
    }

    /// Returns the kept own mods reported by `player` in `JOIN_REPORT`.
    pub fn player_mods(&self, player: u8) -> &[hnet_proto::msg::OwnMod] {
        self.host.session().player_mods(player)
    }

    /// Updates the lobby settings while in [`HostPhase::Lobby`].
    pub fn set_lobby(&mut self, settings: LobbySettings) -> Result<(), Error> {
        self.host
            .session_mut()
            .set_lobby(settings)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Applies `_DHC.TXT` island/map-group rules to the current lobby for `map_stem`.
    pub fn apply_map_group_rules(
        &mut self,
        dhc: &Dhc,
        map_stem: &str,
        species_names: &[(&str, &str)],
        weapon_names: &[(&str, &str)],
        equipment_names: &[(&str, &str)],
    ) -> Result<(), Error> {
        let mut lobby = self.host.session().lobby().clone();
        let ids = self.host.session().ids().clone();
        apply_map_group_lobby_rules(
            dhc,
            map_stem,
            &ids,
            &mut lobby,
            species_names,
            weapon_names,
            equipment_names,
        );
        self.set_lobby(lobby)
    }

    /// Sets the host player's loadout in the lobby.
    pub fn set_loadout(&mut self, weapons: &[Ref], equipment: &[Ref]) -> Result<(), Error> {
        self.loadout_chosen = true;
        self.host
            .session_mut()
            .set_loadout(weapons, equipment)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Gives the host player the lobby's allowed weapons and equipment, within the lobby maxima, unless
    /// [`HostAdapter::set_loadout`] picked its own. The authority accepts the host player's shots only
    /// with a weapon of its loadout.
    fn apply_default_loadout(&mut self) {
        if self.loadout_chosen {
            return;
        }
        let lobby = self.host.session().lobby();
        let weapons: Vec<Ref> = lobby
            .weapons
            .iter()
            .copied()
            .take(usize::from(lobby.max_weapons))
            .collect();
        let equipment: Vec<Ref> = lobby
            .equipment
            .iter()
            .copied()
            .take(usize::from(lobby.max_equipment))
            .collect();
        if let Err(e) = self.host.session_mut().set_loadout(&weapons, &equipment) {
            tracing::warn!("default host loadout not applied: {e}");
        }
    }

    /// Starts a hunt with `drops` and `required` refs and marks the host loaded.
    pub fn start_hunt(&mut self, drops: &[DropPoint], required: &[Ref]) -> Result<u8, Error> {
        self.spawned_creatures.clear();
        self.apply_default_loadout();
        let hunt_id = self
            .host
            .session_mut()
            .start_hunt(drops, required)
            .map_err(|e| Error::Session(e.to_string()))?;
        self.host
            .session_mut()
            .hunt_loaded()
            .map_err(|e| Error::Session(e.to_string()))?;
        Ok(hunt_id)
    }

    /// Ends the active hunt and returns everyone to the lobby.
    pub fn end_hunt(&mut self) -> Result<(), Error> {
        self.spawned_creatures.clear();
        self.host
            .session_mut()
            .end_hunt()
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Reports a creature kill to the host authority and broadcasts `KILL`.
    pub fn report_kill(&mut self, report: KillReport) -> Result<Kill, Error> {
        self.host
            .session_mut()
            .kill(report)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Transitions the host hunter's life state (e.g. `Alive`, `Evacuating`, `Evacuated`).
    pub fn set_local_life(&mut self, life: Life, cause: LifeCause) -> Result<(), Error> {
        self.host
            .session_mut()
            .set_local_life(life, cause)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Requests evacuation for the host hunter (`Life::Evacuating`).
    pub fn evacuate(&mut self) -> Result<(), Error> {
        self.set_local_life(Life::Evacuating, LifeCause::Survived)
    }

    /// Completes evacuation for the host hunter (`Life::Evacuated`).
    pub fn complete_evacuation(&mut self) -> Result<(), Error> {
        self.set_local_life(Life::Evacuated, LifeCause::Survived)
    }

    /// Sends a chat line from the host player to all connected clients.
    pub fn chat(&mut self, line: &str) -> Result<(), Error> {
        self.host
            .chat(line)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Sends a system notice (`player = 0xFE`) to all connected clients.
    pub fn notice(&mut self, line: &str) -> Result<(), Error> {
        self.host
            .notice(line)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Mutes or unmutes `player`.
    pub fn mute(&mut self, player: u8, muted: bool) -> Result<(), Error> {
        self.host
            .mute(player, muted)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Polls pending [`HostEvent`]s without stepping world or creature state (used in lobby).
    pub fn step_lobby(&mut self) -> Result<HostStepOutput, Error> {
        self.host.update()?;
        let out = self.poll_events();
        self.host.flush();
        Ok(out)
    }

    fn poll_events(&mut self) -> HostStepOutput {
        let mut out = HostStepOutput::default();
        while let Some(ev) = self.host.poll_event() {
            match ev {
                HostEvent::PlayerJoined {
                    player,
                    reconnected,
                } => {
                    out.joined.push((player, reconnected));
                }
                HostEvent::PlayerLeft { player, reason } => {
                    self.figures.forget(player);
                    out.left.push((player, reason));
                }
                HostEvent::Shot { player, seen, hits } => {
                    self.figures.shot(player, seen.fire_time);
                    out.shots.push((player, seen, hits));
                }
                HostEvent::Kill { kill, check } => {
                    out.kills.push((kill, check));
                }
                HostEvent::Trophies(settled) => {
                    out.trophies.push(settled);
                }
                HostEvent::HuntRunning { .. } => {
                    out.hunt_running = true;
                }
                HostEvent::HuntEnded {
                    hunt: id,
                    reason,
                    hunt_time,
                    results,
                } => {
                    self.spawned_creatures.clear();
                    out.hunt_ended = Some(id);
                    out.hunt_end = Some(hnet_proto::msg::HuntEnd {
                        hunt: id,
                        reason,
                        hunt_time,
                        results,
                    });
                }
                HostEvent::HunterLife {
                    player,
                    life,
                    cause,
                } => {
                    if player != HOST_PLAYER_ID {
                        out.hunter_life.push((player, life, cause));
                    }
                }
                HostEvent::Action(a) => out.actions.push(a),
                HostEvent::Call(c) => out.calls.push(c),
                HostEvent::SupplyDrop(s) => out.supply_drops.push(s),
                HostEvent::Chat { player, time, text } => {
                    out.chat.push((player, time, text));
                }
                _ => {}
            }
        }
        out
    }

    /// Steps the host once: receives packets, drains `HostEvent`s, syncs `hunt.herd`
    /// creatures, weather, local hunter pose/shots/events, updates `remote_hunters`,
    /// and flushes outgoing packets.
    pub fn step(
        &mut self,
        hunt: &mut Hunt,
        area: &Area,
        events: &[GameEvent],
        species_ids: &[&str],
        weapon_refs: &[Ref],
        call_refs: &[Ref],
    ) -> Result<HostStepOutput, Error> {
        self.host.update()?;
        let mut out = self.poll_events();

        let phase = self.host.session().phase();
        if matches!(phase, HostPhase::Loading | HostPhase::Hunting) {
            self.sync_world(hunt, area)?;
            self.sync_herd(hunt, species_ids)?;
            self.sync_local_hunter(hunt, weapon_refs)?;
            self.send_local_events(hunt, events, weapon_refs, call_refs, &mut out)?;
            self.refresh_remote_hunters();
        } else {
            self.remote_hunters.clear();
            self.died.clear();
            self.shield_until.clear();
            self.last_life.clear();
            self.figures.clear();
        }

        self.host.flush();
        Ok(out)
    }

    fn sync_world(&mut self, hunt: &Hunt, area: &Area) -> Result<(), Error> {
        let time_of_day = match area.time {
            TimeOfDay::Dusk => NetTimeOfDay::Dawn,
            TimeOfDay::Day => NetTimeOfDay::Day,
            TimeOfDay::Night => NetTimeOfDay::Night,
        };
        let wind_deg = hunter_yaw(hunt.wind.alpha);
        let wind_toward = Heading::from_degrees(wind_deg);
        let wind_speed = (hunt.wind.speed * 2.0).clamp(0.0, 255.0) as u8;
        let snow = area
            .snow
            .as_ref()
            .map_or(0, |s| (s.dens.max(0) * 128 / 2000).clamp(1, 255) as u8);
        let view_distance = if hunt.opts.view_r > 0 {
            (hunt.opts.view_r * 16).clamp(32, 3648) as u16
        } else {
            0
        };

        if let Some(prev) = &self.last_world_state {
            let scalars_match = prev.time_of_day == time_of_day
                && prev.wind_toward == wind_toward
                && prev.wind_speed == wind_speed
                && prev.snow == Frac8(snow)
                && prev.view_distance == view_distance;
            if scalars_match {
                let fogs_match = match hunt.fogs.as_ref() {
                    Some(fogs) => {
                        let count = fogs.len().min(32);
                        prev.fog_volumes.len() == count
                            && fogs.iter().take(32).enumerate().zip(&prev.fog_volumes).all(
                                |((i, &(y_begin, poisonous)), p)| {
                                    p.index == (i + 1) as u8
                                        && p.altitude == (y_begin * 16.0).round() as i32
                                        && p.poisonous == poisonous
                                },
                            )
                    }
                    None => prev.fog_volumes.is_empty(),
                };
                let waters_match = prev.waters.len() == area.rsc.waters.len().min(32)
                    && area
                        .rsc
                        .waters
                        .iter()
                        .take(32)
                        .enumerate()
                        .zip(&prev.waters)
                        .all(|((i, w), p)| {
                            let rgb = w.fog_rgb as u32;
                            p.index == (i + 1) as u8
                                && p.rgb
                                    == [
                                        ((rgb >> 16) & 0xff) as u8,
                                        ((rgb >> 8) & 0xff) as u8,
                                        (rgb & 0xff) as u8,
                                    ]
                                && p.opacity
                                    == Frac8((w.transp.clamp(0.0, 1.0) * 255.0).round() as u8)
                        });
                if fogs_match && waters_match {
                    return Ok(());
                }
            }
        }

        let fog_volumes = hunt
            .fogs
            .as_ref()
            .map(|fogs| {
                fogs.iter()
                    .take(32)
                    .enumerate()
                    .map(|(i, &(y_begin, poisonous))| FogVolume {
                        index: (i + 1) as u8,
                        altitude: (y_begin * 16.0).round() as i32,
                        poisonous,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let waters = area
            .rsc
            .waters
            .iter()
            .take(32)
            .enumerate()
            .map(|(i, w)| {
                let rgb = w.fog_rgb as u32;
                Water {
                    index: (i + 1) as u8,
                    rgb: [
                        ((rgb >> 16) & 0xff) as u8,
                        ((rgb >> 8) & 0xff) as u8,
                        (rgb & 0xff) as u8,
                    ],
                    opacity: Frac8((w.transp.clamp(0.0, 1.0) * 255.0).round() as u8),
                }
            })
            .collect();
        let state = WorldState {
            time_of_day,
            wind_toward,
            wind_speed,
            rain: Frac8(0),
            snow: Frac8(snow),
            cover: Frac8(0),
            fog: Frac8(0),
            lightning: 0,
            fog_override: None,
            color_override: None,
            view_distance,
            clouds_speed: 256,
            fog_volumes,
            waters,
            preset: 255,
            fade_left: 0,
            target: WeatherTarget::default(),
        };
        self.host
            .session_mut()
            .set_world(state.clone())
            .map_err(|e| Error::Session(e.to_string()))?;
        self.last_world_state = Some(state);
        Ok(())
    }

    fn sync_herd(&mut self, hunt: &mut Hunt, species_ids: &[&str]) -> Result<(), Error> {
        self.active_ids_scratch.clear();
        let now_ms = self.host.session().session_time();

        for idx in 0..hunt.herd.chars.len() {
            if hunt.herd.chars[idx].puppet {
                continue;
            }
            let ctype = hunt.herd.chars[idx].ctype;
            let Some(species_id) = species_ids.get(ctype).copied() else {
                continue;
            };
            let Some(species_ref) = self.cached_species_ref(ctype, species_id) else {
                continue;
            };
            let uid = hunt.herd.uid_of(idx);
            let Ok(wire_id) = u16::try_from(uid) else {
                continue;
            };
            if wire_id == 0 {
                continue;
            }
            self.active_ids_scratch.insert(wire_id);
            let entry = creature_entry_from_character(&hunt.herd.chars[idx], now_ms);

            if self.spawned_creatures.contains(&wire_id) {
                self.host
                    .session_mut()
                    .update_creature(wire_id, entry)
                    .map_err(|e| Error::Session(e.to_string()))?;
            } else {
                self.host
                    .session_mut()
                    .spawn(wire_id, species_ref, 0, entry)
                    .map_err(|e| Error::Session(e.to_string()))?;
                self.spawned_creatures.insert(wire_id);
            }
        }

        self.removed_scratch.clear();
        self.removed_scratch.extend(
            self.spawned_creatures
                .difference(&self.active_ids_scratch)
                .copied(),
        );
        for i in 0..self.removed_scratch.len() {
            let id = self.removed_scratch[i];
            self.host
                .session_mut()
                .despawn(id, DespawnReason::BodyCleanup)
                .map_err(|e| Error::Session(e.to_string()))?;
            self.spawned_creatures.remove(&id);
        }
        Ok(())
    }

    fn local_life(&self) -> Life {
        self.host
            .session()
            .player(HOST_PLAYER_ID)
            .map_or(Life::Alive, |info| info.life)
    }

    /// Sets where the host player re-enters after dying: its original drop point
    /// (C2RS local coordinates).
    pub fn set_respawn_point(&mut self, pos: [f32; 3]) {
        self.respawn.set_point(pos);
    }

    /// Whether the dead host player must still wait for its respawn: the hunt does
    /// not restart until the host's own life is `Arriving`.
    pub fn respawn_held(&self) -> bool {
        self.local_life() != Life::Arriving
    }

    /// Drives the host player's life after a death (`Dead -> Spectating ->
    /// Arriving -> Alive`); `hnet` allows `Arriving` after the lobby's respawn delay.
    fn drive_local_life(&mut self, hunt: &Hunt, current: Life) {
        let session = self.host.session_mut();
        match current {
            Life::Arriving if hunt.death.is_none() => {
                let _ = session.set_local_life(Life::Alive, LifeCause::None);
            }
            Life::Dead if hunt.death.is_some() => {
                let _ = session.set_local_life(Life::Spectating, LifeCause::None);
            }
            Life::Alive | Life::Evacuating if hunt.death.is_none() => {
                for _ in 0..2 {
                    let now = session
                        .player(HOST_PLAYER_ID)
                        .map_or(Life::Alive, |info| info.life);
                    let Some(next) = exit_step_for(hunt, now) else {
                        break;
                    };
                    let _ = session.set_local_life(next, LifeCause::Survived);
                }
            }
            Life::Spectating => {
                let wait = respawn_wait_ms(session.lobby());
                if self.respawn.due(hunt.death.map(|d| d.time), wait) {
                    let _ = self
                        .host
                        .session_mut()
                        .set_local_life(Life::Arriving, LifeCause::Respawn);
                }
            }
            _ => {}
        }
    }

    fn sync_local_hunter(&mut self, hunt: &Hunt, weapon_refs: &[Ref]) -> Result<(), Error> {
        let current_life = self
            .host
            .session()
            .player(HOST_PLAYER_ID)
            .map_or(Life::Alive, |info| info.life);

        self.drive_local_life(hunt, current_life);

        let life = if hunt.death.is_some() {
            match self.local_life() {
                Life::Spectating | Life::Arriving => self.local_life(),
                _ => Life::Dead,
            }
        } else {
            match self.local_life() {
                life @ (Life::Evacuating | Life::Evacuated) => life,
                _ => Life::Alive,
            }
        };
        let entry = hunter_entry_from_hunt(hunt, weapon_refs, life);
        self.host
            .session_mut()
            .set_local_hunter(entry)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// A creature struck remote hunter `other` (an index of the list the
    /// tick's AI saw): HUNTER_KILLED tells the victim's game to run the death.
    fn announce_hunter_killed(&mut self, hunt: &Hunt, other: usize, killer: usize, now: Time32) {
        let Some(rh) = self.remote_hunters.get(other) else {
            return;
        };
        let player = rh.player;
        if rh.life != Life::Alive {
            return;
        }
        if self
            .shield_until
            .get(&player)
            .is_some_and(|&until| now.wrapping_sub(until) > u32::MAX / 2)
        {
            return;
        }
        if self
            .kill_sent
            .get(&player)
            .is_some_and(|t| now.wrapping_sub(*t) < 3000)
        {
            return;
        }
        let s = shared(rh.pos);
        let killer = hunt
            .herd
            .chars
            .get(killer)
            .filter(|c| !c.puppet)
            .and_then(|c| u16::try_from(c.uid()).ok())
            .unwrap_or(0);
        let sent = self.host.session_mut().hunter_killed(HunterKilled {
            hunt: 0,
            victim: player,
            killer,
            kill_clip: 0xFF,
            at: Pos::from_units(s[0], s[1], s[2]),
            time: now,
        });
        if sent.is_ok() {
            self.kill_sent.insert(player, now);
        }
    }

    fn send_local_events(
        &mut self,
        hunt: &mut Hunt,
        events: &[GameEvent],
        weapon_refs: &[Ref],
        call_refs: &[Ref],
        out: &mut HostStepOutput,
    ) -> Result<(), Error> {
        let mut fired_weapon: Option<usize> = None;
        let mut impacts: Vec<Impact> = Vec::new();
        let now_ms = self.host.session().session_time();

        for ev in events {
            match ev {
                GameEvent::WeaponSound { weapon, sound: 0 } => {
                    fired_weapon = Some(*weapon);
                    self.last_fired_weapon = Some(*weapon);
                }
                GameEvent::Impact { hit, pos } => {
                    let s = shared(*pos);
                    let point = Pos::from_units(s[0], s[1], s[2]);
                    let target = match *hit {
                        Hit::Ground => ImpactTarget::Ground,
                        Hit::Water => ImpactTarget::Water,
                        Hit::Model => ImpactTarget::Object,
                        Hit::Character { index, mortal } => {
                            if let Some(ch) = hunt.herd.chars.get(index) {
                                if !ch.puppet {
                                    let Ok(creature) = u16::try_from(ch.uid()) else {
                                        continue;
                                    };
                                    if creature == 0 {
                                        continue;
                                    }
                                    let zone = if mortal { Zone::Mortal } else { Zone::Body };
                                    ImpactTarget::Creature { creature, zone }
                                } else {
                                    continue;
                                }
                            } else {
                                continue;
                            }
                        }
                    };
                    if impacts.len() < 16 {
                        impacts.push(Impact { target, point });
                    }
                }
                GameEvent::HunterDied { .. } => {
                    let _ = self
                        .host
                        .session_mut()
                        .set_local_life(Life::Dead, LifeCause::Creature);
                }
                GameEvent::RemoteHunterKilled {
                    other,
                    killer,
                    kind: _,
                } => self.announce_hunter_killed(hunt, *other, *killer, now_ms),
                GameEvent::Call {
                    call,
                    variant,
                    pos: None,
                } => {
                    let idx = (*call - 10).max(0) as usize;
                    if let Some(&call_ref) = call_refs.get(idx) {
                        if !call_ref.is_none() {
                            let s = shared([hunt.player.x, hunt.player.y, hunt.player.z]);
                            let _ = self.host.session_mut().local_event(Message::Call(Call {
                                player: HOST_PLAYER_ID,
                                hunt: 0,
                                time: now_ms,
                                call: call_ref,
                                variant: *variant as u8,
                                pos: Pos::from_units(s[0], s[1], s[2]),
                            }));
                        }
                    }
                }
                _ => {}
            }
        }

        self.send_creature_sounds(&hunt.herd, events);

        let shot_weapon = fired_weapon.or(if impacts.is_empty() {
            None
        } else {
            self.last_fired_weapon
        });

        if let Some(w_idx) = shot_weapon {
            let weapon_ref = if w_idx == KNIFE_WEAPON {
                weapon_refs
                    .get(hunt.weapons.current)
                    .copied()
                    .filter(|r| !r.is_none())
                    .or_else(|| weapon_refs.iter().copied().find(|r| !r.is_none()))
            } else {
                weapon_refs.get(w_idx).copied().filter(|r| !r.is_none())
            };
            if let Some(weapon_ref) = weapon_ref {
                let ammo = if hunt.weapons.darts.get(w_idx).copied().unwrap_or(false) {
                    Ammo::Dart
                } else {
                    Ammo::Regular
                };
                let origin = shared([
                    hunt.player.x,
                    hunt.player.y + hunt.player.head_y,
                    hunt.player.z,
                ]);
                let shot = Shot {
                    hunt: 0,
                    shot: 0,
                    fire_time: now_ms,
                    view_time: now_ms,
                    weapon: weapon_ref,
                    ammo,
                    origin: Pos::from_units(origin[0], origin[1], origin[2]),
                    yaw: Heading::from_degrees(hunter_yaw(hunt.player.alpha)),
                    pitch: Pitch::from_degrees(hunter_pitch(hunt.player.beta)),
                    impacts,
                };
                if let Ok(accepted) = self.host.session_mut().shot(shot) {
                    out.host_shots.push(accepted);
                }
            }
        }

        Ok(())
    }

    fn refresh_remote_hunters(&mut self) {
        self.remote_hunters.clear();
        let now = self.host.session().session_time();
        let Some(world) = self.host.session().world() else {
            return;
        };
        let roster = self.host.session().roster();
        for (player, stored) in world.hunters() {
            if player == HOST_PLAYER_ID {
                continue;
            }
            let h = stored.state;
            let u = h.pos.to_units();
            let (lx, lz) = local(f64::from(u[0]), f64::from(u[2]));
            let name = roster
                .iter()
                .find(|p| p.player == player)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| format!("Hunter {player}"));
            self.figures.state(player, stored);
            let figure = self.figures.pose(player, now, &FIGURE_LENGTHS);
            self.remote_hunters.push(RemoteHunter {
                player,
                name,
                pos: [lx, u[1], lz],
                alpha: hunter_alpha(f64::from(h.yaw.to_degrees())),
                beta: hunter_beta(f64::from(h.pitch.to_degrees())),
                stance: h.stance,
                life: h.life,
                health: h.health.0,
                weapon: h.weapon,
                weapon_state: h.weapon_state,
                gear: h.gear,
                speed: h.speed.units_per_second(),
                figure,
            });
        }
        let seen: Vec<(u8, Life)> = self
            .remote_hunters
            .iter()
            .map(|r| (r.player, r.life))
            .collect();
        for (player, life) in seen {
            self.track_respawn_shield(player, life, now);
        }
    }

    /// A remote hunter that comes back `Alive` after a death cannot be struck for
    /// [`RESPAWN_SHIELD_MS`]: the host runs the animals, so it holds the shield.
    fn track_respawn_shield(&mut self, player: u8, life: Life, now: Time32) {
        let before = self.last_life.insert(player, life);
        if matches!(life, Life::Dead | Life::Spectating) {
            self.died.insert(player);
        } else if life == Life::Alive && before != Some(Life::Alive) && self.died.remove(&player) {
            self.shield_until
                .insert(player, now.wrapping_add(RESPAWN_SHIELD_MS as u32));
        }
    }

    fn cached_species_ref(&mut self, ctype: usize, species_id: &str) -> Option<Ref> {
        if let Some(&Some(resolved)) = self.ctype_refs.get(ctype) {
            return resolved;
        }
        let resolved = self.species_ref(species_id);
        if ctype >= self.ctype_refs.len() {
            self.ctype_refs.resize(ctype + 1, None);
        }
        self.ctype_refs[ctype] = Some(resolved);
        resolved
    }

    fn species_ref(&self, id: &str) -> Option<Ref> {
        self.host
            .session()
            .ids()
            .entries
            .iter()
            .enumerate()
            .find(|(_, e)| e.kind == IdKind::Species && e.id.as_str() == id)
            .map(|(i, _)| Ref(i as u16))
    }

    /// Base game ruleset for this host.
    pub fn base(&self) -> &HostBaseKind {
        &self.base
    }

    /// Current host session phase.
    pub fn phase(&self) -> HostPhase {
        self.host.session().phase()
    }

    /// Latest remote hunters (excluding the host player).
    pub fn remote_hunters(&self) -> &[RemoteHunter] {
        &self.remote_hunters
    }

    /// Looks up the display name for `player` in the current roster (or `"NOTICE"` for `0xFE`).
    pub fn player_name(&self, player: u8) -> Option<String> {
        if player == 0xFE {
            return Some("NOTICE".to_owned());
        }
        self.host
            .session()
            .roster()
            .into_iter()
            .find(|p| p.player == player)
            .map(|p| p.name)
    }

    /// Bound local socket address.
    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.host.local_addr()
    }

    /// Underlying [`HostSession`].
    pub fn session(&self) -> &HostSession {
        self.host.session()
    }

    /// Mutable access to the underlying [`HostSession`].
    pub fn session_mut(&mut self) -> &mut HostSession {
        self.host.session_mut()
    }

    /// Underlying [`Host<S, C>`].
    pub fn host(&self) -> &Host<S, C> {
        &self.host
    }

    /// Mutable access to the underlying [`Host<S, C>`].
    pub fn host_mut(&mut self) -> &mut Host<S, C> {
        &mut self.host
    }
}

fn creature_entry_from_character(ch: &Character, now_ms: Time32) -> CreatureEntry {
    let s = shared(ch.pos);
    let pos = Pos::from_units(s[0], s[1], s[2]);
    let heading = Heading::from_degrees(creature_yaw(ch.alpha));
    let tilt_pitch = Tilt::from_radians(f64::from(ch.beta));
    let tilt_roll = Tilt::from_radians(f64::from(ch.gamma));

    let life = if ch.health <= 0 {
        if ch.darted {
            CreatureLife::Asleep
        } else {
            CreatureLife::Dead
        }
    } else {
        CreatureLife::Alive
    };
    let mut flags = CreatureFlags(life as u8);
    if ch.aware_hunter {
        flags.0 |= CreatureFlags::ALERTED;
    }
    if ch.blood_time > 0 {
        flags.0 |= CreatureFlags::BLEEDING;
    }

    let mut ai = AiFlags(0);
    if ch.afraid_time > 0 {
        ai.0 |= AiFlags::FLEEING;
    }

    let health = if ch.health <= 0 {
        Frac8(0)
    } else {
        Frac8(ch.health.clamp(1, 255) as u8)
    };

    CreatureEntry {
        flags,
        pos,
        heading,
        tilt_pitch,
        tilt_roll,
        clip: ClipTriple {
            clip: ch.phase as u8,
            time: ch.ftime.clamp(0, i32::from(u16::MAX)) as u16,
            at: now_ms,
        },
        health,
        ai,
        ai_player: NO_AI_PLAYER,
        scale: Scale::from_f32(if ch.scale > 0.0 { ch.scale } else { 1.0 }),
    }
}

/// Binds a [`HostAdapter`] on `addr` over a non-blocking UDP socket and [`RealClock`].
pub fn bind_udp(addr: SocketAddr, config: HostAdapterConfig) -> Result<BoxedHostAdapter, Error> {
    let udp = UdpSocket::bind(addr)?;
    udp.set_nonblocking(true)?;
    let socket: Box<dyn DatagramSocket> = Box::new(udp);
    let clock: Box<dyn Clock> = Box::new(RealClock::new());
    HostAdapter::open(config, socket, clock)
}

#[cfg(test)]
pub(crate) mod tests {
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
        let mut cfg =
            HostAdapterConfig::dinohunter_apk("Loadout", "Host", "0.11.0", [2u8; 32], ids);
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
            drop_plan_from_world(w, "area1", &base.terrain, &[0, 1, 2], [0.0; 3], 0.0, seed)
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
            &base.terrain,
            &[0, 1, 2],
            [0.0, 0.0, 0.0],
            0.0,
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
            &base.terrain,
            &[0, 1],
            [0.0, 0.0, 0.0],
            90.0,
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
            &base.terrain,
            &[0],
            [512.0 * 256.0, 0.0, 512.0 * 256.0],
            45.0,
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
        bot.set_life(Life::Dead, LifeCause::Creature, drop)
            .expect("dead");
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
}
