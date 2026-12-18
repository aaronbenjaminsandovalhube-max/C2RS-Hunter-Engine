//! Authoritative host session adapter for `HuntView` (P10).
//!
//! Wraps `c2_multiplayer::host::BoxedHostAdapter` so `HuntView` can host a
//! multiplayer session, syncing `Hunt::herd` creatures, weather, and local
//! hunter state/events during `run_ticks`. Never logs peer IP addresses.

use std::net::SocketAddr;
use std::path::Path;

use anyhow::{Context, Result};
use c2_core::area::Area;
use c2_core::frame::{local, shared};
use c2_core::game::{GameEvent, Hunt};
use c2_formats::map::Map;
use c2_multiplayer::hnet::authority::{HitEffect, KillReport, KillerShot};
use c2_multiplayer::hnet::session::HostPhase;
use c2_multiplayer::hnet_proto::ground::Terrain;
use c2_multiplayer::hnet_proto::msg::{DropPoint, IdKind, Kill, LobbySettings};
use c2_multiplayer::hnet_proto::types::{Pos, Ref, Scale, Stance};
use c2_multiplayer::host::{
    bind_udp, BoxedHostAdapter, HostAdapterConfig, HostBaseKind, HostStepOutput, HOST_PLAYER_ID,
};
use c2_multiplayer::hunter::RemoteHunter;
use c2_multiplayer::stats::{host_net_stats, HostNetStats};
use c2_multiplayer::synthetic::grid_from_map;

/// PC-side authoritative host session driving [`BoxedHostAdapter`] against a map's [`Terrain`].
pub struct HostSession {
    adapter: BoxedHostAdapter,
    species_ids: Vec<String>,
    weapon_refs: Vec<Ref>,
    call_refs: Vec<Ref>,
    last_output: HostStepOutput,
    has_mods: bool,
    has_balance_file: bool,
    /// Drop points of the current hunt, as handed to the host authority.
    drops: Vec<DropPoint>,
    /// Kill-feed lines for the host's screen: remote hunters' kills of this step.
    feed: Vec<String>,
    /// When the remote hunters were last logged (diagnostics).
    last_diag: Option<std::time::Instant>,
}

impl HostSession {
    /// Binds a UDP host socket at `addr` and wraps the resulting [`BoxedHostAdapter`].
    pub fn bind_udp(
        addr: SocketAddr,
        config: HostAdapterConfig,
        map: &Map,
        species_ids: Vec<String>,
        weapon_refs: Vec<Ref>,
        call_refs: Vec<Ref>,
    ) -> Result<Self> {
        let adapter = bind_udp(addr, config).context("failed to bind host UDP socket")?;
        let mut sess = Self::with_adapter(adapter, map, species_ids, weapon_refs, call_refs)?;
        sess.has_mods = crate::cli::has_mods();
        sess.has_balance_file = crate::cli::has_balance_file();
        Ok(sess)
    }

    /// Wraps an already-constructed [`BoxedHostAdapter`] (e.g. over a virtual link in tests).
    pub fn with_adapter(
        mut adapter: BoxedHostAdapter,
        map: &Map,
        species_ids: Vec<String>,
        weapon_refs: Vec<Ref>,
        call_refs: Vec<Ref>,
    ) -> Result<Self> {
        let grid = grid_from_map(map).context("failed to build shared terrain grid from map")?;
        let rule = adapter.base().rule();
        adapter.set_ground(Box::new(Terrain { grid, rule }));
        Ok(Self {
            adapter,
            species_ids,
            weapon_refs,
            call_refs,
            last_output: HostStepOutput::default(),
            has_mods: false,
            has_balance_file: false,
            drops: Vec::new(),
            feed: Vec::new(),
            last_diag: None,
        })
    }

    /// Polls lobby events without requiring a `Hunt` or `Area`.
    pub fn step_lobby(&mut self) -> Result<()> {
        let out = self
            .adapter
            .step_lobby()
            .context("host lobby step failed")?;
        for (player, reason) in &out.left {
            tracing::warn!(player, ?reason, "player left multiplayer lobby");
        }
        self.last_output = out;
        Ok(())
    }

    /// Steps the host once: validates session rules, drives `HostAdapter::step`,
    /// applies accepted remote shots to `hunt.herd.chars`, reports lethal kills
    /// and host-authored kill events, and records any banked trophies for the host player.
    pub fn step(&mut self, hunt: &mut Hunt, area: &Area, events: &[GameEvent]) -> Result<()> {
        c2_core::game::validate_session(self.has_mods, hunt.hooks.is_some(), self.has_balance_file)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        if !hunt.opts.session {
            hunt.opts.session = true;
            hunt.opts.apply_session_rules();
        }

        let refs: Vec<&str> = self.species_ids.iter().map(String::as_str).collect();
        let out = self
            .adapter
            .step(
                hunt,
                area,
                events,
                &refs,
                &self.weapon_refs,
                &self.call_refs,
            )
            .context("host adapter step failed")?;

        self.feed.clear();
        for (player, seen, hits) in &out.shots {
            let weapon = self.weapon_refs.iter().position(|&r| r == seen.weapon);
            // The shot is heard by the animals as one of the host's own.
            if let Some(weapon) = weapon {
                let rh = self
                    .adapter
                    .remote_hunters()
                    .iter()
                    .find(|r| r.player == *player);
                if !rh.is_some_and(|r| r.stance == Stance::Underwater) {
                    let crouched = rh.is_some_and(|r| r.stance == Stance::Crouch);
                    let o = seen.origin.to_units();
                    let (x, z) = local(f64::from(o[0]), f64::from(o[2]));
                    hunt.remote_shot_noise(weapon, [x, o[1], z], crouched);
                }
            }
            for hit in hits {
                if hit.effect == HitEffect::EffectsOnly {
                    continue;
                }
                let idx = hit.creature.saturating_sub(1) as usize;
                let Some(ch) = hunt.herd.chars.get_mut(idx) else {
                    continue;
                };
                if ch.puppet || ch.health == 0 {
                    continue;
                }
                let Some(weapon) = weapon else { continue };
                // The shared hit path (wound/flee, trust, kill state). Its
                // `Killed` events are not given to the host's own event
                // loop below, which would report the kill a second time: the
                // kill is reported here with the client as the killer, and
                // credits the host player nothing.
                let mut ignored = Vec::new();
                hunt.apply_remote_hit(
                    area,
                    weapon,
                    idx,
                    hit.effect == HitEffect::Lethal,
                    hit.dart,
                    &mut ignored,
                );
                let Some(ch) = hunt.herd.chars.get(idx) else {
                    continue;
                };
                let ch_ctype = ch.ctype;
                if ch.health == 0 {
                    if let Some(species) = self.species_ref(ch.ctype) {
                        let s = shared(ch.pos);
                        let report = KillReport {
                            creature: hit.creature,
                            species,
                            scale: Scale::from_f32(ch.scale),
                            at: Pos::from_units(s[0], s[1], s[2]),
                            time: self.adapter.session().session_time(),
                            killer: Some(KillerShot {
                                player: *player,
                                shot: seen.shot,
                            }),
                        };
                        match self.adapter.report_kill(report) {
                            Ok(kill) => {
                                tracing::info!(
                                    player,
                                    creature = hit.creature,
                                    score = kill.score,
                                    "remote hunter kill confirmed"
                                );
                                let who = self.player_name(*player);
                                let what = hunt
                                    .herd
                                    .species
                                    .get(ch_ctype)
                                    .map_or("a creature", |s| s.info.name.as_str());
                                self.feed.push(format!("{who} killed {what}"));
                            }
                            Err(e) => tracing::warn!(
                                player,
                                creature = hit.creature,
                                "remote hunter kill refused: {e:#}"
                            ),
                        }
                    }
                }
            }
        }

        for ev in events {
            if let GameEvent::Killed { index, .. } = ev {
                let Some(ch) = hunt.herd.chars.get(*index) else {
                    continue;
                };
                if ch.puppet {
                    continue;
                }
                let Some(species) = self.species_ref(ch.ctype) else {
                    continue;
                };
                let wire_id = (*index as u16).saturating_add(1);
                let killer = out.host_shots.iter().find_map(|accepted| {
                    accepted
                        .hits
                        .iter()
                        .any(|h| h.creature == wire_id)
                        .then_some(KillerShot {
                            player: HOST_PLAYER_ID,
                            shot: accepted.seen.shot,
                        })
                });
                let s = shared(ch.pos);
                let _ = self.adapter.report_kill(KillReport {
                    creature: wire_id,
                    species,
                    scale: Scale::from_f32(ch.scale),
                    at: Pos::from_units(s[0], s[1], s[2]),
                    time: self.adapter.session().session_time(),
                    killer,
                });
            }
        }

        for settled in &out.trophies {
            for trophy in &settled.banked {
                hunt.successes = hunt.successes.saturating_add(1);
                hunt.room.score = hunt
                    .room
                    .score
                    .saturating_add(trophy.kill.score.min(i32::MAX as u32) as i32);
            }
        }

        for (player, reason) in &out.left {
            tracing::warn!(player, ?reason, "player left multiplayer hunt");
        }
        self.last_output = out;
        self.log_remote_hunters(hunt);
        Ok(())
    }

    /// Kill-feed lines of the last step (remote hunters' kills).
    pub fn feed(&self) -> &[String] {
        &self.feed
    }

    /// Every few seconds: each remote hunter's life, position and the
    /// nearest living creature, so a hunt where animals ignore a hunter can
    /// be read from the log.
    fn log_remote_hunters(&mut self, hunt: &Hunt) {
        const EVERY: std::time::Duration = std::time::Duration::from_secs(5);
        if self.last_diag.is_some_and(|t| t.elapsed() < EVERY) {
            return;
        }
        let hunters = self.adapter.remote_hunters();
        if hunters.is_empty() {
            return;
        }
        self.last_diag = Some(std::time::Instant::now());
        for rh in hunters {
            let nearest = hunt
                .herd
                .chars
                .iter()
                .enumerate()
                .filter(|(_, c)| c.health > 0 && !c.puppet)
                .map(|(i, c)| {
                    let d =
                        ((c.pos[0] - rh.pos[0]).powi(2) + (c.pos[2] - rh.pos[2]).powi(2)).sqrt();
                    (i, d / c2_core::CELL, c.state, c.afraid_time)
                })
                .min_by(|a, b| a.1.total_cmp(&b.1));
            tracing::info!(
                player = rh.player,
                life = ?rh.life,
                stance = ?rh.stance,
                pos = ?rh.pos,
                nearest_creature = ?nearest.map(|n| n.0),
                nearest_cells = nearest.map(|n| n.1),
                nearest_state = nearest.map(|n| n.2),
                nearest_afraid_ms = nearest.map(|n| n.3),
                "remote hunter"
            );
        }
    }

    fn species_ref(&self, ctype: usize) -> Option<Ref> {
        let id = self.species_ids.get(ctype)?;
        self.adapter
            .session()
            .ids()
            .entries
            .iter()
            .enumerate()
            .find(|(_, e)| e.kind == IdKind::Species && e.id.as_str() == id)
            .map(|(i, _)| Ref(i as u16))
    }

    /// The species index (`ctype`) a wire species ref stands for.
    pub fn ctype_of(&self, species: Ref) -> Option<usize> {
        let entry = self
            .adapter
            .session()
            .ids()
            .entries
            .get(species.0 as usize)?;
        if entry.kind != IdKind::Species {
            return None;
        }
        self.species_ids
            .iter()
            .position(|id| id.as_str() == entry.id.as_str())
    }

    /// The host player calls a supply drop at `at` (C2RS local).
    pub fn local_supply_drop(&mut self, at: [f32; 3]) -> Result<()> {
        use c2_multiplayer::hnet_proto::msg::{Message, SupplyDrop};
        let s = shared(at);
        self.adapter
            .session_mut()
            .local_event(Message::SupplyDrop(SupplyDrop {
                hunt: 0,
                player: 0,
                at: Pos::from_units(s[0], s[1], s[2]),
                time: 0,
            }))
            .map_err(|e| anyhow::anyhow!("{e}"))
    }

    /// The host player picked up its supply bag.
    pub fn local_supply_picked_up(&mut self) -> Result<()> {
        use c2_multiplayer::hnet_proto::msg::{Action, HunterAction, Message};
        self.adapter
            .session_mut()
            .local_event(Message::HunterAction(HunterAction {
                hunt: 0,
                player: 0,
                action: Action::SupplyPickedUp,
                param: 0,
                time: 0,
            }))
            .map_err(|e| anyhow::anyhow!("{e}"))
    }

    /// Starts a hunt on the host with `drops` and `required` refs.
    pub fn start_hunt(&mut self, drops: &[DropPoint], required: &[Ref]) -> Result<u8> {
        let started = self
            .adapter
            .start_hunt(drops, required)
            .context("failed to start host hunt")?;
        self.drops = drops.to_vec();
        Ok(started)
    }

    /// Drop points given to the host authority when the hunt started.
    pub fn drops(&self) -> &[DropPoint] {
        &self.drops
    }

    /// Ends the active hunt and returns everyone to the lobby.
    pub fn end_hunt(&mut self) -> Result<()> {
        self.adapter.end_hunt().context("failed to end host hunt")
    }

    /// Updates the lobby settings while in [`HostPhase::Lobby`].
    pub fn set_lobby(&mut self, settings: LobbySettings) -> Result<()> {
        self.adapter
            .set_lobby(settings)
            .context("failed to update lobby settings")
    }

    /// Sets where the host player re-enters after a death (its original drop point).
    pub fn set_respawn_point(&mut self, pos: [f32; 3]) {
        self.adapter.set_respawn_point(pos);
    }

    /// Whether a dead host player still waits for its respawn.
    pub fn respawn_held(&self) -> bool {
        self.adapter.respawn_held()
    }

    /// Sets the host player's loadout in the lobby.
    pub fn set_loadout(&mut self, weapons: &[Ref], equipment: &[Ref]) -> Result<()> {
        self.adapter
            .set_loadout(weapons, equipment)
            .context("failed to set host loadout")
    }

    /// Reports a creature kill to the host authority.
    pub fn report_kill(&mut self, report: KillReport) -> Result<Kill> {
        self.adapter
            .report_kill(report)
            .context("failed to report kill")
    }

    /// Sends a chat line from the host player.
    pub fn chat(&mut self, line: &str) -> Result<()> {
        self.adapter.chat(line).context("failed to send host chat")
    }

    /// Sends a system notice to all connected players.
    pub fn notice(&mut self, line: &str) -> Result<()> {
        self.adapter
            .notice(line)
            .context("failed to send host notice")
    }

    /// Mutes or unmutes `player`.
    pub fn mute(&mut self, player: u8, muted: bool) -> Result<()> {
        self.adapter
            .mute(player, muted)
            .context("failed to update player mute")
    }

    /// The remote players the host can moderate: player, name, muted.
    pub fn moderation_rows(&self) -> Vec<(u8, String, bool)> {
        self.adapter
            .session()
            .roster()
            .iter()
            .filter(|p| p.player != c2_multiplayer::host::HOST_PLAYER_ID)
            .map(|p| {
                (
                    p.player,
                    self.player_name(p.player),
                    self.adapter.is_muted(p.player),
                )
            })
            .collect()
    }

    /// Carries out a mute, kick or ban; the line to show the host.
    pub fn moderate(&mut self, action: c2_multiplayer::moderation::ModAction) -> Result<String> {
        use c2_multiplayer::moderation::ModAction as A;
        let (A::ToggleMute(p) | A::Kick(p) | A::Ban(p)) = action;
        let name = self.player_name(p);
        self.adapter
            .moderate(action, &name)
            .context("failed to moderate a player")
    }

    /// The call index (`call - 10`) a wire species ref stands for.
    pub fn call_index(&self, call: Ref) -> Option<usize> {
        self.call_refs.iter().position(|&r| r == call)
    }

    /// Display name for `player` in the session roster (or `"NOTICE"` for `0xFE`).
    pub fn player_name(&self, player: u8) -> String {
        self.adapter
            .player_name(player)
            .unwrap_or_else(|| format!("Player {player}"))
    }

    /// Current host session phase.
    pub fn phase(&self) -> HostPhase {
        self.adapter.phase()
    }

    /// Session `hs1:` mod set hash.
    pub fn set_hash(&self) -> Option<c2_multiplayer::hnet_mods::SetHash> {
        self.adapter.set_hash()
    }

    /// Latest remote hunters (excluding the host player).
    pub fn remote_hunters(&self) -> &[RemoteHunter] {
        self.adapter.remote_hunters()
    }

    /// Events drained during the most recent [`HostSession::step`] call.
    pub fn last_output(&self) -> &HostStepOutput {
        &self.last_output
    }

    /// Underlying [`BoxedHostAdapter`].
    pub fn adapter(&self) -> &BoxedHostAdapter {
        &self.adapter
    }

    /// Mutable access to the underlying [`BoxedHostAdapter`].
    pub fn adapter_mut(&mut self) -> &mut BoxedHostAdapter {
        &mut self.adapter
    }

    /// Current host network and upload-cap diagnostics.
    pub fn stats(&self) -> HostNetStats {
        host_net_stats(self.adapter.session())
    }
}

/// Resolves the wire `game_id` for `game_dir`, reading `from-apk.txt` first
/// and falling back to `HUNTDAT/MOBILE` + `is_ice_age` for legacy folders.
pub fn game_id_from_dir(game_dir: &Path) -> &'static str {
    if let Some(p) = crate::area_view::find_file(game_dir, c2_mods::mobile_base::SOURCE_APK) {
        if let Ok(text) = std::fs::read_to_string(&p) {
            match c2_mods::mobile_base::parse_source_game_id(&text) {
                Some("iceage-apk") => return "iceage-apk",
                Some("dinohunter-apk") => return "dinohunter-apk",
                _ => {}
            }
        }
    }
    let mobile = crate::area_view::find_file(game_dir, "HUNTDAT/MOBILE").is_some();
    match (crate::mods_cli::is_ice_age(game_dir), mobile) {
        (true, true) => "iceage-apk",
        (true, false) => "iceage-pc",
        (false, true) => "dinohunter-apk",
        (false, false) => "c2",
    }
}

/// Resolves the [`HostBaseKind`] for `game_dir` using [`game_id_from_dir`].
pub fn host_base_from_dir(game_dir: &Path) -> HostBaseKind {
    HostBaseKind::from_game_id(game_id_from_dir(game_dir))
}
