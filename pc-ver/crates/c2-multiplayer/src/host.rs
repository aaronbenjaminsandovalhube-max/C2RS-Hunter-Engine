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
///
/// With the `map`, a marker in water moves to the nearest dry ground, and a
/// map with no markers starts hunters on its own landing cells (the original
/// game's start spots) instead of `fallback_local`.
pub fn drop_plan_from_world(
    world: &World,
    map_stem: &str,
    map: Option<&c2_formats::map::Map>,
    ground: &dyn Ground,
    players: &[u8],
    fallback: ([f32; 3], f32),
    seed: u64,
) -> MapDropPlan {
    let (fallback_local, fallback_heading_deg) = fallback;
    let area = world
        .areas
        .iter()
        .find(|a| a.map.trim().eq_ignore_ascii_case(map_stem.trim()));

    let mut drops = Vec::new();
    let heading = Heading::from_degrees(f64::from(fallback_heading_deg));

    let dry = |at: [f32; 2]| map.map_or(at, |m| crate::landing::dry_near(m, at));
    let mut spawn_positions: Vec<Pos> = area.map_or_else(Vec::new, |a| {
        a.start_markers()
            .into_iter()
            .map(|m| cell_to_shared_pos(dry(m.at), ground))
            .collect()
    });
    if area.is_some_and(|a| a.fixed_start.is_none()) {
        shuffle(&mut spawn_positions, seed);
    }
    if spawn_positions.is_empty() {
        if let Some(m) = map {
            let mut landings = crate::landing::dry_landings(m);
            shuffle(&mut landings, seed);
            if landings.is_empty() {
                landings.push(crate::landing::dry_near(m, [512.0, 512.0]));
            }
            spawn_positions = landings
                .into_iter()
                .map(|c| cell_to_shared_pos(c, ground))
                .collect();
        }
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

/// The sound number weapon `weapon` plays when it fires. Sound `0` is the
/// draw in the base game, so it is read from the weapon's animation table
/// (the fire slot when the table has none).
pub(crate) fn fire_sound(hunt: &Hunt, weapon: usize) -> usize {
    use c2_core::game::weapon_anim;
    hunt.weapons
        .anims
        .get(weapon)
        .and_then(|a| usize::try_from(a.fx[weapon_anim::FIRE]).ok())
        .unwrap_or(weapon_anim::FIRE)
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

/// Maximum time (session ms) a predator remains in its eating clip after
/// killing a player in multiplayer before returning to normal AI.
pub const MAX_PLAYER_FEED_MS: u32 = 10_000;

/// Tracking state for a predator currently feeding on a killed player.
#[derive(Clone, Copy, Debug)]
struct PlayerFeeding {
    victim: u8,
    started_at: Time32,
    victim_seen_dead: bool,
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
    /// Predators currently feeding on a killed player, keyed by creature uid.
    feeding_on_player: BTreeMap<u32, PlayerFeeding>,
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
            feeding_on_player: BTreeMap::new(),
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
        self.feeding_on_player.clear();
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
        self.feeding_on_player.clear();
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
                    self.feeding_on_player.clear();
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
            let now_ms = self.host.session().session_time();
            self.tick_feeding_exits(hunt, now_ms);
        } else {
            self.remote_hunters.clear();
            self.died.clear();
            self.kill_sent.clear();
            self.shield_until.clear();
            self.last_life.clear();
            self.figures.clear();
            self.feeding_on_player.clear();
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
            Life::Alive | Life::Evacuating if hunt.death.is_some() => {
                let _ = session.set_local_life(Life::Dead, LifeCause::Creature);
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
            if killer != 0 {
                self.feeding_on_player.insert(
                    u32::from(killer),
                    PlayerFeeding {
                        victim: player,
                        started_at: now,
                        victim_seen_dead: false,
                    },
                );
            }
        }
    }

    /// Ends player-kill feeding when the victim respawns (or disconnects) or
    /// when [`MAX_PLAYER_FEED_MS`] elapses. Damage interrupts feeding directly
    /// inside `c2_core::game::combat`.
    fn tick_feeding_exits(&mut self, hunt: &mut Hunt, now_ms: Time32) {
        if self.feeding_on_player.is_empty() {
            return;
        }
        let mut drop_only = Vec::new();
        let mut finish = Vec::new();
        for (&killer_uid, state) in &mut self.feeding_on_player {
            let Some(idx) = hunt.herd.index_of_uid(killer_uid) else {
                drop_only.push(killer_uid);
                continue;
            };
            let Some(ch) = hunt.herd.chars.get(idx) else {
                drop_only.push(killer_uid);
                continue;
            };
            let Some(sp) = hunt.herd.species.get(ch.ctype) else {
                drop_only.push(killer_uid);
                continue;
            };
            if ch.health <= 0 || !c2_core::dino::is_eating_player(ch, sp) {
                drop_only.push(killer_uid);
                continue;
            }
            let expired = now_ms.wrapping_sub(state.started_at) >= MAX_PLAYER_FEED_MS;
            let victim_done = if state.victim == HOST_PLAYER_ID {
                hunt.death.is_none()
            } else if let Some(rh) = self
                .remote_hunters
                .iter()
                .find(|r| r.player == state.victim)
            {
                if rh.life != Life::Alive {
                    state.victim_seen_dead = true;
                    false
                } else {
                    state.victim_seen_dead
                }
            } else {
                // Victim left the session.
                true
            };
            if expired || victim_done {
                finish.push((killer_uid, idx));
            }
        }
        for uid in drop_only {
            self.feeding_on_player.remove(&uid);
        }
        for (uid, idx) in finish {
            self.feeding_on_player.remove(&uid);
            if let Some(ch) = hunt.herd.chars.get_mut(idx) {
                if let Some(sp) = hunt.herd.species.get(ch.ctype) {
                    c2_core::dino::finish_player_feeding(ch, sp);
                }
            }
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
                GameEvent::WeaponSound { weapon, sound } if *sound == fire_sound(hunt, *weapon) => {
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
                    if let Some(killer_idx) = hunt.death.and_then(|d| d.killer) {
                        if let Some(killer_uid) = hunt
                            .herd
                            .chars
                            .get(killer_idx)
                            .filter(|c| !c.puppet)
                            .map(|c| c.uid())
                        {
                            if killer_uid != 0 {
                                self.feeding_on_player.insert(
                                    killer_uid,
                                    PlayerFeeding {
                                        victim: HOST_PLAYER_ID,
                                        started_at: now_ms,
                                        victim_seen_dead: true,
                                    },
                                );
                            }
                        }
                    }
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
            let figure = crate::rig::holding_weapon(
                self.figures.pose(player, now, &FIGURE_LENGTHS),
                h.weapon_state,
            );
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
    // A dead (or darted) animal holds its last frame; without the flag the
    // client loops the falling-over clip.
    if ch.health <= 0 {
        flags.0 |= CreatureFlags::HOLD;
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
pub(crate) mod tests;
