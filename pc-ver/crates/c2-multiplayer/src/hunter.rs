//! Active hunter client (P9): connects to an `hnet` host as an active hunter,
//! sends local hunter state/pose, shots, puppet hits, life/extraction, and calls,
//! and receives remote hunters, remote shots, kills, trophies, and helicopter events.

use std::io;
use std::net::{SocketAddr, UdpSocket};

use c2_core::dino::{Herd, PUPPET_UID};
use c2_core::frame::{hunter_alpha, hunter_beta, hunter_pitch, hunter_yaw, local, shared};
use c2_core::game::{GameEvent, Hunt, WeaponState as C2WeaponState, KNIFE_WEAPON};
use c2_core::player::{HEAD_CROUCH, HEAD_STAND};
use c2_core::trace::Hit;
use hnet::authority::{KillCheck, Settled};
use hnet::clock::{Clock, RealClock};
use hnet::session::{Client, ClientConfig, ClientEvent, ClientPhase};
use hnet::socket::DatagramSocket;
use hnet::sync::CreatureSample;
use hnet_mods::decision::JoinDecision;
use hnet_proto::figure::{FigurePose, FIGURE_LENGTHS};
use hnet_proto::ground::Ground;
use hnet_proto::interp::WorldView;
use hnet_proto::msg::{
    Action, Ammo, Call, Collect, CreatureSound, HuntEnd, HunterAction, HunterCorrection,
    HunterKilled, HunterLife, Impact, ImpactTarget, Kill, LifeCause, Lightning, LoadResult, Shot,
    ShotSeen, SupplyDrop, Zone,
};
use hnet_proto::snapshot::HunterEntry;
use hnet_proto::types::{
    Engine, Frac8, Gear, Hash33, Heading, HunterFlags, Life, Pitch, Pos, Reason, Ref, Speed8,
    Stance, Time32, WeaponState,
};

use crate::extraction::exit_step_for;
use crate::mod_join::{apply_client_caps, ModJoinConfig, ModJoinState};
use crate::puppets::PuppetBridge;
use crate::respawn::{respawn_wait_ms, Respawn};
use crate::stats::{client_net_stats, BandwidthMeter, ClientNetStats};
use crate::synthetic::SpeciesMap;
use crate::Error;

/// Configuration for connecting a [`HunterClient`].
#[derive(Clone, Debug)]
pub struct HunterConfig {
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

/// Cells of headroom added to the `HELLO` draw distance, so animals just inside the drawn edge stay
/// inside the host's relevance radius (`view_distance * 16 + 2048` units).
const VIEW_HEADROOM_CELLS: i32 = 2;
/// The wire limits of `HELLO` `view_distance` (16-unit steps).
const VIEW_DISTANCE_MIN: i32 = 32;
const VIEW_DISTANCE_MAX: i32 = 3648;
/// Creatures farther than this (units) from the local hunter count as far in the staleness diagnostic.
const NEAR_UNITS: f32 = 4096.0;
/// A puppet whose newest sample is older than this at render time counts as stale in the diagnostic.
const STALE_MS: u32 = 250;
/// Interval between staleness diagnostics, microseconds.
const STALE_LOG_US: u64 = 5_000_000;

/// The `HELLO` draw distance (16-unit steps) for a client that draws `render_cells` cells and whose
/// host hunts at `host_view_cells`: the larger of the two, plus [`VIEW_HEADROOM_CELLS`], clamped to the
/// wire limits. hnet takes the value at connect and cannot change it mid-session, so callers pass the
/// largest range the session may use.
pub fn hello_view_distance(render_cells: i32, host_view_cells: i32) -> u16 {
    let cells = render_cells.max(host_view_cells).max(0) + VIEW_HEADROOM_CELLS;
    // One cell is 256 units, i.e. 16 steps.
    (cells * 16).clamp(VIEW_DISTANCE_MIN, VIEW_DISTANCE_MAX) as u16
}

/// Counts creature samples whose newest record is older than [`STALE_MS`] at their drawn time,
/// as `(near, far)` by distance from `local_xz` (units).
fn count_stale(samples: &[CreatureSample], local_xz: Option<[f32; 2]>) -> (usize, usize) {
    let (mut near, mut far) = (0, 0);
    for s in samples {
        // Wrapping millisecond clock: a newest sample ahead of the drawn time is fresh.
        let age = s.time.wrapping_sub(s.newest);
        if age == 0 || age > u32::MAX / 2 || age <= STALE_MS {
            continue;
        }
        let is_near = local_xz.is_some_and(|[x, z]| {
            let (dx, dz) = (s.view.pos[0] - x, s.view.pos[2] - z);
            dx * dx + dz * dz <= NEAR_UNITS * NEAR_UNITS
        });
        if is_near {
            near += 1;
        } else {
            far += 1;
        }
    }
    (near, far)
}

impl HunterConfig {
    /// Builds a default active-hunter configuration for C2RS PC.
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

/// High-level connection lifecycle state of a [`HunterClient`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HunterState {
    /// Handshake / `SESSION_INFO` in progress.
    Connecting,
    /// `HELLO` / `JOIN_REPORT` / `ENTER` in progress.
    Joining,
    /// In the session lobby, awaiting `HUNT_START`.
    Lobby,
    /// In an active hunt, syncing local hunter state and receiving world/remote updates.
    Hunting,
    /// Session ended with reason and diagnostic text.
    Ended(Reason, String),
}

/// Sampled remote hunter in C2RS local coordinates, with optional figure pose.
#[derive(Clone, Debug)]
pub struct RemoteHunter {
    /// Wire player id (`0..15`).
    pub player: u8,
    /// Player name from the session roster.
    pub name: String,
    /// Position in C2RS local coordinates.
    pub pos: [f32; 3],
    /// Horizontal heading in C2RS radians (`alpha`).
    pub alpha: f32,
    /// View pitch in C2RS radians (`beta`).
    pub beta: f32,
    /// Stance.
    pub stance: Stance,
    /// Life state.
    pub life: Life,
    /// Health (`0..=100`).
    pub health: u8,
    /// Weapon ref in hand (`Ref::NONE` if none).
    pub weapon: Ref,
    /// Weapon state.
    pub weapon_state: WeaponState,
    /// Active gear bits.
    pub gear: Gear,
    /// Horizontal speed (units per second).
    pub speed: u32,
    /// Sampled figure animation pose, if drawable at the current render time.
    pub figure: Option<FigurePose>,
}

/// Events drained during a single [`HunterClient::step`] call.
#[derive(Clone, Debug, Default)]
pub struct HunterStepOutput {
    /// Remote hunter shots to present (audio / muzzle / impact FX).
    pub shots_seen: Vec<ShotSeen>,
    /// Confirmed creature kills with trophy-book checks.
    pub kills: Vec<(Kill, KillCheck)>,
    /// Settled trophies (banked on survival/extraction, or dropped on death).
    pub trophies: Vec<Settled>,
    /// Hunters killed by creatures.
    pub hunter_killed: Vec<HunterKilled>,
    /// Hunter life transitions (including extraction `Evacuating` / `Evacuated`).
    pub hunter_life: Vec<HunterLife>,
    /// Remote hunter actions (reload, binoculars, etc.).
    pub hunter_actions: Vec<HunterAction>,
    /// Remote hunter calls.
    pub calls: Vec<Call>,
    /// Helicopter body pickup events (`COLLECT`).
    pub collects: Vec<Collect>,
    /// Helicopter supply drop events (`SUPPLY_DROP`).
    pub supply_drops: Vec<SupplyDrop>,
    /// Host position/yaw corrections for the local hunter.
    pub corrections: Vec<HunterCorrection>,
    /// Creature sounds.
    pub creature_sounds: Vec<CreatureSound>,
    /// Lightning strikes.
    pub lightning: Vec<Lightning>,
    /// Chat lines `(player, time, text)`.
    pub chat: Vec<(u8, Time32, String)>,
    /// Session ended reason and text, if it ended this step.
    pub ended: Option<(Reason, String)>,
    /// The hunt's end with the final results, if it ended this step.
    pub hunt_end: Option<HuntEnd>,
    /// Players who joined or left (`true`: joined) this step.
    pub roster: Vec<(u8, bool)>,
    /// Herd indices of puppets removed this step, in removal order; each is
    /// for [`c2_core::game::Hunt::character_removed`] so stored body and
    /// killer indices stay valid.
    pub puppets_removed: Vec<usize>,
    /// A hunt started this step: the frontend drops any stale hunter body.
    pub hunt_started: bool,
}

impl HunterStepOutput {
    /// What this step's output means for the view, as [`SessionEvent`]s.
    pub fn session_events(&self) -> Vec<crate::feed::SessionEvent> {
        use crate::feed::SessionEvent as E;
        let mut v = Vec::new();
        v.extend(
            self.roster
                .iter()
                .map(|&(player, joined)| E::Roster { player, joined }),
        );
        v.extend(self.kills.iter().map(|(k, _)| E::Kill(*k)));
        v.extend(self.hunter_killed.iter().map(|k| E::HunterKilled(*k)));
        v.extend(self.hunter_life.iter().map(|l| E::HunterLife(*l)));
        v.extend(self.hunter_actions.iter().map(|a| E::Action(*a)));
        v.extend(self.calls.iter().map(|c| E::Call(*c)));
        v.extend(self.supply_drops.iter().map(|s| E::SupplyDrop(*s)));
        v.extend(self.collects.iter().map(|c| E::Collect(*c)));
        v.extend(self.hunt_end.iter().map(|e| E::HuntEnd(e.clone())));
        v
    }
}

/// Type-erased [`HunterClient`] usable with either real UDP sockets or virtual links.
pub type BoxedHunterClient = HunterClient<Box<dyn DatagramSocket>, Box<dyn Clock>>;

/// Active hunter client driving [`hnet::Client`] and [`PuppetBridge`].
pub struct HunterClient<S: DatagramSocket, C: Clock> {
    client: Client<S, C>,
    password: Option<String>,
    set_hash: Hash33,
    mod_join: ModJoinState,
    state: HunterState,
    puppets: PuppetBridge,
    species: SpeciesMap,
    world: Option<WorldView>,
    remote_hunters: Vec<RemoteHunter>,
    steady: crate::rig::FigureSteady,
    last_render_time: Option<Time32>,
    last_fired_weapon: Option<usize>,
    connection_problem: bool,
    bandwidth: BandwidthMeter,
    /// Set once the caller picks a loadout, so the lobby default no longer replaces it.
    loadout_chosen: bool,
    /// Where the hunter re-enters after a death, and when to ask.
    respawn: Respawn,
    /// Local hunter feet (x, z in units), for the staleness diagnostic.
    local_xz: Option<[f32; 2]>,
    /// `now_us` of the last staleness diagnostic.
    last_stale_log_us: u64,
}

impl<S: DatagramSocket, C: Clock> HunterClient<S, C> {
    /// Connects to `host` as an active hunter over `socket` and `clock`.
    pub fn connect(
        host: SocketAddr,
        config: HunterConfig,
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
            state: HunterState::Connecting,
            puppets: PuppetBridge::default(),
            species: SpeciesMap::default(),
            world: None,
            remote_hunters: Vec::new(),
            steady: crate::rig::FigureSteady::default(),
            last_render_time: None,
            last_fired_weapon: None,
            connection_problem: false,
            bandwidth: BandwidthMeter::default(),
            loadout_chosen: false,
            respawn: Respawn::default(),
            local_xz: None,
            last_stale_log_us: 0,
        })
    }

    /// Sends the lobby's allowed weapons and equipment as this hunter's LOADOUT, trimmed to the lobby
    /// maxima the way the host trims it. The host's authority refuses every shot made with a weapon outside
    /// the hunter's loadout as gross, and kicks after ten of them, so a hunter that never sends one is
    /// removed ("invalid hits") shortly after it starts shooting. A loadout the caller picked is kept.
    fn send_default_loadout(&mut self) {
        if self.loadout_chosen {
            return;
        }
        let Some(lobby) = self.client.lobby() else {
            return;
        };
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
        if let Err(e) = self.client.set_loadout(&weapons, &equipment) {
            tracing::warn!("default loadout not sent: {e}");
        }
    }

    /// Receives datagrams, processes session events, samples creatures, remote hunters,
    /// and world state at the current render time, updates puppets on `herd`, and
    /// flushes outgoing packets.
    pub fn step(
        &mut self,
        herd: &mut Herd,
        ground: &dyn Ground,
        species_ids: &[&str],
    ) -> Result<HunterStepOutput, Error> {
        self.client.update()?;

        let mut out = HunterStepOutput::default();

        while let Some(ev) = self.client.poll_event() {
            match ev {
                ClientEvent::SessionInfo(info) => {
                    self.set_hash = info.set_hash;
                    if let Some((reason, text)) = self.mod_join.on_session_info(
                        &mut self.client,
                        self.password.clone(),
                        false,
                    )? {
                        self.state = HunterState::Ended(reason, text.clone());
                        out.ended = Some((reason, text));
                    } else {
                        self.state = HunterState::Joining;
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
                    self.send_default_loadout();
                    if self.client.phase() == ClientPhase::Lobby {
                        self.state = HunterState::Lobby;
                    }
                }
                ClientEvent::HuntStart {
                    missing, resumed, ..
                } => {
                    out.hunt_started = true;
                    out.puppets_removed.extend(self.puppets.clear(herd));
                    self.last_render_time = None;
                    self.world = None;
                    self.remote_hunters.clear();
                    if let Some(ids) = self.client.ids() {
                        let (map, _) = SpeciesMap::bind_with_unknown(ids, species_ids);
                        self.species = map;
                    }
                    if !resumed {
                        // The lobby may have changed since Joined; a loadout is taken while LOADING.
                        self.send_default_loadout();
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
                        self.state = HunterState::Hunting;
                    }
                }
                ClientEvent::PlayerJoined { info, .. } => out.roster.push((info.player, true)),
                ClientEvent::PlayerLeft { player, .. } => out.roster.push((player, false)),
                ClientEvent::HuntEnd(end) => {
                    out.hunt_end = Some(end);
                    out.puppets_removed.extend(self.puppets.clear(herd));
                    self.last_render_time = None;
                    self.world = None;
                    self.remote_hunters.clear();
                    self.state = HunterState::Lobby;
                }
                ClientEvent::Spawn(s) => {
                    if let Some(ctype) = self.species.ctype_for(s.species) {
                        self.puppets.ensure_puppet(herd, s.creature, ctype);
                    }
                }
                ClientEvent::Despawn(d) => {
                    out.puppets_removed
                        .extend(self.puppets.despawn(herd, d.creature));
                }
                ClientEvent::ShotSeen(s) => out.shots_seen.push(s),
                ClientEvent::Kill { kill, check } => out.kills.push((kill, check)),
                ClientEvent::Trophies(settled) => out.trophies.push(settled),
                ClientEvent::HunterKilled(k) => out.hunter_killed.push(k),
                ClientEvent::HunterLife(l) => out.hunter_life.push(l),
                ClientEvent::HunterAction(a) => out.hunter_actions.push(a),
                ClientEvent::Call(c) => out.calls.push(c),
                ClientEvent::Collect(c) => out.collects.push(c),
                ClientEvent::SupplyDrop(s) => out.supply_drops.push(s),
                ClientEvent::Correction(c) => out.corrections.push(c),
                ClientEvent::CreatureSound(c) => out.creature_sounds.push(c),
                ClientEvent::Lightning(l) => out.lightning.push(l),
                ClientEvent::Chat { player, time, text } => out.chat.push((player, time, text)),
                ClientEvent::ConnectionProblem { on } => self.connection_problem = on,
                ClientEvent::Ended { reason, text } => {
                    out.puppets_removed.extend(self.puppets.clear(herd));
                    self.world = None;
                    self.remote_hunters.clear();
                    self.last_render_time = None;
                    self.state = HunterState::Ended(reason, text.clone());
                    out.ended = Some((reason, text));
                }
                _ => {}
            }
        }

        if self.client.phase() == ClientPhase::Hunting {
            if let Some(rt) = self.client.render_time() {
                if self.last_render_time.is_none_or(|prev| rt >= prev) {
                    let sampled = self.client.creatures_at(rt, ground);
                    self.log_stale(&sampled);
                    self.puppets.apply_samples(herd, &self.species, &sampled);
                    self.world = self.client.world_at(rt);
                    self.sample_remote_hunters(rt);
                    self.last_render_time = Some(rt);
                }
            }
        }

        self.client.flush();
        if let Some(c) = self.client.stats() {
            self.bandwidth
                .update(self.client.now_us(), c.bytes_sent, c.bytes_received);
        }
        Ok(out)
    }

    /// Current network and interpolation diagnostics for this hunter client.
    pub fn stats(&self) -> ClientNetStats {
        client_net_stats(&self.client, &self.bandwidth, self.connection_problem)
    }

    /// Logs, at most every [`STALE_LOG_US`], how many puppets lack a fresh sample, split near/far.
    fn log_stale(&mut self, sampled: &[CreatureSample]) {
        let now = self.client.now_us();
        if now.saturating_sub(self.last_stale_log_us) < STALE_LOG_US {
            return;
        }
        self.last_stale_log_us = now;
        let (near, far) = count_stale(sampled, self.local_xz);
        tracing::info!(
            stale_near = near,
            stale_far = far,
            total = sampled.len(),
            "puppets with newest sample older than {STALE_MS} ms"
        );
    }

    fn sample_remote_hunters(&mut self, rt: Time32) {
        let me = self.client.player();
        let roster = self.client.roster();
        let mut hunters = Vec::new();
        for (player, view) in self.client.hunters_at(rt) {
            if Some(player) == me {
                continue;
            }
            let (lx, lz) = local(f64::from(view.pos[0]), f64::from(view.pos[2]));
            let name = roster
                .get(&player)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            let figure = self.steady.filter(
                player,
                rt,
                self.client.figure_at(player, rt, &FIGURE_LENGTHS),
            );
            let figure = crate::rig::holding_weapon(figure, view.weapon_state);
            hunters.push(RemoteHunter {
                player,
                name,
                pos: [lx, view.pos[1], lz],
                alpha: hunter_alpha(f64::from(view.yaw)),
                beta: hunter_beta(f64::from(view.pitch)),
                stance: view.stance,
                life: view.life,
                health: view.health.0,
                weapon: view.weapon,
                weapon_state: view.weapon_state,
                gear: view.gear,
                speed: view.speed,
                figure,
            });
        }
        let keep: Vec<u8> = hunters.iter().map(|h| h.player).collect();
        self.steady.retain(&keep);
        self.remote_hunters = hunters;
    }

    /// Marks the hunter ready or unready in the lobby.
    pub fn set_ready(&mut self, ready: bool) -> Result<(), Error> {
        self.client
            .set_ready(ready)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Sets the hunter's weapon and equipment loadout in the lobby.
    pub fn set_loadout(&mut self, weapons: &[Ref], equipment: &[Ref]) -> Result<(), Error> {
        self.loadout_chosen = true;
        self.client
            .set_loadout(weapons, equipment)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Updates the local hunter state in wire coordinates (`HUNTER_STATE` goes out at 30 Hz).
    pub fn set_local_hunter(&mut self, state: HunterEntry) {
        self.client.set_local_hunter(state);
    }

    /// Converts C2RS [`Hunt`] player/weapon state into a wire [`HunterEntry`] and
    /// submits it to the underlying `hnet` client.
    pub fn sync_local_from_hunt(&mut self, hunt: &Hunt, weapon_refs: &[Ref]) {
        if self.client.phase() == ClientPhase::Hunting {
            self.drive_life(hunt);
        }
        let life = if hunt.death.is_some()
            && !matches!(self.client.life(), Life::Spectating | Life::Arriving)
        {
            Life::Dead
        } else {
            self.client.life()
        };
        let entry = hunter_entry_from_hunt(hunt, weapon_refs, life);
        self.local_xz = Some([entry.pos.x as f32 / 16.0, entry.pos.z as f32 / 16.0]);
        self.client.set_local_hunter(entry);
    }

    /// Sets where the hunter re-enters after dying: its original drop point.
    pub fn set_respawn_point(&mut self, pos: [f32; 3]) {
        self.respawn.set_point(pos);
    }

    /// Whether a dead hunter must still wait for the host's respawn: the
    /// hunt does not restart until the host has taken it as `Arriving`.
    pub fn respawn_held(&self) -> bool {
        self.client.life() != Life::Arriving
    }

    /// Drives the life machine after a death (`Dead -> Spectating ->
    /// Arriving -> Alive`); the host allows `Arriving` after the lobby's
    /// respawn delay.
    fn drive_life(&mut self, hunt: &Hunt) {
        let p = &hunt.player;
        let here = [p.x, p.y, p.z];
        match self.client.life() {
            Life::Arriving if hunt.death.is_none() => {
                let _ = self.set_life(Life::Alive, LifeCause::None, here);
            }
            Life::Dead if hunt.death.is_some() => {
                let _ = self.set_life(Life::Spectating, LifeCause::None, here);
            }
            Life::Spectating => {
                let wait = self.client.lobby().and_then(respawn_wait_ms);
                if self.respawn.due(hunt.death.map(|d| d.time), wait) {
                    let at = self.respawn.point_or(here);
                    if let Err(e) = self.set_life(Life::Arriving, LifeCause::Respawn, at) {
                        // Not retried differently: logged so a refused
                        // respawn can be told from one never requested.
                        tracing::warn!("respawn transition refused: {e}");
                    }
                }
            }
            Life::Alive | Life::Evacuating if hunt.death.is_some() => {
                // A death the hunt ran itself (a host creature's kill) is
                // reported even when the event reaches the hunt late.
                let _ = self.set_life(Life::Dead, LifeCause::Creature, here);
            }
            Life::Alive | Life::Evacuating if hunt.death.is_none() => {
                // The hunter's exit is its extraction: the others see it
                // evacuating and then gone.
                for _ in 0..2 {
                    let Some(next) = exit_step_for(hunt, self.client.life()) else {
                        break;
                    };
                    let _ = self.set_life(next, LifeCause::Survived, here);
                }
            }
            _ => {}
        }
    }

    /// Sends a `SHOT` in C2RS local coordinates, returning the assigned shot id.
    pub fn send_shot(
        &mut self,
        weapon: Ref,
        ammo: Ammo,
        origin: [f32; 3],
        alpha: f32,
        beta: f32,
        impacts: Vec<Impact>,
    ) -> Result<u16, Error> {
        let s = shared(origin);
        let view_time = self
            .last_render_time
            .or_else(|| self.client.render_time())
            .unwrap_or(0);
        let fire_time = self
            .client
            .host_now_us()
            .map(|us| (us / 1000) as Time32)
            .unwrap_or(view_time);
        let shot = Shot {
            hunt: 0,
            shot: 0,
            fire_time,
            view_time,
            weapon,
            ammo,
            origin: Pos::from_units(s[0], s[1], s[2]),
            yaw: Heading::from_degrees(hunter_yaw(alpha)),
            pitch: Pitch::from_degrees(hunter_pitch(beta)),
            impacts,
        };
        self.client
            .send_shot(shot)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Inspects C2RS [`GameEvent`]s from a tick and sends any fired shot + impacts
    /// (including `PuppetHit`s) to the host. Returns the assigned shot ids.
    pub fn send_events_from_hunt(
        &mut self,
        hunt: &Hunt,
        events: &[GameEvent],
        weapon_refs: &[Ref],
        call_refs: &[Ref],
    ) -> Result<Vec<u16>, Error> {
        let mut shot_ids = Vec::new();
        let mut fired_weapon: Option<usize> = None;
        let mut impacts: Vec<Impact> = Vec::new();
        let mut hit_puppet_uids: Vec<u32> = Vec::new();

        for ev in events {
            match ev {
                GameEvent::WeaponSound { weapon, sound }
                    if *sound == crate::host::fire_sound(hunt, *weapon) =>
                {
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
                                if ch.puppet {
                                    let uid = ch.uid();
                                    hit_puppet_uids.push(uid);
                                    let creature = (uid & !PUPPET_UID) as u16;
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
                GameEvent::PuppetHit {
                    uid,
                    weapon,
                    mortal,
                    ..
                } => {
                    if fired_weapon.is_none() {
                        fired_weapon = Some(*weapon);
                    }
                    if !hit_puppet_uids.contains(uid) && (*uid & PUPPET_UID) != 0 {
                        let creature = (*uid & !PUPPET_UID) as u16;
                        let zone = if *mortal { Zone::Mortal } else { Zone::Body };
                        let hit_pos = hunt
                            .herd
                            .chars
                            .iter()
                            .find(|c| c.uid() == *uid)
                            .map(|c| c.pos)
                            .unwrap_or([
                                hunt.player.x,
                                hunt.player.y + hunt.player.head_y,
                                hunt.player.z,
                            ]);
                        let s = shared(hit_pos);
                        let point = Pos::from_units(s[0], s[1], s[2]);
                        if impacts.len() < 16 {
                            impacts.push(Impact {
                                target: ImpactTarget::Creature { creature, zone },
                                point,
                            });
                        }
                    }
                }
                GameEvent::HunterDied { .. } => {
                    let pos = [hunt.player.x, hunt.player.y, hunt.player.z];
                    self.set_life(Life::Dead, LifeCause::Creature, pos)?;
                }
                GameEvent::Call {
                    call,
                    variant,
                    pos: None,
                } => {
                    let idx = (*call - 10).max(0) as usize;
                    if let Some(&call_ref) = call_refs.get(idx) {
                        if !call_ref.is_none() {
                            let pos = [hunt.player.x, hunt.player.y, hunt.player.z];
                            self.send_call(call_ref, *variant as u8, pos)?;
                        }
                    }
                }
                _ => {}
            }
        }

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
                let origin = [
                    hunt.player.x,
                    hunt.player.y + hunt.player.head_y,
                    hunt.player.z,
                ];
                let id = self.send_shot(
                    weapon_ref,
                    ammo,
                    origin,
                    hunt.player.alpha,
                    hunt.player.beta,
                    impacts,
                )?;
                shot_ids.push(id);
            }
        }

        Ok(shot_ids)
    }

    /// Sends a `HUNTER_LIFE` transition for the local hunter (e.g. `Alive`, `Dead`, `Evacuating`, `Evacuated`).
    pub fn set_life(&mut self, life: Life, cause: LifeCause, pos: [f32; 3]) -> Result<(), Error> {
        let s = shared(pos);
        let wire_pos = Pos::from_units(s[0], s[1], s[2]);
        self.client
            .set_life(life, cause, wire_pos)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Transitions from `Arriving` to `Alive` at `pos`.
    pub fn arrive(&mut self, pos: [f32; 3]) -> Result<(), Error> {
        self.set_life(Life::Alive, LifeCause::None, pos)
    }

    /// Requests extraction (`Life::Evacuating`) at `pos`.
    pub fn evacuate(&mut self, pos: [f32; 3]) -> Result<(), Error> {
        self.set_life(Life::Evacuating, LifeCause::Survived, pos)
    }

    /// Completes extraction (`Life::Evacuated`) at `pos`, banking pending trophies.
    pub fn complete_evacuation(&mut self, pos: [f32; 3]) -> Result<(), Error> {
        self.set_life(Life::Evacuated, LifeCause::Survived, pos)
    }

    /// Sends a `HUNTER_ACTION` for the local hunter.
    pub fn send_action(&mut self, action: Action, param: u16) -> Result<(), Error> {
        self.client
            .send_action(action, param)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Sends a `CALL` imitating `call` species at local C2RS position `pos`.
    pub fn send_call(&mut self, call: Ref, variant: u8, pos: [f32; 3]) -> Result<(), Error> {
        let s = shared(pos);
        let wire_pos = Pos::from_units(s[0], s[1], s[2]);
        self.client
            .send_call(call, variant, wire_pos)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Sends a `SUPPLY_DROP` request at local C2RS position `at`.
    pub fn send_supply_drop(&mut self, at: [f32; 3]) -> Result<(), Error> {
        let s = shared(at);
        let wire_pos = Pos::from_units(s[0], s[1], s[2]);
        self.client
            .send_supply_drop(wire_pos)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Sends a chat line to the session.
    pub fn chat(&mut self, line: &str) -> Result<(), Error> {
        self.client
            .chat(line)
            .map_err(|e| Error::Session(e.to_string()))
    }

    /// Current high-level hunter state.
    pub fn state(&self) -> &HunterState {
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

    /// Local player id assigned by `WELCOME`, if any.
    pub fn player(&self) -> Option<u8> {
        self.client.player()
    }

    /// Current local hunter life state.
    pub fn life(&self) -> Life {
        self.client.life()
    }

    /// Latest sampled world/weather state at the current render time, if hunting.
    pub fn world(&self) -> Option<&WorldView> {
        self.world.as_ref()
    }

    /// Latest sampled remote hunters (excluding the local player) at the current render time.
    pub fn remote_hunters(&self) -> &[RemoteHunter] {
        &self.remote_hunters
    }

    /// Looks up the display name for `player` in the session roster (or `"NOTICE"` for `0xFE`).
    pub fn player_name(&self, player: u8) -> Option<&str> {
        if player == 0xFE {
            return Some("NOTICE");
        }
        self.client.roster().get(&player).map(|p| p.name.as_str())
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

/// The wire stance of the local player.
pub fn local_stance(p: &c2_core::player::Player) -> Stance {
    if p.underwater {
        Stance::Underwater
    } else if p.swim {
        Stance::Swim
    } else if p.yspeed.abs() > 1e-3 {
        Stance::Airborne
    } else if p.head_y < (HEAD_STAND + HEAD_CROUCH) * 0.5 {
        Stance::Crouch
    } else {
        Stance::Stand
    }
}

/// Converts C2RS [`Hunt`] player/weapon state into a wire [`HunterEntry`].
pub(crate) fn hunter_entry_from_hunt(hunt: &Hunt, weapon_refs: &[Ref], life: Life) -> HunterEntry {
    let p = &hunt.player;
    let s = shared([p.x, p.y, p.z]);
    let pos = Pos::from_units(s[0], s[1], s[2]);
    let yaw = Heading::from_degrees(hunter_yaw(p.alpha));
    let pitch = Pitch::from_degrees(hunter_pitch(p.beta));

    let stance = local_stance(p);

    let speed_units_per_sec = p.vspeed.hypot(p.sspeed) * 1000.0;
    let speed = Speed8::from_units_per_second(speed_units_per_sec);

    let mut flags = HunterFlags::default();
    if speed_units_per_sec > 350.0 {
        flags.0 |= HunterFlags::RUNNING;
    }
    if hunt.paused {
        flags.0 |= HunterFlags::AWAY;
    }
    // A dead hunter stays drawn (the `die` clip, then `dead`): its body lies
    // where it fell until it respawns. Only the owner's death camera is hidden.

    let weapon = if hunt.weapons.state == C2WeaponState::Hidden {
        Ref::NONE
    } else {
        weapon_refs
            .get(hunt.weapons.current)
            .copied()
            .unwrap_or(Ref::NONE)
    };
    let weapon_state = match hunt.weapons.state {
        C2WeaponState::Hidden => WeaponState::None,
        C2WeaponState::Drawing => WeaponState::Drawing,
        C2WeaponState::Ready => {
            if hunt.weapons.optic_mode {
                WeaponState::Aiming
            } else {
                WeaponState::Ready
            }
        }
        C2WeaponState::Hiding => WeaponState::Holstering,
        C2WeaponState::Reloading
        | C2WeaponState::PartReload
        | C2WeaponState::Racking
        | C2WeaponState::Switching => WeaponState::Reloading,
    };

    let mut gear = Gear::default();
    if hunt.bin_mode {
        gear.0 |= Gear::BINOCULARS;
    }
    if hunt.map_mode {
        gear.0 |= Gear::MAP;
    }
    if hunt.opts.camo {
        gear.0 |= Gear::CAMOUFLAGE;
    }
    if hunt.opts.scent {
        gear.0 |= Gear::COVER_SCENT;
    }
    if hunt
        .weapons
        .darts
        .get(hunt.weapons.current)
        .copied()
        .unwrap_or(false)
    {
        gear.0 |= Gear::DARTS;
    }
    if hunt.calling() {
        gear.0 |= Gear::CALLING;
    }

    let health = Frac8(hunt.health.clamp(0, 100) as u8);

    HunterEntry {
        pos,
        yaw,
        pitch,
        stance,
        flags,
        speed,
        weapon,
        weapon_state,
        gear,
        health,
        life,
    }
}

/// Connects a [`HunterClient`] over a non-blocking UDP socket and [`RealClock`].
pub fn connect_udp(host: SocketAddr, config: HunterConfig) -> io::Result<BoxedHunterClient> {
    let bind_addr = if host.is_ipv6() {
        "[::]:0"
    } else {
        "0.0.0.0:0"
    };
    let udp = UdpSocket::bind(bind_addr)?;
    udp.set_nonblocking(true)?;
    let socket: Box<dyn DatagramSocket> = Box::new(udp);
    let clock: Box<dyn Clock> = Box::new(RealClock::new());
    HunterClient::connect(host, config, socket, clock)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_view_distance_covers_the_render_range() {
        // 16 steps of 16 units per 256-unit cell.
        for cells in [10, 42, 60, 120, 200] {
            let hello = hello_view_distance(cells, 0);
            assert!(i32::from(hello) * 16 >= cells * 256, "{cells} cells");
            assert_eq!(hello_view_distance(0, cells), hello);
        }
        assert_eq!(
            hello_view_distance(1024, 42),
            3648,
            "clamped to the wire maximum"
        );
        assert_eq!(hello_view_distance(0, 0), 32, "clamped to the wire minimum");
    }

    #[test]
    fn stale_count_splits_near_and_far() {
        use hnet_proto::interp::CreatureView;
        use hnet_proto::snapshot::AiFlags;
        let sample = |x: f32, time: u32, newest: u32| CreatureSample {
            id: 1,
            species: Ref::NONE,
            view: CreatureView {
                pos: [x, 0.0, 0.0],
                heading: 0.0,
                tilt_pitch: 0.0,
                tilt_roll: 0.0,
                clip: 0,
                clip_time: 0,
                flags: CreatureFlags::default(),
                health: Frac8(255),
                ai: AiFlags::default(),
                ai_player: 0,
                scale: 1.0,
            },
            time,
            newest,
        };
        let samples = [
            sample(100.0, 1000, 900),  // fresh
            sample(100.0, 1000, 2000), // newest ahead: fresh
            sample(100.0, 1000, 500),  // near, stale
            sample(9000.0, 1000, 500), // far, stale
            sample(9000.0, 1000, 600), // far, stale
        ];
        assert_eq!(count_stale(&samples, Some([0.0, 0.0])), (1, 2));
        assert_eq!(count_stale(&samples, None), (0, 3));
    }
    use crate::sim::{SimClock, VirtualNet, VirtualSocket};
    use crate::synthetic::{SyntheticBase, SYNTHETIC_SPECIES};
    use c2_core::frame::{local, shared};
    use hnet::authority::{KillReport, KillerShot, SpeciesRules, WeaponRules};
    use hnet::session::{Host, HostConfig, HostEvent, SessionData};
    use hnet_mods::ModSettings;
    use hnet_proto::clip::ClipTriple;
    use hnet_proto::msg::{
        CreatureFlags, CreatureLife, DropPoint, IdEntry, IdKind, IdTable, SoundMode, SpeciesClips,
        BASE_GAME_MOD,
    };
    use hnet_proto::rules::DhSpecies;
    use hnet_proto::snapshot::{AiFlags, CreatureEntry};
    use hnet_proto::types::{ContentId, PosXZ, Scale, Tilt};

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
        entries.push(IdEntry {
            kind: IdKind::Weapon,
            mod_index: BASE_GAME_MOD,
            id: weapon_id,
            species: None,
        });
        IdTable { entries }
    }

    fn weapon_ref(ids: &IdTable) -> Ref {
        let pos = ids
            .entries
            .iter()
            .position(|e| e.kind == IdKind::Weapon)
            .unwrap_or(0);
        Ref(pos as u16)
    }

    fn test_host_config(ids: IdTable) -> HostConfig {
        let data = SessionData {
            game_id: "c2-test".to_owned(),
            base_hash: [7u8; 32],
            engine: Engine::Test,
            engine_version: "0.11.0".to_owned(),
            mod_settings: ModSettings::default(),
            mods: Vec::new(),
        };
        let w_ref = weapon_ref(&ids);
        let mut cfg = HostConfig::new("TestHost", "Host", data, ids);
        cfg.weapons.insert(w_ref, WeaponRules::new(500, 1));
        cfg.species.insert(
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
        cfg
    }

    #[test]
    fn two_hunter_clients_sync_pose_shots_kills_trophies_and_collect_over_virtual_link() {
        let clock = SimClock::new();
        let net = VirtualNet::new();
        let Ok(host_addr) = "127.0.0.1:29171".parse() else {
            panic!("valid host addr");
        };
        let Ok(h1_addr) = "127.0.0.1:40101".parse() else {
            panic!("valid h1 addr");
        };
        let Ok(h2_addr) = "127.0.0.1:40102".parse() else {
            panic!("valid h2 addr");
        };

        let ids = test_ids();
        let w_ref = weapon_ref(&ids);
        let mut host = Host::<VirtualSocket, SimClock>::open(
            test_host_config(ids),
            net.bind(host_addr).expect("bind host"),
            clock.clone(),
        )
        .expect("open host");

        let mut cfg1 = HunterConfig::new("Hunter1", "0.11.0", "c2-test", [7u8; 32]);
        cfg1.engine = Engine::Test;
        let mut h1 = HunterClient::connect(
            host_addr,
            cfg1,
            net.bind(h1_addr).expect("bind h1"),
            clock.clone(),
        )
        .expect("connect h1");

        let mut cfg2 = HunterConfig::new("Hunter2", "0.11.0", "c2-test", [7u8; 32]);
        cfg2.engine = Engine::Test;
        let mut h2 = HunterClient::connect(
            host_addr,
            cfg2,
            net.bind(h2_addr).expect("bind h2"),
            clock.clone(),
        )
        .expect("connect h2");

        let mut base1 = SyntheticBase::new().expect("base1");
        let mut base2 = SyntheticBase::new().expect("base2");
        let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(s, _)| *s).collect();

        // Pump until both hunters enter lobby.
        for _ in 0..100 {
            clock.advance_ms(10);
            host.update().expect("host update");
            while host.poll_event().is_some() {}
            h1.step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            h2.step(&mut base2.hunt.herd, &base2.terrain, &species_ids)
                .expect("h2 step");
            host.flush();
            if *h1.state() == HunterState::Lobby && *h2.state() == HunterState::Lobby {
                break;
            }
        }
        assert_eq!(*h1.state(), HunterState::Lobby);
        assert_eq!(*h2.state(), HunterState::Lobby);
        assert_ne!(h1.player(), h2.player());

        // Set loadouts and start hunt with drop points so both hunters arrive alive.
        h1.set_loadout(&[w_ref], &[]).expect("h1 loadout");
        h2.set_loadout(&[w_ref], &[]).expect("h2 loadout");
        for _ in 0..20 {
            clock.advance_ms(10);
            host.update().expect("host update");
            while host.poll_event().is_some() {}
            h1.step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            h2.step(&mut base2.hunt.herd, &base2.terrain, &species_ids)
                .expect("h2 step");
            host.flush();
        }

        let p1_id = h1.player().expect("h1 player id");
        let p2_id = h2.player().expect("h2 player id");
        let drop1 = DropPoint {
            player: p1_id,
            pos: Pos::from_units(100.0, 0.0, -100.0),
            heading: Heading::from_degrees(0.0),
        };
        let drop2 = DropPoint {
            player: p2_id,
            pos: Pos::from_units(140.0, 0.0, -100.0),
            heading: Heading::from_degrees(180.0),
        };
        host.session_mut()
            .start_hunt(&[drop1, drop2], &[])
            .expect("start hunt");

        // Spawn creature 42 at (100, 0, -120) in shared coords (directly ahead of yaw 0 / -z).
        let creature = CreatureEntry {
            flags: CreatureFlags(CreatureFlags::GROUNDED).with_life(CreatureLife::Alive),
            pos: Pos::from_units(100.0, 0.0, -120.0),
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
            ai_player: hnet_proto::snapshot::NO_AI_PLAYER,
            scale: Scale::ONE,
        };
        host.session_mut()
            .spawn(42, Ref(1), 0, creature)
            .expect("spawn");

        // Place Hunter 1 at shared (100, 0, -100) looking along +x (shared yaw 0 => alpha = pi/2).
        let (l1x, l1z) = local(100.0, -100.0);
        base1.hunt.player.x = l1x;
        base1.hunt.player.y = 0.0;
        base1.hunt.player.z = l1z;
        base1.hunt.player.alpha = hunter_alpha(0.0);
        base1.hunt.player.beta = 0.0;

        let (l2x, l2z) = local(140.0, -100.0);
        base2.hunt.player.x = l2x;
        base2.hunt.player.y = 0.0;
        base2.hunt.player.z = l2z;
        base2.hunt.player.alpha = hunter_alpha(180.0);
        base2.hunt.player.beta = 0.0;

        // Pump until both are hunting and h2 sees h1 in remote_hunters.
        for i in 0..120 {
            clock.advance_ms(10);
            if *h1.state() == HunterState::Hunting {
                base1.hunt.player.z += if i % 2 == 0 { 0.05 } else { -0.05 };
                h1.sync_local_from_hunt(&base1.hunt, &[w_ref]);
            }
            if *h2.state() == HunterState::Hunting {
                h2.sync_local_from_hunt(&base2.hunt, &[w_ref]);
            }
            host.update().expect("host update");
            while host.poll_event().is_some() {}
            h1.step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            h2.step(&mut base2.hunt.herd, &base2.terrain, &species_ids)
                .expect("h2 step");
            host.flush();
        }
        assert_eq!(*h1.state(), HunterState::Hunting);
        assert_eq!(*h2.state(), HunterState::Hunting);
        assert_eq!(h1.life(), Life::Alive);
        assert_eq!(h2.remote_hunters().len(), 1);
        let remote1 = &h2.remote_hunters()[0];
        assert_eq!(Some(remote1.player), h1.player());
        assert_eq!(remote1.name, "Hunter1");
        assert!(remote1.figure.is_some());
        assert!((remote1.pos[0] - l1x).abs() < 1.0);
        assert!((remote1.pos[2] - l1z).abs() < 1.0);

        // Hunter 1 fires a shot hitting puppet 42 via send_events_from_hunt (PuppetHit + WeaponSound).
        let puppet_idx = base1
            .hunt
            .herd
            .chars
            .iter()
            .position(|c| c.puppet && (c.uid() & !PUPPET_UID) == 42)
            .expect("puppet 42 in h1 herd");
        let (cx, cz) = local(100.0, -120.0);
        let events = vec![
            GameEvent::WeaponSound {
                weapon: 0,
                sound: c2_core::game::weapon_anim::FIRE,
            },
            GameEvent::Impact {
                hit: Hit::Character {
                    index: puppet_idx,
                    mortal: true,
                },
                pos: [cx, base1.hunt.player.head_y, cz],
            },
            GameEvent::PuppetHit {
                uid: base1.hunt.herd.uid_of(puppet_idx),
                weapon: 0,
                damage: 100.0,
                mortal: true,
                dart: false,
            },
        ];
        let shot_ids = h1
            .send_events_from_hunt(&base1.hunt, &events, &[w_ref], &[])
            .expect("send events");
        assert_eq!(shot_ids.len(), 1);
        let shot_id = shot_ids[0];

        let mut host_accepted_shot = false;
        let mut h2_saw_shot = false;
        for _ in 0..40 {
            clock.advance_ms(10);
            host.update().expect("host update");
            while let Some(ev) = host.poll_event() {
                if let HostEvent::Shot { player, hits, .. } = ev {
                    if Some(player) == h1.player() && !hits.is_empty() {
                        host_accepted_shot = true;
                    }
                }
            }
            h1.step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            let out2 = h2
                .step(&mut base2.hunt.herd, &base2.terrain, &species_ids)
                .expect("h2 step");
            if out2
                .shots_seen
                .iter()
                .any(|s| Some(s.shooter) == h1.player() && s.shot == shot_id)
            {
                h2_saw_shot = true;
            }
            host.flush();
        }
        assert!(host_accepted_shot, "host should accept h1's shot");
        assert!(h2_saw_shot, "h2 should receive ShotSeen for h1's shot");

        // Host confirms kill and sends helicopter Collect.
        let p1_id = h1.player().expect("h1 player id");
        let kill_time = host.session().session_time();
        host.session_mut()
            .kill(KillReport {
                creature: 42,
                species: Ref(1),
                scale: Scale::ONE,
                at: Pos::from_units(100.0, 0.0, -120.0),
                time: kill_time,
                killer: Some(KillerShot {
                    player: p1_id,
                    shot: shot_id,
                }),
            })
            .expect("host kill");
        let hunt_id = host.session().hunt().expect("active hunt");
        host.session_mut()
            .collect(Collect {
                hunt: hunt_id,
                creature: 42,
                from: PosXZ::from_units(100.0, -120.0),
                at: Pos::from_units(100.0, 0.0, -120.0),
                start: kill_time,
                lift: 10,
                duration: 20,
            })
            .expect("host collect");

        let mut h1_got_kill = false;
        let mut h2_got_collect = false;
        for _ in 0..40 {
            clock.advance_ms(10);
            host.update().expect("host update");
            while host.poll_event().is_some() {}
            let out1 = h1
                .step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            let out2 = h2
                .step(&mut base2.hunt.herd, &base2.terrain, &species_ids)
                .expect("h2 step");
            if out1.kills.iter().any(|(k, _)| k.creature == 42) {
                h1_got_kill = true;
            }
            if out2.collects.iter().any(|c| c.creature == 42) {
                h2_got_collect = true;
            }
            host.flush();
        }
        assert!(h1_got_kill, "h1 should receive Kill");
        assert!(h2_got_collect, "h2 should receive helicopter Collect");

        // Hunter 1 evacuates -> trophy is banked in Trophies(Settled).
        let s1 = shared([l1x, 0.0, l1z]);
        assert!((s1[0] - 100.0).abs() < 1e-3);
        h1.evacuate([l1x, 0.0, l1z]).expect("evacuate");
        for _ in 0..10 {
            clock.advance_ms(10);
            host.update().expect("host update");
            while host.poll_event().is_some() {}
            h1.step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            h2.step(&mut base2.hunt.herd, &base2.terrain, &species_ids)
                .expect("h2 step");
            host.flush();
        }
        h1.complete_evacuation([l1x, 0.0, l1z])
            .expect("complete evacuation");
        let mut h1_banked = false;
        for _ in 0..40 {
            clock.advance_ms(10);
            host.update().expect("host update");
            while host.poll_event().is_some() {}
            let out1 = h1
                .step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            if out1
                .trophies
                .iter()
                .any(|s| s.banked.iter().any(|t| t.kill.creature == 42))
            {
                h1_banked = true;
            }
            h2.step(&mut base2.hunt.herd, &base2.terrain, &species_ids)
                .expect("h2 step");
            host.flush();
        }
        assert!(h1_banked, "h1 should bank trophy on evacuation");
    }

    #[test]
    fn knife_weapon_puppet_hit_sends_shot_with_puppet_coords() {
        let clock = SimClock::new();
        let net = VirtualNet::new();
        let host_addr: SocketAddr = "127.0.0.1:29172".parse().expect("host addr");
        let h1_addr: SocketAddr = "127.0.0.1:40103".parse().expect("h1 addr");

        let ids = test_ids();
        let w_ref = weapon_ref(&ids);
        let mut host = Host::<VirtualSocket, SimClock>::open(
            test_host_config(ids),
            net.bind(host_addr).expect("bind host"),
            clock.clone(),
        )
        .expect("open host");

        let mut cfg1 = HunterConfig::new("Hunter1", "0.11.0", "c2-test", [7u8; 32]);
        cfg1.engine = Engine::Test;
        let mut h1 = HunterClient::connect(
            host_addr,
            cfg1,
            net.bind(h1_addr).expect("bind h1"),
            clock.clone(),
        )
        .expect("connect h1");

        let mut base1 = SyntheticBase::new().expect("synthetic base");
        let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(name, _)| *name).collect();

        for _ in 0..20 {
            clock.advance_ms(10);
            host.update().expect("host update");
            h1.step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            host.flush();
        }
        assert_eq!(*h1.state(), HunterState::Lobby);
        h1.set_loadout(&[w_ref], &[]).expect("h1 loadout");
        for _ in 0..10 {
            clock.advance_ms(10);
            host.update().expect("host update");
            h1.step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            host.flush();
        }
        host.session_mut().start_hunt(&[], &[]).expect("start hunt");
        let (px, pz) = local(100.0, 0.0);
        base1.hunt.player.x = px;
        base1.hunt.player.y = 0.0;
        base1.hunt.player.z = pz;
        base1.hunt.player.alpha = hunter_alpha(0.0);
        base1.hunt.player.beta = 0.0;

        let (cx, cz) = local(100.0, -120.0);
        let y = base1.terrain.ground(100.0, -120.0);
        base1.hunt.player.beta =
            ((base1.hunt.player.y + base1.hunt.player.head_y - y) as f64).atan2(120.0) as f32;
        let entry = CreatureEntry {
            flags: CreatureFlags(CreatureLife::Alive as u8 | CreatureFlags::GROUNDED),
            pos: Pos::from_units(100.0, f64::from(y), -120.0),
            health: Frac8(255),
            scale: Scale::from_f32(1.0),
            ..Default::default()
        };
        host.session_mut()
            .spawn(42, Ref(1), 0, entry)
            .expect("spawn");

        for _ in 0..30 {
            clock.advance_ms(10);
            host.update().expect("host update");
            while host.poll_event().is_some() {}
            h1.step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            host.flush();
        }

        h1.arrive([px, 0.0, pz]).expect("arrive");
        for _ in 0..20 {
            clock.advance_ms(10);
            h1.sync_local_from_hunt(&base1.hunt, &[w_ref]);
            host.update().expect("host update");
            while host.poll_event().is_some() {}
            h1.step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            host.flush();
        }

        assert_eq!(h1.life(), Life::Alive);
        let puppet_uid = PUPPET_UID | 42;
        assert!(base1.hunt.herd.chars.iter().any(|c| c.uid() == puppet_uid));
        let puppet_pos = base1
            .hunt
            .herd
            .chars
            .iter()
            .find(|c| c.uid() == puppet_uid)
            .expect("puppet")
            .pos;
        assert!((puppet_pos[0] - cx).abs() < 1.0);
        assert!((puppet_pos[2] - cz).abs() < 1.0);

        let shot_ids = h1
            .send_events_from_hunt(
                &base1.hunt,
                &[GameEvent::PuppetHit {
                    uid: puppet_uid,
                    weapon: KNIFE_WEAPON,
                    damage: 100.0,
                    mortal: false,
                    dart: false,
                }],
                &[w_ref],
                &[],
            )
            .expect("send knife hit");
        assert_eq!(shot_ids.len(), 1, "KNIFE_WEAPON PuppetHit must send a shot");

        let mut saw_puppet_impact = false;
        for _ in 0..20 {
            clock.advance_ms(10);
            host.update().expect("host update");
            while let Some(ev) = host.poll_event() {
                if let HostEvent::Shot { seen, .. } = ev {
                    let s = shared(puppet_pos);
                    let expected = Pos::from_units(s[0], s[1], s[2]).to_units();
                    for imp in &seen.impacts {
                        if matches!(imp.target, ImpactTarget::Creature { creature: 42, .. }) {
                            let got = imp.point.to_units();
                            assert!(
                                (got[0] - expected[0]).abs() < 1.0
                                    && (got[2] - expected[2]).abs() < 1.0,
                                "impact point {got:?} should match puppet pos {expected:?}, not player eye"
                            );
                            saw_puppet_impact = true;
                        }
                    }
                }
            }
            h1.step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            host.flush();
        }
        assert!(
            saw_puppet_impact,
            "host should receive knife PuppetHit impact"
        );
    }

    #[test]
    fn delayed_projectile_impact_uses_last_fired_weapon() {
        let clock = SimClock::new();
        let net = VirtualNet::new();
        let host_addr: SocketAddr = "127.0.0.1:29173".parse().expect("host addr");
        let h1_addr: SocketAddr = "127.0.0.1:40104".parse().expect("h1 addr");

        let ids = test_ids();
        let w_ref = weapon_ref(&ids);
        let mut host = Host::<VirtualSocket, SimClock>::open(
            test_host_config(ids),
            net.bind(host_addr).expect("bind host"),
            clock.clone(),
        )
        .expect("open host");

        let mut cfg1 = HunterConfig::new("Hunter1", "0.11.0", "c2-test", [7u8; 32]);
        cfg1.engine = Engine::Test;
        let mut h1 = HunterClient::connect(
            host_addr,
            cfg1,
            net.bind(h1_addr).expect("bind h1"),
            clock.clone(),
        )
        .expect("connect h1");

        let mut base1 = SyntheticBase::new().expect("synthetic base");
        let species_ids: Vec<&str> = SYNTHETIC_SPECIES.iter().map(|(name, _)| *name).collect();

        for _ in 0..20 {
            clock.advance_ms(10);
            host.update().expect("host update");
            h1.step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            host.flush();
        }
        host.session_mut().start_hunt(&[], &[]).expect("start hunt");
        for _ in 0..30 {
            clock.advance_ms(10);
            host.update().expect("host update");
            h1.step(&mut base1.hunt.herd, &base1.terrain, &species_ids)
                .expect("h1 step");
            host.flush();
        }

        let (px, pz) = local(100.0, 200.0);
        base1.hunt.player.x = px;
        base1.hunt.player.y = 0.0;
        base1.hunt.player.z = pz;
        h1.arrive([px, 0.0, pz]).expect("arrive");
        h1.sync_local_from_hunt(&base1.hunt, &[w_ref]);

        // Tick 1: weapon fires (WeaponSound), projectile still in flight (no Impact yet).
        let fired = h1
            .send_events_from_hunt(
                &base1.hunt,
                &[GameEvent::WeaponSound {
                    weapon: 0,
                    sound: c2_core::game::weapon_anim::FIRE,
                }],
                &[w_ref],
                &[],
            )
            .expect("tick 1 fire");
        assert_eq!(fired.len(), 1);

        // Idle tick: no WeaponSound and no Impact -> must not emit a spurious Shot.
        let idle = h1
            .send_events_from_hunt(&base1.hunt, &[], &[w_ref], &[])
            .expect("idle tick");
        assert!(idle.is_empty());

        // Later tick: delayed projectile Impact arrives without WeaponSound.
        let (ix, iz) = local(120.0, 220.0);
        let delayed = h1
            .send_events_from_hunt(
                &base1.hunt,
                &[GameEvent::Impact {
                    hit: Hit::Ground,
                    pos: [ix, 0.0, iz],
                }],
                &[w_ref],
                &[],
            )
            .expect("delayed impact");
        assert_eq!(
            delayed.len(),
            1,
            "delayed projectile Impact on a later tick must not be dropped"
        );
    }
}
