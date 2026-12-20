//! Observer session adapter for `HuntView` (P6).
//!
//! Connects as a read-only observer, receives creature and weather state from
//! `c2-multiplayer::observer::ObserverClient`, and updates `Hunt::herd` puppets
//! during `run_ticks`. Never logs peer IP addresses.

use std::net::SocketAddr;

use anyhow::{Context, Result};
use c2_core::area::Area;
use c2_core::game::{GameEvent, Hunt};
use c2_formats::map::Map;
use c2_multiplayer::extraction::ExtractionPoints;
use c2_multiplayer::feed::{scoreboard, ScoreRow, SessionEvent};
use c2_multiplayer::hnet::session::HostPhase;
use c2_multiplayer::hnet_proto::ground::{Rule, Terrain};
use c2_multiplayer::hnet_proto::interp::WorldView;
use c2_multiplayer::hnet_proto::msg::{DropPoint, IdTable, LobbySettings, ShotSeen};
use c2_multiplayer::hnet_proto::types::{Reason, Ref};
use c2_multiplayer::host::HOST_PLAYER_ID;
use c2_multiplayer::hunter::{HunterState, RemoteHunter};
use c2_multiplayer::observer::{connect_udp, BoxedObserverClient, ObserverConfig, ObserverState};
use c2_multiplayer::stats::{ClientNetStats, NetStats};
use c2_multiplayer::synthetic::grid_from_map;

use super::host::HostSession;
use super::hunter::HunterSession;

struct ObserverInner {
    client: BoxedObserverClient,
    terrain: Terrain,
    species_ids: Vec<String>,
    has_mods: bool,
    has_balance_file: bool,
}

enum SessionInner {
    Observer(Box<ObserverInner>),
    Hunter(Box<HunterSession>),
    Host(Box<HostSession>),
}

/// Session metadata needed to launch `HuntView` with host settings and drops.
#[derive(Clone, Debug, Default)]
pub struct LaunchInfo {
    pub settings: Option<LobbySettings>,
    pub ids: Option<IdTable>,
    pub player: Option<u8>,
    pub player_weapons: Vec<Ref>,
    pub drops: Vec<DropPoint>,
}

/// A formatted chat line received from a multiplayer session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatLine {
    /// Display name of the sender (never an IP address).
    pub sender: String,
    /// Cleaned chat text.
    pub text: String,
}

const MAX_CHAT_HISTORY: usize = 64;

/// PC-side multiplayer session driving either a read-only observer or an active [`HunterSession`].
pub struct ObserverSession {
    inner: SessionInner,
    chat_log: Vec<ChatLine>,
    cached_state: ObserverState,
    pending_shots: Vec<ShotSeen>,
    /// Hunt events the session produced itself (the host's kill of this hunter).
    pending_events: Vec<GameEvent>,
    drop_point: Option<([f32; 3], f32)>,
    /// What the others did, for the kill feed and the results.
    session_events: Vec<SessionEvent>,
    /// The map's extraction points and whether the exit is limited to them.
    extraction: ExtractionPoints,
    /// Where this hunter's own supply bag lies (C2RS local), until picked up.
    own_bag: Option<[f32; 3]>,
    /// When the last supply drop was asked for (the host allows one per
    /// `SUPPLY_INTERVAL_MS`; refused here first).
    last_supply: Option<std::time::Instant>,
}

impl ObserverSession {
    /// Connects to `host` over UDP as a read-only observer.
    pub fn connect_udp(
        host: SocketAddr,
        config: ObserverConfig,
        map: &Map,
        species_ids: Vec<String>,
    ) -> Result<Self> {
        let client = connect_udp(host, config).context("failed to connect observer UDP socket")?;
        let mut sess = Self::with_client(client, map, species_ids)?;
        if let SessionInner::Observer(obs) = &mut sess.inner {
            obs.has_mods = crate::cli::has_mods();
            obs.has_balance_file = crate::cli::has_balance_file();
        }
        Ok(sess)
    }

    /// Wraps an already-constructed [`BoxedObserverClient`] (e.g. over a virtual link in tests).
    pub fn with_client(
        client: BoxedObserverClient,
        map: &Map,
        species_ids: Vec<String>,
    ) -> Result<Self> {
        let grid = grid_from_map(map).context("failed to build shared terrain grid from map")?;
        let cached_state = client.state().clone();
        Ok(Self {
            inner: SessionInner::Observer(Box::new(ObserverInner {
                client,
                terrain: Terrain {
                    grid,
                    rule: Rule::M,
                },
                species_ids,
                has_mods: false,
                has_balance_file: false,
            })),
            chat_log: Vec::new(),
            cached_state,
            pending_shots: Vec::new(),
            pending_events: Vec::new(),
            drop_point: None,
            session_events: Vec::new(),
            extraction: ExtractionPoints::default(),
            own_bag: None,
            last_supply: None,
        })
    }

    /// Wraps an active [`HunterSession`] so `HuntView` can run it through `ObserverSession`.
    pub fn from_hunter(hunter: HunterSession) -> Self {
        let cached_state = map_hunter_state(hunter.state());
        Self {
            inner: SessionInner::Hunter(Box::new(hunter)),
            chat_log: Vec::new(),
            cached_state,
            pending_shots: Vec::new(),
            pending_events: Vec::new(),
            drop_point: None,
            session_events: Vec::new(),
            extraction: ExtractionPoints::default(),
            own_bag: None,
            last_supply: None,
        }
    }

    /// Wraps an authoritative [`HostSession`] so `HuntView` can run it through `ObserverSession`.
    pub fn from_host(host: HostSession) -> Self {
        let cached_state = map_host_phase(host.phase());
        Self {
            inner: SessionInner::Host(Box::new(host)),
            chat_log: Vec::new(),
            cached_state,
            pending_shots: Vec::new(),
            pending_events: Vec::new(),
            drop_point: None,
            session_events: Vec::new(),
            extraction: ExtractionPoints::default(),
            own_bag: None,
            last_supply: None,
        }
    }

    /// Polls lobby events without requiring a `Hunt` or `Area`.
    pub fn step_lobby(&mut self) -> Result<()> {
        let res = match &mut self.inner {
            SessionInner::Observer(obs) => {
                let mut herd = c2_core::dino::Herd::default();
                let refs: Vec<&str> = obs.species_ids.iter().map(String::as_str).collect();
                obs.client
                    .step(&mut herd, &obs.terrain, &refs)
                    .context("observer lobby step failed")
            }
            SessionInner::Hunter(hunter) => hunter.step_lobby(),
            SessionInner::Host(host) => host.step_lobby(),
        };
        self.refresh_state();
        res
    }

    /// Steps the session once without tick events (read-only observer or idle hunter sync).
    pub fn step(&mut self, hunt: &mut Hunt) -> Result<()> {
        self.step_events(hunt, &[])
    }

    /// Steps the session once with the tick's [`GameEvent`]s, syncing local hunter state
    /// and shots (in hunter mode) and updating `hunt.herd` puppets from the latest snapshot.
    pub fn step_events(&mut self, hunt: &mut Hunt, events: &[GameEvent]) -> Result<()> {
        self.step_inner(hunt, None, events)
    }

    /// Steps the session once with the tick's [`GameEvent`]s and [`Area`] context
    /// (required when running an authoritative [`HostSession`]).
    pub fn step_events_with_area(
        &mut self,
        hunt: &mut Hunt,
        area: &Area,
        events: &[GameEvent],
    ) -> Result<()> {
        self.step_inner(hunt, Some(area), events)
    }

    fn step_inner(
        &mut self,
        hunt: &mut Hunt,
        area: Option<&Area>,
        events: &[GameEvent],
    ) -> Result<()> {
        let res = match &mut self.inner {
            SessionInner::Observer(obs) => {
                c2_core::game::validate_session(
                    obs.has_mods,
                    hunt.hooks.is_some(),
                    obs.has_balance_file,
                )
                .map_err(|e| anyhow::anyhow!("{e}"))?;
                if !hunt.opts.session {
                    hunt.opts.session = true;
                    hunt.opts.apply_session_rules();
                }
                let refs: Vec<&str> = obs.species_ids.iter().map(String::as_str).collect();
                obs.client
                    .step(&mut hunt.herd, &obs.terrain, &refs)
                    .context("observer client step failed")?;
                Ok(())
            }
            SessionInner::Hunter(hunter) => {
                hunter.step(hunt, events)?;
                let lines: Vec<ChatLine> = hunter
                    .last_output()
                    .chat
                    .iter()
                    .map(|(player, _, text)| ChatLine {
                        sender: hunter.player_name(*player),
                        text: text.clone(),
                    })
                    .collect();
                let shots = hunter.last_output().shots_seen.clone();
                let me = hunter.client().player();
                let killed = hunter
                    .last_output()
                    .hunter_killed
                    .iter()
                    .any(|k| Some(k.victim) == me);
                if let (true, Some(area)) = (killed, area) {
                    // A creature killed this hunter on the host: the death runs here.
                    hunt.killed_by_host(area, c2_core::dino::hunt::KILL, &mut self.pending_events);
                }
                let evs = hunter.last_output().session_events();
                self.hear_calls(&evs);
                self.hear_world(hunt);
                self.session_events.extend(evs);
                self.push_chat(lines);
                self.pending_shots.extend(shots);
                Ok(())
            }
            SessionInner::Host(host) => {
                let area = area.context("host session step requires area context")?;
                host.step(hunt, area, events)?;
                let lines: Vec<ChatLine> = host
                    .last_output()
                    .chat
                    .iter()
                    .map(|(player, _, text)| ChatLine {
                        sender: host.player_name(*player),
                        text: text.clone(),
                    })
                    .collect();
                let shots: Vec<ShotSeen> = host
                    .last_output()
                    .shots
                    .iter()
                    .map(|(_, seen, _)| seen.clone())
                    .collect();
                let evs = host.last_output().session_events();
                self.hear_calls(&evs);
                self.session_events.extend(evs);
                self.push_chat(lines);
                self.pending_shots.extend(shots);
                Ok(())
            }
        };
        hunt.respawn_hold = self.respawn_held();
        self.refresh_state();
        res
    }

    /// Other hunters' calls are heard where they were made.
    fn hear_calls(&mut self, events: &[SessionEvent]) {
        let me = self.local_player();
        for ev in events {
            let SessionEvent::Call(c) = ev else { continue };
            if Some(c.player) == me {
                continue;
            }
            let idx = match &self.inner {
                SessionInner::Hunter(h) => h.call_index(c.call),
                SessionInner::Host(h) => h.call_index(c.call),
                SessionInner::Observer(_) => None,
            };
            let Some(idx) = idx else { continue };
            let u = c.pos.to_units();
            let (x, z) = c2_core::frame::local(f64::from(u[0]), f64::from(u[2]));
            self.pending_events.push(GameEvent::Call {
                call: 10 + idx as i32,
                variant: usize::from(c.variant),
                pos: Some([x, u[1], z]),
            });
        }
    }

    /// Calls a supply drop at `at` (C2RS local); the bag is picked up by walking to it.
    pub fn request_supply(&mut self, at: [f32; 3]) -> Result<()> {
        if self.own_bag.is_some() {
            anyhow::bail!("a supply bag is already waiting");
        }
        let since = self.last_supply.map(|t| t.elapsed().as_millis());
        if let Some(wait) = supply_wait_ms(since) {
            anyhow::bail!("the helicopter is not back yet ({} s)", wait.div_ceil(1000));
        }
        match &mut self.inner {
            SessionInner::Hunter(h) => h
                .client_mut()
                .send_supply_drop(at)
                .context("supply drop refused")?,
            SessionInner::Host(h) => h.local_supply_drop(at)?,
            SessionInner::Observer(_) => anyhow::bail!("observers cannot call supplies"),
        }
        self.own_bag = Some(at);
        self.last_supply = Some(std::time::Instant::now());
        Ok(())
    }

    /// Where this hunter's own supply bag lies.
    pub fn own_bag(&self) -> Option<[f32; 3]> {
        self.own_bag
    }

    /// Takes the bag when the hunter stands at it, telling the others; whether it was taken.
    pub fn pick_up_bag(&mut self, pos: [f32; 3]) -> bool {
        let Some(bag) = self.own_bag else {
            return false;
        };
        let d = (bag[0] - pos[0]).hypot(bag[2] - pos[2]);
        if d > 3.0 * c2_core::CELL {
            return false;
        }
        let sent = match &mut self.inner {
            SessionInner::Hunter(h) => h
                .client_mut()
                .send_action(c2_multiplayer::hnet_proto::msg::Action::SupplyPickedUp, 0)
                .is_ok(),
            SessionInner::Host(h) => h.local_supply_picked_up().is_ok(),
            SessionInner::Observer(_) => false,
        };
        if sent {
            self.own_bag = None;
        }
        sent
    }

    /// Takes what the others did since the last call (kills, extractions, calls,
    /// the hunt's end).
    pub fn drain_session_events(&mut self) -> Vec<SessionEvent> {
        std::mem::take(&mut self.session_events)
    }

    /// The local player's id (the host player's in host mode).
    pub fn local_player(&self) -> Option<u8> {
        match &self.inner {
            SessionInner::Observer(obs) => obs.client.client().player(),
            SessionInner::Hunter(h) => h.client().player(),
            SessionInner::Host(_) => Some(HOST_PLAYER_ID),
        }
    }

    /// The roster ranked for the scoreboard.
    pub fn scoreboard(&self) -> Vec<ScoreRow> {
        let local = self.local_player();
        match &self.inner {
            SessionInner::Observer(obs) => {
                let roster: Vec<_> = obs.client.client().roster().values().cloned().collect();
                scoreboard(&roster, local)
            }
            SessionInner::Hunter(h) => {
                let roster: Vec<_> = h.client().client().roster().values().cloned().collect();
                scoreboard(&roster, local)
            }
            SessionInner::Host(host) => scoreboard(&host.adapter().session().roster(), local),
        }
    }

    /// Display name of `player` in this session.
    pub fn player_label(&self, player: u8) -> String {
        match &self.inner {
            SessionInner::Observer(obs) => obs
                .client
                .client()
                .roster()
                .get(&player)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| format!("Player {player}")),
            SessionInner::Hunter(h) => h.player_name(player),
            SessionInner::Host(host) => host.player_name(player),
        }
    }

    /// The species index (the herd's `ctype`) a wire species ref stands for.
    pub fn species_ctype(&self, species: Ref) -> Option<usize> {
        match &self.inner {
            SessionInner::Observer(obs) => obs.client.species().ctype_for(species),
            SessionInner::Hunter(h) => h.client().species().ctype_for(species),
            SessionInner::Host(host) => host.ctype_of(species),
        }
    }

    /// Ends the hunt for everyone (host only).
    pub fn end_hunt_for_all(&mut self) -> Result<()> {
        match &mut self.inner {
            SessionInner::Host(host) => host.end_hunt(),
            _ => Ok(()),
        }
    }

    /// Tells the clients of lightning at (`x`, `z`) in the shared frame (a host only).
    pub fn share_lightning(&mut self, x: f64, z: f64) {
        if let SessionInner::Host(host) = &mut self.inner {
            let _ = host.adapter_mut().send_lightning(x, z, 1.0);
        }
    }

    /// What a client hears of the host's world this step: its creatures'
    /// sounds at the puppets, and lightning as a bolt and thunder by distance.
    fn hear_world(&mut self, hunt: &Hunt) {
        let SessionInner::Hunter(h) = &self.inner else {
            return;
        };
        let out = h.last_output();
        self.pending_events
            .extend(c2_multiplayer::world_fx::puppet_sound_events(
                &out.creature_sounds,
                &hunt.herd,
            ));
        let p = &hunt.player;
        for l in &out.lightning {
            let (at, distance) = c2_multiplayer::world_fx::strike_for(l, [p.x, p.y, p.z]);
            crate::look::with(|look| {
                if look.bolts.len() < 16 {
                    look.bolts.push(at);
                }
                if look.thunder.len() < 16 {
                    look.thunder.push(distance);
                }
            });
        }
    }

    /// The remote players a host can mute, kick or ban (empty for a client).
    pub fn moderation_rows(&self) -> Vec<(u8, String, bool)> {
        match &self.inner {
            SessionInner::Host(h) => h.moderation_rows(),
            _ => Vec::new(),
        }
    }

    /// Mutes, kicks or bans a player (a host only); the line to show.
    pub fn moderate(&mut self, action: c2_multiplayer::moderation::ModAction) -> Result<String> {
        match &mut self.inner {
            SessionInner::Host(h) => h.moderate(action),
            _ => anyhow::bail!("only the host moderates"),
        }
    }

    /// Whether this is the host of the session.
    pub fn is_host(&self) -> bool {
        matches!(self.inner, SessionInner::Host(_))
    }

    /// Sets the map's extraction points.
    pub fn set_extraction(&mut self, extraction: ExtractionPoints) {
        self.extraction = extraction;
    }

    /// Where the hunter may leave.
    pub fn extraction(&self) -> &ExtractionPoints {
        &self.extraction
    }

    /// Takes the hunt events the session itself produced this step.
    pub fn drain_events(&mut self) -> Vec<GameEvent> {
        std::mem::take(&mut self.pending_events)
    }

    fn push_chat(&mut self, lines: Vec<ChatLine>) {
        if lines.is_empty() {
            return;
        }
        self.chat_log.extend(lines);
        if self.chat_log.len() > MAX_CHAT_HISTORY {
            let excess = self.chat_log.len() - MAX_CHAT_HISTORY;
            self.chat_log.drain(..excess);
        }
    }

    /// Sends a chat line if this session is a host or active hunter.
    pub fn send_chat(&mut self, line: &str) -> Result<()> {
        match &mut self.inner {
            SessionInner::Observer(_) => {
                anyhow::bail!("read-only observers cannot send chat")
            }
            SessionInner::Hunter(hunter) => hunter.chat(line),
            SessionInner::Host(host) => host.chat(line),
        }
    }

    /// Whether this session supports sending chat (host or active hunter).
    pub fn can_chat(&self) -> bool {
        !matches!(self.inner, SessionInner::Observer(_))
    }

    /// Recent chat lines received in this session.
    pub fn chat_log(&self) -> &[ChatLine] {
        &self.chat_log
    }

    fn refresh_state(&mut self) {
        self.cached_state = match &self.inner {
            SessionInner::Observer(obs) => obs.client.state().clone(),
            SessionInner::Hunter(hunter) => map_hunter_state(hunter.state()),
            SessionInner::Host(host) => map_host_phase(host.phase()),
        };
    }

    /// Current connection lifecycle state across observer, hunter, and host modes.
    pub fn state(&self) -> &ObserverState {
        &self.cached_state
    }

    /// Latest remote hunters (excluding the local player).
    pub fn remote_hunters(&self) -> &[RemoteHunter] {
        match &self.inner {
            SessionInner::Observer(_) => &[],
            SessionInner::Hunter(hunter) => hunter.remote_hunters(),
            SessionInner::Host(host) => host.remote_hunters(),
        }
    }

    /// Drains remote hunter shots received since the last call.
    pub fn drain_shots_seen(&mut self) -> Vec<ShotSeen> {
        std::mem::take(&mut self.pending_shots)
    }

    /// Sets the local player's initial spawn `(pos, alpha)` from `HUNT_START` drops.
    /// The point is also where the hunter re-enters after a death.
    pub fn set_drop_point(&mut self, pos: [f32; 3], alpha: f32) {
        self.drop_point = Some((pos, alpha));
        match &mut self.inner {
            SessionInner::Hunter(hunter) => hunter.client_mut().set_respawn_point(pos),
            SessionInner::Host(host) => host.set_respawn_point(pos),
            SessionInner::Observer(_) => {}
        }
    }

    /// Whether a dead local hunter still waits for the host's respawn, so the hunt
    /// is not restarted yet.
    pub fn respawn_held(&self) -> bool {
        match &self.inner {
            SessionInner::Hunter(hunter) => hunter.client().respawn_held(),
            SessionInner::Host(host) => host.respawn_held(),
            SessionInner::Observer(_) => false,
        }
    }

    /// Returns the initial spawn `(pos, alpha)` if set from `HUNT_START`.
    pub fn drop_point(&self) -> Option<([f32; 3], f32)> {
        self.drop_point
    }

    /// Collects host settings, id table, loadout, and drop points for launching `HuntView`.
    pub fn launch_info(&self) -> LaunchInfo {
        match &self.inner {
            SessionInner::Observer(obs) => {
                let c = obs.client.client();
                let start = c.hunt();
                let player = c.player();
                let player_weapons = player
                    .and_then(|p| c.roster().get(&p))
                    .map(|info| info.weapons.clone())
                    .unwrap_or_default();
                LaunchInfo {
                    settings: start
                        .map(|s| s.settings.clone())
                        .or_else(|| c.lobby().cloned()),
                    ids: c.ids().cloned(),
                    player,
                    player_weapons,
                    drops: start.map(|s| s.drops.clone()).unwrap_or_default(),
                }
            }
            SessionInner::Hunter(hunter) => {
                let c = hunter.client().client();
                let start = c.hunt();
                let player = c.player();
                let player_weapons = player
                    .and_then(|p| c.roster().get(&p))
                    .map(|info| info.weapons.clone())
                    .unwrap_or_default();
                LaunchInfo {
                    settings: start
                        .map(|s| s.settings.clone())
                        .or_else(|| c.lobby().cloned()),
                    ids: c.ids().cloned(),
                    player,
                    player_weapons,
                    drops: start.map(|s| s.drops.clone()).unwrap_or_default(),
                }
            }
            SessionInner::Host(host) => {
                let s = host.adapter().session();
                let player = Some(HOST_PLAYER_ID);
                let player_weapons = s
                    .player(HOST_PLAYER_ID)
                    .map(|info| info.weapons.clone())
                    .unwrap_or_default();
                LaunchInfo {
                    settings: Some(s.lobby().clone()),
                    ids: Some(s.ids().clone()),
                    player,
                    player_weapons,
                    drops: host.drops().to_vec(),
                }
            }
        }
    }

    /// Last mod join decision computed on `SESSION_INFO`, if any.
    pub fn last_decision(&self) -> Option<&c2_multiplayer::hnet_mods::decision::JoinDecision> {
        match &self.inner {
            SessionInner::Observer(obs) => obs.client.last_decision(),
            SessionInner::Hunter(hunter) => hunter.last_decision(),
            SessionInner::Host(_) => None,
        }
    }

    /// Latest sampled world/weather state, if hunting.
    pub fn world(&self) -> Option<&WorldView> {
        match &self.inner {
            SessionInner::Observer(obs) => obs.client.world(),
            SessionInner::Hunter(hunter) => hunter.world(),
            SessionInner::Host(_) => None,
        }
    }

    /// Active [`HunterSession`], if this session is in hunter mode.
    pub fn hunter(&self) -> Option<&HunterSession> {
        match &self.inner {
            SessionInner::Hunter(hunter) => Some(hunter),
            SessionInner::Observer(_) | SessionInner::Host(_) => None,
        }
    }

    /// Mutable access to the active [`HunterSession`], if in hunter mode.
    pub fn hunter_mut(&mut self) -> Option<&mut HunterSession> {
        match &mut self.inner {
            SessionInner::Hunter(hunter) => Some(hunter),
            SessionInner::Observer(_) | SessionInner::Host(_) => None,
        }
    }

    /// Authoritative [`HostSession`], if this session is in host mode.
    pub fn host(&self) -> Option<&HostSession> {
        match &self.inner {
            SessionInner::Host(host) => Some(host),
            SessionInner::Observer(_) | SessionInner::Hunter(_) => None,
        }
    }

    /// Mutable access to the authoritative [`HostSession`], if in host mode.
    pub fn host_mut(&mut self) -> Option<&mut HostSession> {
        match &mut self.inner {
            SessionInner::Host(host) => Some(host),
            SessionInner::Observer(_) | SessionInner::Hunter(_) => None,
        }
    }

    /// Current client-side network diagnostics (default for host sessions).
    pub fn stats(&self) -> ClientNetStats {
        match &self.inner {
            SessionInner::Observer(obs) => obs.client.stats(),
            SessionInner::Hunter(hunter) => hunter.stats(),
            SessionInner::Host(_) => ClientNetStats::default(),
        }
    }

    /// Unified network diagnostics for the active session (host or client).
    pub fn net_stats(&self) -> NetStats {
        match &self.inner {
            SessionInner::Observer(obs) => NetStats::Client(obs.client.stats()),
            SessionInner::Hunter(hunter) => NetStats::Client(hunter.stats()),
            SessionInner::Host(host) => NetStats::Host(host.stats()),
        }
    }
}

fn map_hunter_state(state: &HunterState) -> ObserverState {
    match state {
        HunterState::Connecting => ObserverState::Connecting,
        HunterState::Joining => ObserverState::Joining,
        HunterState::Lobby => ObserverState::Lobby,
        HunterState::Hunting => ObserverState::Hunting,
        HunterState::Ended(reason, msg) => ObserverState::Ended(*reason, msg.clone()),
    }
}

fn map_host_phase(phase: HostPhase) -> ObserverState {
    match phase {
        HostPhase::Lobby => ObserverState::Lobby,
        HostPhase::Loading | HostPhase::Hunting => ObserverState::Hunting,
        HostPhase::Closed => {
            ObserverState::Ended(Reason::SessionEnded, "Host session closed".to_owned())
        }
    }
}

/// How long a supply drop must still wait (`None`: it may be called), given
/// the ms since the last call.
fn supply_wait_ms(since_last_ms: Option<u128>) -> Option<u32> {
    let interval = u128::from(c2_multiplayer::hnet_proto::limits::SUPPLY_INTERVAL_MS);
    let left = interval.saturating_sub(since_last_ms?);
    (left > 0).then_some(left as u32)
}

#[cfg(test)]
mod supply_tests {
    use super::supply_wait_ms;

    #[test]
    fn supply_drops_wait_out_the_hosts_interval() {
        assert_eq!(supply_wait_ms(None), None);
        assert_eq!(supply_wait_ms(Some(1_000)), Some(9_000));
        assert_eq!(supply_wait_ms(Some(10_000)), None);
    }
}
