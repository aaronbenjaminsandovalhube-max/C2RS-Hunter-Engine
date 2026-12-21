//! Active hunter session adapter for `HuntView` (P9).
//!
//! Connects as an active hunter via `c2-multiplayer::hunter::HunterClient`,
//! syncs local hunter movement/pose/shots/puppet-hits/life to the host,
//! and applies host corrections, remote hunters, shots, kills, and trophies.
//! Never logs peer IP addresses.

use std::net::SocketAddr;

use anyhow::{Context, Result};
use c2_core::frame::{hunter_alpha, local};
use c2_core::game::{GameEvent, Hunt};
use c2_formats::map::Map;
use c2_multiplayer::hnet_proto::ground::{Rule, Terrain};
use c2_multiplayer::hnet_proto::interp::WorldView;
use c2_multiplayer::hnet_proto::types::Ref;
use c2_multiplayer::hunter::{
    connect_udp, BoxedHunterClient, HunterConfig, HunterState, HunterStepOutput, RemoteHunter,
};
use c2_multiplayer::stats::ClientNetStats;
use c2_multiplayer::synthetic::grid_from_map;

/// PC-side active hunter session driving [`BoxedHunterClient`] against a map's [`Terrain`].
pub struct HunterSession {
    client: BoxedHunterClient,
    terrain: Terrain,
    species_ids: Vec<String>,
    weapon_refs: Vec<Ref>,
    call_refs: Vec<Ref>,
    last_output: HunterStepOutput,
    has_mods: bool,
    has_balance_file: bool,
    /// This game's own id table, for the recipe check against the host's.
    local_ids: Option<c2_multiplayer::hnet_proto::msg::IdTable>,
    /// The recipe check's result, once the host's id table is known.
    recipe: Option<Option<String>>,
}

impl HunterSession {
    /// Connects to `host` over UDP as an active hunter.
    pub fn connect_udp(
        host: SocketAddr,
        config: HunterConfig,
        map: &Map,
        species_ids: Vec<String>,
        weapon_refs: Vec<Ref>,
        call_refs: Vec<Ref>,
        local_ids: Option<c2_multiplayer::hnet_proto::msg::IdTable>,
    ) -> Result<Self> {
        let client = connect_udp(host, config).context("failed to connect hunter UDP socket")?;
        let mut sess = Self::with_client(client, map, species_ids, weapon_refs, call_refs)?;
        sess.has_mods = crate::cli::has_mods();
        sess.has_balance_file = crate::cli::has_balance_file();
        sess.local_ids = local_ids;
        Ok(sess)
    }

    /// Wraps an already-constructed [`BoxedHunterClient`] (e.g. over a virtual link in tests).
    pub fn with_client(
        client: BoxedHunterClient,
        map: &Map,
        species_ids: Vec<String>,
        weapon_refs: Vec<Ref>,
        call_refs: Vec<Ref>,
    ) -> Result<Self> {
        let grid = grid_from_map(map).context("failed to build shared terrain grid from map")?;
        Ok(Self {
            client,
            terrain: Terrain {
                grid,
                rule: Rule::M,
            },
            species_ids,
            weapon_refs,
            call_refs,
            last_output: HunterStepOutput::default(),
            has_mods: false,
            has_balance_file: false,
            local_ids: None,
            recipe: None,
        })
    }

    /// Polls lobby events without requiring a `Hunt`.
    pub fn step_lobby(&mut self) -> Result<()> {
        let mut herd = c2_core::dino::Herd::default();
        let refs: Vec<&str> = self.species_ids.iter().map(String::as_str).collect();
        let out = self
            .client
            .step(&mut herd, &self.terrain, &refs)
            .context("hunter lobby step failed")?;
        self.last_output = out;
        Ok(())
    }

    /// Why this game cannot play the host's content (a different recipe), once the host's
    /// id table is known; checked once.
    pub fn recipe_mismatch(&mut self) -> Option<String> {
        if self.recipe.is_none() {
            let (Some(host), Some(local)) = (self.client.client().ids(), self.local_ids.as_ref())
            else {
                return None;
            };
            let found = c2_multiplayer::content_check::mismatches(host, local);
            self.recipe = Some(c2_multiplayer::content_check::explain(&found));
        }
        self.recipe.clone().flatten()
    }

    /// Steps the hunter client once: validates session rules, syncs local hunter
    /// state and tick events (shots, puppet hits, calls, deaths) to the host,
    /// updates `hunt.herd` puppets, and applies host corrections and banked trophies.
    pub fn step(&mut self, hunt: &mut Hunt, events: &[GameEvent]) -> Result<()> {
        c2_core::game::validate_session(self.has_mods, hunt.hooks.is_some(), self.has_balance_file)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        if !hunt.opts.session {
            hunt.opts.session = true;
            hunt.opts.apply_session_rules();
        }

        if *self.client.state() == HunterState::Hunting {
            self.client.sync_local_from_hunt(hunt, &self.weapon_refs);
            self.client
                .send_events_from_hunt(hunt, events, &self.weapon_refs, &self.call_refs)
                .context("failed to send hunter events")?;
        }

        let refs: Vec<&str> = self.species_ids.iter().map(String::as_str).collect();
        let out = self
            .client
            .step(&mut hunt.herd, &self.terrain, &refs)
            .context("hunter client step failed")?;

        // Puppets leave the herd inside the step; keep the death state's body
        // and killer indices in step with it.
        for &index in &out.puppets_removed {
            hunt.character_removed(index);
        }
        if out.hunt_started {
            // A new hunt: no body from an earlier life stays behind.
            hunt.drop_death_body();
            hunt.death = None;
        }

        for corr in &out.corrections {
            tracing::warn!(
                reason = ?corr.reason,
                id = corr.correction,
                rejected_seq = corr.rejected_seq,
                "host corrected the hunter's position"
            );
            let u = corr.pos.to_units();
            let (lx, lz) = local(f64::from(u[0]), f64::from(u[2]));
            hunt.player.x = lx;
            hunt.player.y = u[1];
            hunt.player.z = lz;
            hunt.player.alpha = hunter_alpha(f64::from(corr.heading.to_degrees()));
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

        self.last_output = out;
        Ok(())
    }

    /// Current connection lifecycle state.
    pub fn state(&self) -> &HunterState {
        self.client.state()
    }

    /// The weapon refs, by weapon slot (for drawing what a hunter holds).
    pub fn weapon_refs(&self) -> &[Ref] {
        &self.weapon_refs
    }

    /// Latest sampled world/weather state, if hunting.
    pub fn world(&self) -> Option<&WorldView> {
        self.client.world()
    }

    /// Latest sampled remote hunters (excluding the local player).
    pub fn remote_hunters(&self) -> &[RemoteHunter] {
        self.client.remote_hunters()
    }

    /// Events drained during the most recent [`HunterSession::step`] call.
    pub fn last_output(&self) -> &HunterStepOutput {
        &self.last_output
    }

    /// Last mod join decision computed on `SESSION_INFO`, if any.
    pub fn last_decision(&self) -> Option<&c2_multiplayer::hnet_mods::decision::JoinDecision> {
        self.client.last_decision()
    }

    /// Sends a chat line to the session.
    pub fn chat(&mut self, line: &str) -> Result<()> {
        self.client.chat(line).context("failed to send chat")
    }

    /// The call index (`call - 10`) a wire species ref stands for.
    pub fn call_index(&self, call: Ref) -> Option<usize> {
        self.call_refs.iter().position(|&r| r == call)
    }

    /// Display name for `player` in the session roster (or `"NOTICE"` for `0xFE`).
    pub fn player_name(&self, player: u8) -> String {
        self.client
            .player_name(player)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Player {player}"))
    }

    /// Underlying [`BoxedHunterClient`].
    pub fn client(&self) -> &BoxedHunterClient {
        &self.client
    }

    /// Mutable access to the underlying [`BoxedHunterClient`].
    pub fn client_mut(&mut self) -> &mut BoxedHunterClient {
        &mut self.client
    }

    /// Current network and interpolation diagnostics.
    pub fn stats(&self) -> ClientNetStats {
        self.client.stats()
    }
}
