//! Authoritative host session adapter for `HuntView` (P10).
//!
//! Wraps `c2_multiplayer::host::BoxedHostAdapter` so `HuntView` can host a
//! multiplayer session, syncing `Hunt::herd` creatures, weather, and local
//! hunter state/events during `run_ticks`. Never logs peer IP addresses.

use std::net::SocketAddr;
use std::path::Path;

use anyhow::{Context, Result};
use c2_core::area::Area;
use c2_core::frame::shared;
use c2_core::game::{GameEvent, Hunt};
use c2_formats::map::Map;
use c2_multiplayer::hnet::authority::{HitEffect, KillReport, KillerShot};
use c2_multiplayer::hnet::session::HostPhase;
use c2_multiplayer::hnet_proto::ground::Terrain;
use c2_multiplayer::hnet_proto::msg::{DropPoint, IdKind, Kill, LobbySettings};
use c2_multiplayer::hnet_proto::types::{Pos, Ref, Scale};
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

        for (player, seen, hits) in &out.shots {
            let weapon = self.weapon_refs.iter().position(|&r| r == seen.weapon);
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
                // `Killed` events are dropped: the kill is reported below
                // with the client as the killer, so the host's own event
                // loop must not report it a second time.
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
                if ch.health == 0 {
                    if let Some(species) = self.species_ref(ch.ctype) {
                        let s = shared(ch.pos);
                        let _ = self.adapter.report_kill(KillReport {
                            creature: hit.creature,
                            species,
                            scale: Scale::from_f32(ch.scale),
                            at: Pos::from_units(s[0], s[1], s[2]),
                            time: self.adapter.session().session_time(),
                            killer: Some(KillerShot {
                                player: *player,
                                shot: seen.shot,
                            }),
                        });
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
        Ok(())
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
