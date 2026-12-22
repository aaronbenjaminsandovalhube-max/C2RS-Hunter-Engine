//! Multiplayer host, join, LAN discovery, and lobby screens (`multiplayer` feature).
//!
//! Never logs peer IP addresses and never leaks `"world"` for map groups into C2RS identifiers.

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};

use anyhow::{Context, Result};
use c2_core::area::TimeOfDay;
use c2_formats::bits::Bits;
use c2_formats::map::Map;
use c2_formats::world::World;
use c2_multiplayer::discovery::{LanDiscovery, LanEntry};
use c2_multiplayer::hnet::authority::{SpeciesRules, WeaponRules};
use c2_multiplayer::hnet::session::HostPhase;
use c2_multiplayer::hnet_mods::ModSettings;
use c2_multiplayer::hnet_proto::ground::{Rule, Terrain};
use c2_multiplayer::hnet_proto::msg::{
    DropPoint, IdEntry, IdKind, IdTable, SoundMode, SpeciesClips, BASE_GAME_MOD,
};
use c2_multiplayer::hnet_proto::rules::base_species;
use c2_multiplayer::hnet_proto::types::{ContentId, Heading, Pos, Ref, TimeOfDay as NetTimeOfDay};
use c2_multiplayer::host::{drop_plan_from_world, HostAdapterConfig};
use c2_multiplayer::hunter::{HunterConfig, HunterState};
use c2_multiplayer::observer::{ObserverConfig, ObserverState};
use c2_multiplayer::synthetic::grid_from_map;

use super::*;
use crate::cli::{MultiplayerLaunch, MultiplayerMode, DEFAULT_MP_PORT};
use crate::net::host::{game_id_from_dir, host_base_from_dir};
use crate::net::{HostSession, HunterSession, ObserverSession};

/// Sub-tab in the multiplayer menu screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum MpTab {
    #[default]
    Join,
    Host,
    Lobby,
}

/// Active text field in the multiplayer menu screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MpField {
    SessionName,
    Port,
    JoinAddr,
    Password,
    Chat,
}

/// Active multiplayer session held in the menu lobby before launching `HuntView`.
#[allow(clippy::large_enum_variant)] // At most one exists, held by the menu.
enum LobbySession {
    Host(HostSession),
    Hunter(HunterSession),
    Observer(ObserverSession),
}

/// Presentation and session state for `Screen::Multiplayer`.
pub(super) struct MpState {
    tab: MpTab,
    field: Option<MpField>,
    session_name: String,
    port_text: String,
    join_addr: String,
    password: String,
    chat_input: String,
    chat_log: Vec<String>,
    status: String,
    discovery: Option<LanDiscovery>,
    discovered: Vec<LanEntry>,
    selected_lan: Option<usize>,
    session: Option<LobbySession>,
    ready: bool,
    roster_scroll: usize,
    pending_session: Option<ObserverSession>,
    #[cfg(target_os = "android")]
    _multicast_lock: Option<crate::net::multicast::MulticastLock>,
}

impl Default for MpState {
    fn default() -> Self {
        Self {
            tab: MpTab::Join,
            field: None,
            session_name: "C2RS Hunt".to_owned(),
            port_text: DEFAULT_MP_PORT.to_string(),
            join_addr: format!("127.0.0.1:{DEFAULT_MP_PORT}"),
            password: String::new(),
            chat_input: String::new(),
            chat_log: Vec::new(),
            status: "Pick a LAN host or enter an address.".to_owned(),
            discovery: None,
            discovered: Vec::new(),
            selected_lan: None,
            session: None,
            ready: false,
            roster_scroll: 0,
            pending_session: None,
            #[cfg(target_os = "android")]
            _multicast_lock: None,
        }
    }
}

impl MpState {
    fn push_chat(&mut self, sender: &str, text: &str) {
        self.chat_log.push(format!("{sender}: {text}"));
        if self.chat_log.len() > 16 {
            let excess = self.chat_log.len() - 16;
            self.chat_log.drain(..excess);
        }
    }
}

struct SessionAssets {
    map: Map,
    species_ids: Vec<String>,
    weapon_refs: Vec<Ref>,
    call_refs: Vec<Ref>,
    species_rules: BTreeMap<Ref, SpeciesRules>,
    weapon_rules: BTreeMap<Ref, WeaponRules>,
    ids: IdTable,
    base_hash: [u8; 32],
    game_id: String,
}

/// Why this run cannot host, join or observe, as the menu says it.
fn session_refusal() -> Option<String> {
    #[cfg(feature = "lua")]
    let scripts = crate::scripts::active();
    #[cfg(not(feature = "lua"))]
    let scripts = false;
    c2_core::game::validate_session(
        crate::cli::has_mods(),
        scripts,
        crate::cli::has_balance_file(),
    )
    .err()
    .map(|why| format!("Multiplayer unavailable: {why}."))
}

impl Menu {
    /// Opens `Screen::Multiplayer` and starts LAN discovery.
    pub(super) fn open_multiplayer(&mut self) {
        self.mp.field = None;
        self.mp.tab = if self.mp.session.is_some() {
            MpTab::Lobby
        } else {
            MpTab::Join
        };
        #[cfg(target_os = "android")]
        if self.mp._multicast_lock.is_none() {
            self.mp._multicast_lock = crate::net::multicast::MulticastLock::acquire().ok();
        }
        if self.mp.discovery.is_none() {
            match LanDiscovery::open() {
                Ok(d) => self.mp.discovery = Some(d),
                Err(e) => self.mp.status = format!("LAN discovery unavailable: {e}"),
            }
        } else if let Some(d) = self.mp.discovery.as_mut() {
            d.refresh();
        }
        if let Some(why) = session_refusal() {
            self.mp.status = why;
        }
        self.screen = Screen::Multiplayer;
    }

    /// Applies CLI multiplayer launch flags (`--mp-host`, `--mp-join`, `--mp-observe`).
    pub fn open_multiplayer_launch(&mut self, launch: MultiplayerLaunch) -> Result<()> {
        if self.player.is_none() && !self.players.is_empty() {
            self.sign_in(0);
        }
        self.open_multiplayer();
        // The screen says why; a launch argument is no reason to quit.
        if session_refusal().is_some() {
            return Ok(());
        }
        let name = launch.player_name.unwrap_or_else(|| self.mp_player_name());
        let password = launch.password;
        match launch.mode {
            MultiplayerMode::Host { port, session_name } => {
                self.mp.session_name = session_name;
                self.mp.port_text = port.to_string();
                self.mp.password = password.unwrap_or_default();
                self.mp_start_host(Some(name))?;
            }
            MultiplayerMode::Join { addr } => {
                self.mp.join_addr = addr.to_string();
                self.mp.password = password.unwrap_or_default();
                self.mp_connect_hunter(addr, Some(name))?;
            }
            MultiplayerMode::Observe { addr } => {
                self.mp.join_addr = addr.to_string();
                self.mp.password = password.unwrap_or_default();
                self.mp_connect_observer(addr, Some(name))?;
            }
        }
        Ok(())
    }

    /// Takes the pending multiplayer session when launching into `HuntView`.
    pub(super) fn take_mp_session(&mut self) -> Option<ObserverSession> {
        self.mp.pending_session.take()
    }

    fn mp_player_name(&self) -> String {
        self.me()
            .map(|p| p.player_name())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Hunter".to_owned())
    }

    /// The `HELLO` draw distance for this client: its own hunt view and render range in cells.
    /// The host's range is not known before the join and hnet fixes the value at connect, so the
    /// local render range (the largest the player can draw) stands for both.
    fn mp_view_distance(&self) -> u16 {
        let o = self.me().map(|s| s.options);
        let view = o.map_or(42, |o| 42 + o.view_r / 8 * 2);
        let render = self
            .pc
            .render_cells(view)
            .min(crate::settings::MAX_RENDER_CELLS);
        c2_multiplayer::hunter::hello_view_distance(render, view)
    }

    fn mp_assets(&self) -> Result<SessionAssets> {
        // Hosting, joining and observing all start here: refuse in the
        // lobby, not once the hunt has loaded.
        if let Some(why) = session_refusal() {
            anyhow::bail!(why);
        }
        let area_path = self
            .areas
            .get(self.choice.area)
            .context("no area available for multiplayer session")?;
        let map_bytes = std::fs::read(area_path)
            .with_context(|| format!("reading map {}", area_path.display()))?;
        let map = c2_formats::map::parse(&map_bytes).context("parsing map")?;

        let game_id = game_id_from_dir(&self.game_dir).to_owned();
        let ns = match game_id.as_str() {
            "dinohunter-apk" => "dh",
            "iceage-apk" | "iceage-pc" => "ia",
            "c2" => "c2",
            other => other,
        };
        let clip_maps = c2_mods::mobile_base::read_clip_maps(&self.game_dir)
            .context("reading clip-maps.txt")?;

        let res = load_res(&self.huntdat).context("reading game resources")?;
        let mut entries = Vec::new();
        let mut species_ids = Vec::new();
        let mut species_rules = BTreeMap::new();
        let id_pairs = species_content_ids(ns, &res.characters);
        for (dino, (id_str, base_id)) in res.characters.iter().zip(id_pairs) {
            let content_id = ContentId::new(&id_str).context("invalid species content id")?;
            let species_ref = Ref(entries.len() as u16);
            species_ids.push(id_str);
            if let Some(score) = base_species(&game_id, &base_id) {
                species_rules.insert(
                    species_ref,
                    SpeciesRules {
                        bounds: None,
                        model: None,
                        score: Some(*score),
                    },
                );
            }
            let clips =
                species_clips_for_dino(&self.huntdat, dino.file.as_deref(), clip_maps.as_ref());
            entries.push(IdEntry {
                kind: IdKind::Species,
                id: content_id,
                mod_index: BASE_GAME_MOD,
                species: Some(SpeciesClips {
                    clips,
                    // The host sends every creature sound (clients derive none).
                    sounds: SoundMode::Explicit,
                }),
            });
        }
        let mut weapon_refs = Vec::new();
        let mut weapon_rules = BTreeMap::new();
        for (i, w) in res.weapons.iter().enumerate() {
            let raw_name = w.name.as_deref().unwrap_or("weapon");
            let id_str = content_id_str(ns, raw_name, &format!("weapon_{i}"));
            let content_id = ContentId::new(&id_str).context("invalid weapon content id")?;
            let r = Ref(entries.len() as u16);
            weapon_refs.push(r);
            let pellets = w.trace.unwrap_or(1).clamp(1, 16) as u8;
            let mut wr = WeaponRules::new(100, pellets);
            wr.spread_deg = (w.prec.unwrap_or(0.0).max(0.0) * 2.0).max(5.0);
            weapon_rules.insert(r, wr);
            entries.push(IdEntry {
                kind: IdKind::Weapon,
                id: content_id,
                mod_index: BASE_GAME_MOD,
                species: None,
            });
        }
        let call_refs = vec![Ref::NONE; res.characters.len()];
        let map_stem = area_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("area1")
            .to_ascii_lowercase();
        let map_id_str = content_id_str(ns, &map_stem, "area1");
        let map_id = ContentId::new(&map_id_str).context("invalid map content id")?;
        entries.push(IdEntry {
            kind: IdKind::Map,
            id: map_id,
            mod_index: BASE_GAME_MOD,
            species: None,
        });

        let base_vfs = c2_mods::vanilla(std::slice::from_ref(&self.game_dir))
            .context("opening base game files for fingerprint")?;
        let base_hash = c2_mods::fingerprint::compute(&base_vfs)
            .context("computing base game fingerprint")?
            .0;

        Ok(SessionAssets {
            map,
            species_ids,
            weapon_refs,
            call_refs,
            species_rules,
            weapon_rules,
            ids: IdTable { entries },
            base_hash,
            game_id,
        })
    }

    fn mp_start_host(&mut self, player_name: Option<String>) -> Result<()> {
        let port: u16 = self
            .mp
            .port_text
            .trim()
            .parse()
            .ok()
            .filter(|&p| p > 0)
            .context("invalid port number")?;
        let assets = self.mp_assets()?;
        let base = host_base_from_dir(&self.game_dir);
        let host_name = player_name.unwrap_or_else(|| self.mp_player_name());
        let mut cfg = HostAdapterConfig::with_base(
            self.mp.session_name.trim(),
            &host_name,
            base,
            env!("CARGO_PKG_VERSION"),
            assets.base_hash,
            assets.ids,
        );
        cfg.species_rules = assets.species_rules;
        cfg.weapon_rules = assets.weapon_rules;
        cfg.mod_settings = ModSettings::default();
        cfg.mods = Vec::new();
        let pw = self.mp.password.trim();
        if !pw.is_empty() {
            cfg.password = Some(pw.to_owned());
        }
        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        let host = HostSession::bind_udp(
            addr,
            cfg,
            &assets.map,
            assets.species_ids,
            assets.weapon_refs,
            assets.call_refs,
        )?;
        self.mp.session = Some(LobbySession::Host(host));
        self.mp.tab = MpTab::Lobby;
        self.mp.field = None;
        self.mp.status = format!("Hosting on port {port}.");
        Ok(())
    }

    fn mp_connect_hunter(&mut self, addr: SocketAddr, player_name: Option<String>) -> Result<()> {
        let assets = self.mp_assets()?;
        let name = player_name.unwrap_or_else(|| self.mp_player_name());
        let mut cfg = HunterConfig::new(
            &name,
            env!("CARGO_PKG_VERSION"),
            &assets.game_id,
            assets.base_hash,
        );
        cfg.view_distance = self.mp_view_distance();
        let pw = self.mp.password.trim();
        if !pw.is_empty() {
            cfg.password = Some(pw.to_owned());
        }
        let hunter = HunterSession::connect_udp(
            addr,
            cfg,
            &assets.map,
            assets.species_ids,
            assets.weapon_refs,
            assets.call_refs,
            Some(assets.ids),
        )?;
        self.mp.session = Some(LobbySession::Hunter(hunter));
        self.mp.tab = MpTab::Lobby;
        self.mp.field = None;
        self.mp.ready = false;
        self.mp.status = "Connecting as hunter...".to_owned();
        Ok(())
    }

    fn mp_connect_observer(&mut self, addr: SocketAddr, player_name: Option<String>) -> Result<()> {
        let assets = self.mp_assets()?;
        let name = player_name.unwrap_or_else(|| self.mp_player_name());
        let mut cfg = ObserverConfig::new(
            &name,
            env!("CARGO_PKG_VERSION"),
            &assets.game_id,
            assets.base_hash,
        );
        cfg.view_distance = self.mp_view_distance();
        let pw = self.mp.password.trim();
        if !pw.is_empty() {
            cfg.password = Some(pw.to_owned());
        }
        let observer = ObserverSession::connect_udp(addr, cfg, &assets.map, assets.species_ids)?;
        self.mp.session = Some(LobbySession::Observer(observer));
        self.mp.tab = MpTab::Lobby;
        self.mp.field = None;
        self.mp.status = "Connecting as observer...".to_owned();
        Ok(())
    }

    fn mp_launch_hunt(&mut self, mut session: ObserverSession) {
        let info = session.launch_info();
        if let Some(pid) = info.player {
            if let Some(drop) = info.drops.iter().find(|d| d.player == pid) {
                let u = drop.pos.to_units();
                let (lx, lz) = c2_core::frame::local(f64::from(u[0]), f64::from(u[2]));
                let alpha = c2_core::frame::hunter_alpha(f64::from(drop.heading.to_degrees()));
                session.set_drop_point([lx, u[1], lz], alpha);
            }
        }

        let mut map = self
            .areas
            .get(self.choice.area)
            .cloned()
            .unwrap_or_default();
        let mut time = TimeOfDay::Day;
        let mut targets = if self.choice.dinos.is_empty() {
            Bits::bit(0)
        } else {
            self.choice.dinos
        };
        let mut weapons = if self.choice.weapons.is_empty() {
            Bits::bit(0)
        } else {
            self.choice.weapons
        };

        if let (Some(settings), Some(ids)) = (info.settings.as_ref(), info.ids.as_ref()) {
            time = match settings.time_of_day {
                NetTimeOfDay::Dawn => TimeOfDay::Dusk,
                NetTimeOfDay::Day => TimeOfDay::Day,
                NetTimeOfDay::Night => TimeOfDay::Night,
            };
            if let Some(entry) = ids.entries.get(settings.map.0 as usize) {
                if entry.kind == IdKind::Map {
                    let map_name = entry
                        .id
                        .as_str()
                        .split_once(':')
                        .map_or(entry.id.as_str(), |(_, s)| s);
                    if let Some(found) = self.areas.iter().find(|p| {
                        p.file_stem()
                            .and_then(|s| s.to_str())
                            .is_some_and(|s| s.eq_ignore_ascii_case(map_name))
                    }) {
                        map = found.clone();
                    }
                }
            }

            let species_refs: Vec<u16> = ids
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| e.kind == IdKind::Species)
                .map(|(i, _)| i as u16)
                .collect();
            let mut host_targets = Bits::NONE;
            for r in &settings.species {
                if let Some(idx) = species_refs.iter().position(|&i| i == r.0) {
                    host_targets.set(idx);
                }
            }
            if !host_targets.is_empty() {
                targets = host_targets;
            }

            let weapon_refs: Vec<u16> = ids
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| e.kind == IdKind::Weapon)
                .map(|(i, _)| i as u16)
                .collect();
            let loadout = if info.player_weapons.is_empty() {
                &settings.weapons
            } else {
                &info.player_weapons
            };
            let mask = loadout_mask(&weapon_refs, loadout.iter().map(|r| r.0));
            if !mask.is_empty() {
                weapons = mask;
            }
        }

        if let Some(plan) = self.map_plan(&map, &[0]) {
            session.set_extraction((&plan).into());
        }
        self.mp.pending_session = Some(session);
        let observer = self.mp.session.is_none() && !session_can_play(&self.mp.pending_session);
        self.start(map, time, targets, weapons, false, observer);
    }

    pub(super) fn update_multiplayer(&mut self, input: &Input) {
        if let Some(d) = self.mp.discovery.as_mut() {
            if d.step().is_ok() {
                self.mp.discovered = d.entries().to_vec();
            }
        }
        self.step_lobby_session();

        if input.pressed(KeyCode::Escape) {
            if self.mp.field.is_some() {
                self.mp.field = None;
            } else {
                self.mp.session = None;
                self.go_home();
            }
            return;
        }

        if let Some(field) = self.mp.field {
            self.handle_mp_typing(input, field);
        }

        if self.mp.tab == MpTab::Lobby
            && input.scroll.abs() > 0.0
            && inside(self.cursor, MP_ROSTER_RECT)
        {
            let max = self.lobby_roster_max_scroll();
            if input.scroll > 0.0 {
                self.mp.roster_scroll = self.mp.roster_scroll.saturating_sub(1);
            } else {
                self.mp.roster_scroll = (self.mp.roster_scroll + 1).min(max);
            }
        }
        self.mp.roster_scroll = self.mp.roster_scroll.min(self.lobby_roster_max_scroll());

        if !input.clicked {
            return;
        }
        let p = self.cursor;
        // Top navigation tabs and Back button.
        if inside(p, MP_BACK_RECT) {
            self.mp.session = None;
            self.mp.field = None;
            self.go_home();
            return;
        }
        if inside(p, MP_TAB_JOIN) && self.mp.session.is_none() {
            self.mp.tab = MpTab::Join;
            self.mp.field = None;
            return;
        }
        if inside(p, MP_TAB_HOST) && self.mp.session.is_none() {
            self.mp.tab = MpTab::Host;
            self.mp.field = None;
            return;
        }

        match self.mp.tab {
            MpTab::Join => self.click_mp_join(p),
            MpTab::Host => self.click_mp_host(p),
            MpTab::Lobby => self.click_mp_lobby(p),
        }
    }

    fn step_lobby_session(&mut self) {
        let mut launch: Option<ObserverSession> = None;

        match self.mp.session.take() {
            Some(LobbySession::Host(mut host)) => {
                if let Err(e) = host.step_lobby() {
                    self.mp.status = format!("Host error: {e}");
                    self.mp.session = Some(LobbySession::Host(host));
                    return;
                }
                let chat: Vec<_> = host
                    .last_output()
                    .chat
                    .iter()
                    .map(|(p, _, t)| (host.player_name(*p), t.clone()))
                    .collect();
                for (sender, text) in chat {
                    self.mp.push_chat(&sender, &text);
                }
                if matches!(host.phase(), HostPhase::Loading | HostPhase::Hunting) {
                    launch = Some(ObserverSession::from_host(host));
                } else {
                    self.mp.status =
                        format!("Lobby ({} remote hunters)", host.remote_hunters().len());
                    self.mp.session = Some(LobbySession::Host(host));
                }
            }
            Some(LobbySession::Hunter(mut hunter)) => {
                if let Err(e) = hunter.step_lobby() {
                    self.mp.status = format!("Hunter error: {e}");
                    self.mp.session = Some(LobbySession::Hunter(hunter));
                    return;
                }
                let chat: Vec<_> = hunter
                    .last_output()
                    .chat
                    .iter()
                    .map(|(p, _, t)| (hunter.player_name(*p), t.clone()))
                    .collect();
                for (sender, text) in chat {
                    self.mp.push_chat(&sender, &text);
                }
                if let Some(why) = hunter.recipe_mismatch() {
                    hunter
                        .client_mut()
                        .client_mut()
                        .leave(c2_multiplayer::hnet_proto::types::Reason::IdTable, &why);
                    self.mp.status = why;
                    self.mp.tab = MpTab::Join;
                    return;
                }
                match hunter.state() {
                    HunterState::Hunting => {
                        launch = Some(ObserverSession::from_hunter(hunter));
                    }
                    HunterState::Ended(_, msg) => {
                        self.mp.status = format!("Session ended: {msg}");
                        self.mp.tab = MpTab::Join;
                    }
                    state => {
                        let stats = hunter.stats();
                        self.mp.status = if stats.rtt_ms > 0.0 || stats.loss_pct > 0.0 {
                            format!(
                                "Hunter: {state:?} — RTT {:.0}ms, loss {:.1}%",
                                stats.rtt_ms, stats.loss_pct
                            )
                        } else {
                            format!("Hunter: {state:?}")
                        };
                        self.mp.session = Some(LobbySession::Hunter(hunter));
                    }
                }
            }
            Some(LobbySession::Observer(mut obs)) => {
                if let Err(e) = obs.step_lobby() {
                    self.mp.status = format!("Observer error: {e}");
                    self.mp.session = Some(LobbySession::Observer(obs));
                    return;
                }
                match obs.state() {
                    ObserverState::Hunting => {
                        launch = Some(obs);
                    }
                    ObserverState::Ended(_, msg) => {
                        self.mp.status = format!("Session ended: {msg}");
                        self.mp.tab = MpTab::Join;
                    }
                    state => {
                        let stats = obs.stats();
                        self.mp.status = if stats.rtt_ms > 0.0 || stats.loss_pct > 0.0 {
                            format!(
                                "Observer: {state:?} — RTT {:.0}ms, loss {:.1}%",
                                stats.rtt_ms, stats.loss_pct
                            )
                        } else {
                            format!("Observer: {state:?}")
                        };
                        self.mp.session = Some(LobbySession::Observer(obs));
                    }
                }
            }
            None => {}
        }

        if let Some(session) = launch {
            self.mp_launch_hunt(session);
        }
    }

    fn handle_mp_typing(&mut self, input: &Input, field: MpField) {
        if input.pressed(KeyCode::Enter) {
            if field == MpField::Chat {
                self.send_lobby_chat();
            } else {
                self.mp.field = None;
            }
            return;
        }
        let target = match field {
            MpField::SessionName => &mut self.mp.session_name,
            MpField::Port => &mut self.mp.port_text,
            MpField::JoinAddr => &mut self.mp.join_addr,
            MpField::Password => &mut self.mp.password,
            MpField::Chat => &mut self.mp.chat_input,
        };
        if input.pressed(KeyCode::Backspace) {
            target.pop();
        }
        let max_len = match field {
            MpField::Port => 5,
            MpField::SessionName | MpField::JoinAddr | MpField::Password => 64,
            MpField::Chat => 200,
        };
        for c in input.typed.chars() {
            if !c.is_control()
                && (field != MpField::Port || c.is_ascii_digit())
                && target.len() + c.len_utf8() <= max_len
            {
                target.push(c);
            }
        }
    }

    fn send_lobby_chat(&mut self) {
        let line = self.mp.chat_input.trim().to_owned();
        self.mp.chat_input.clear();
        if line.is_empty() {
            return;
        }
        let res = match self.mp.session.as_mut() {
            Some(LobbySession::Host(host)) => host.chat(&line),
            Some(LobbySession::Hunter(hunter)) => hunter.chat(&line),
            Some(LobbySession::Observer(_)) | None => Ok(()),
        };
        if let Err(e) = res {
            self.mp.status = format!("Chat failed: {e}");
        }
    }

    fn click_mp_join(&mut self, p: Option<(f32, f32)>) {
        if inside(p, MP_REFRESH_RECT) {
            if let Some(d) = self.mp.discovery.as_mut() {
                d.refresh();
                self.mp.status = "Refreshing LAN hosts...".to_owned();
            }
            return;
        }
        if inside(p, MP_ADDR_RECT) {
            self.mp.field = Some(MpField::JoinAddr);
            return;
        }
        if inside(p, MP_PASS_RECT) {
            self.mp.field = Some(MpField::Password);
            return;
        }
        for i in 0..self.mp.discovered.len().min(6) {
            let r = (60.0, 160.0 + i as f32 * 34.0, 680.0, 30.0);
            if inside(p, r) {
                self.mp.selected_lan = Some(i);
                self.mp.join_addr = self.mp.discovered[i].addr.to_string();
                self.mp.field = None;
                return;
            }
        }
        let join = inside(p, MP_JOIN_BTN);
        let observe = inside(p, MP_OBSERVE_BTN);
        if join || observe {
            match parse_socket_addr(&self.mp.join_addr) {
                Ok(addr) => {
                    let res = if join {
                        self.mp_connect_hunter(addr, None)
                    } else {
                        self.mp_connect_observer(addr, None)
                    };
                    if let Err(e) = res {
                        self.mp.status = format!("Connect failed: {e}");
                    }
                }
                Err(e) => self.mp.status = e,
            }
        }
    }

    fn click_mp_host(&mut self, p: Option<(f32, f32)>) {
        if inside(p, MP_SESSION_RECT) {
            self.mp.field = Some(MpField::SessionName);
        } else if inside(p, MP_PORT_RECT) {
            self.mp.field = Some(MpField::Port);
        } else if inside(p, MP_PASS_RECT) {
            self.mp.field = Some(MpField::Password);
        } else if inside(p, MP_START_HOST_BTN) {
            if let Err(e) = self.mp_start_host(None) {
                self.mp.status = format!("Host failed: {e}");
            }
        }
    }

    fn click_mp_lobby(&mut self, p: Option<(f32, f32)>) {
        if inside(p, MP_ROSTER_UP_BTN) {
            self.mp.roster_scroll = self.mp.roster_scroll.saturating_sub(1);
            return;
        }
        if inside(p, MP_ROSTER_DOWN_BTN) {
            let max = self.lobby_roster_max_scroll();
            self.mp.roster_scroll = (self.mp.roster_scroll + 1).min(max);
            return;
        }
        if inside(p, MP_CHAT_INPUT_RECT) {
            self.mp.field = Some(MpField::Chat);
            return;
        }
        if inside(p, MP_LEAVE_BTN) {
            self.mp.session = None;
            self.mp.tab = MpTab::Join;
            self.mp.field = None;
            self.mp.roster_scroll = 0;
            self.mp.status = "Left session.".to_owned();
            return;
        }
        if inside(p, MP_ACTION_BTN) {
            let host_drops = matches!(self.mp.session, Some(LobbySession::Host(_)))
                .then(|| self.host_drop_points());
            match self.mp.session.as_mut() {
                Some(LobbySession::Host(host)) => {
                    let drops = host_drops.unwrap_or_default();
                    // Supply drops (F4 in the hunt) are on in every hunt.
                    let mut lobby = host.adapter().session().lobby().clone();
                    lobby.flags.0 |= c2_multiplayer::hnet_proto::msg::LobbyFlags::SUPPLIES;
                    let _ = host.set_lobby(lobby);
                    if let Err(e) = host.start_hunt(&drops, &[]) {
                        self.mp.status = format!("Start hunt failed: {e}");
                    }
                }
                Some(LobbySession::Hunter(hunter)) => {
                    let next = !self.mp.ready;
                    match hunter.client_mut().set_ready(next) {
                        Ok(()) => {
                            self.mp.ready = next;
                            let name = hunter
                                .client()
                                .player()
                                .map(|id| hunter.player_name(id))
                                .unwrap_or_else(|| "Hunter".to_owned());
                            let msg = if next {
                                format!("hunter {name} is ready")
                            } else {
                                format!("hunter {name} is not ready")
                            };
                            let _ = hunter.chat(&msg);
                        }
                        Err(e) => self.mp.status = format!("Ready failed: {e}"),
                    }
                }
                _ => {}
            }
        }
    }

    fn host_drop_points(&self) -> Vec<DropPoint> {
        let fallback = vec![DropPoint {
            player: 0,
            pos: Pos::from_units(128.0, 0.0, 128.0),
            heading: Heading::from_degrees(0.0),
        }];
        let Some(area_path) = self.areas.get(self.choice.area) else {
            return fallback;
        };
        let players: Vec<u8> = match &self.mp.session {
            Some(LobbySession::Host(host)) => {
                let mut ids: Vec<u8> = host
                    .adapter()
                    .session()
                    .roster()
                    .iter()
                    .map(|p| p.player)
                    .collect();
                if ids.is_empty() {
                    ids.push(0);
                }
                ids
            }
            _ => vec![0],
        };
        self.map_plan(area_path, &players)
            .map_or(fallback, |plan| plan.drops)
    }

    /// The drop and extraction plan `_WORLD.TXT` gives the map at `area_path`.
    fn map_plan(
        &self,
        area_path: &std::path::Path,
        players: &[u8],
    ) -> Option<c2_multiplayer::host::MapDropPlan> {
        let bytes = std::fs::read(area_path).ok()?;
        let map = c2_formats::map::parse(&bytes).ok()?;
        let grid = grid_from_map(&map).ok()?;
        let terrain = Terrain {
            grid,
            rule: Rule::M,
        };
        let map_stem = area_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("area1");
        let world = area_path
            .parent()
            .and_then(|d| crate::area_view::find_file(d, "_WORLD.TXT"))
            .and_then(|p| std::fs::read(p).ok())
            .map(|b| World::parse(&b))
            .unwrap_or_else(|| World::parse(&[]));
        Some(drop_plan_from_world(
            &world,
            map_stem,
            Some(&map),
            &terrain,
            players,
            ([128.0, 0.0, 128.0], 0.0),
            hunt_seed(),
        ))
    }

    pub(super) fn draw_multiplayer(&self, out: &mut Vec<Sprite>) {
        use super::terminal::palette;
        let dhc = self.terminal_style();
        if dhc {
            if self.term.is_some() {
                self.term_frame(out);
            } else {
                self.fill(out, self.cover(), palette::BG());
            }
            self.term_box(
                out,
                (36.0, 38.0, 728.0, 536.0),
                palette::PANEL(),
                palette::LINE(),
            );
            self.text(out, 56.0, 44.0, 20.0, palette::HI(), "MULTIPLAYER");
        } else {
            self.fill(out, (0.0, 0.0, 800.0, 600.0), [0.06, 0.09, 0.06, 1.0]);
            self.fill(out, (36.0, 24.0, 728.0, 552.0), [0.10, 0.14, 0.10, 0.95]);
            self.text(out, 56.0, 40.0, 20.0, SAND, "MULTIPLAYER");
        }

        self.mp_button(out, MP_BACK_RECT, "BACK", false);
        if self.mp.session.is_none() {
            self.mp_button(out, MP_TAB_JOIN, "JOIN / LAN", self.mp.tab == MpTab::Join);
            self.mp_button(out, MP_TAB_HOST, "HOST", self.mp.tab == MpTab::Host);
        }

        match self.mp.tab {
            MpTab::Join => self.draw_mp_join(out),
            MpTab::Host => self.draw_mp_host(out),
            MpTab::Lobby => self.draw_mp_lobby(out),
        }

        let status_col = if dhc { palette::MD() } else { HOVER };
        self.text(out, 56.0, 544.0, 14.0, status_col, &self.mp.status);
    }

    fn draw_mp_join(&self, out: &mut Vec<Sprite>) {
        use super::terminal::palette;
        let dhc = self.terminal_style();
        self.text(
            out,
            60.0,
            130.0,
            14.0,
            if dhc { palette::HI() } else { SAND },
            "LAN SESSIONS",
        );
        self.mp_button(out, MP_REFRESH_RECT, "REFRESH", false);
        for (i, entry) in self.mp.discovered.iter().take(6).enumerate() {
            let r = (60.0, 160.0 + i as f32 * 34.0, 680.0, 30.0);
            let selected = self.mp.selected_lan == Some(i) || inside(self.cursor, r);
            if dhc {
                self.term_box(
                    out,
                    r,
                    if selected {
                        palette::MD()
                    } else {
                        palette::BG()
                    },
                    if selected {
                        palette::HI()
                    } else {
                        palette::LINE()
                    },
                );
            } else {
                self.fill(
                    out,
                    r,
                    if selected {
                        [0.20, 0.30, 0.20, 0.9]
                    } else {
                        [0.05, 0.08, 0.05, 0.8]
                    },
                );
            }
            let label = match &entry.info {
                Some(info) => format!(
                    "{}  |  {}  |  {}/{}  |  {}",
                    info.session_name, info.map_id, info.players, info.max_players, info.game_id
                ),
                None => format!("Incompatible host (protocol {})", entry.protocol),
            };
            let text_col = if dhc {
                if selected {
                    palette::INV()
                } else {
                    palette::HI()
                }
            } else {
                SAND
            };
            self.text(out, r.0 + 10.0, r.1 + 8.0, 14.0, text_col, &label);
        }
        if self.mp.discovered.is_empty() {
            self.text(
                out,
                64.0,
                176.0,
                14.0,
                if dhc { palette::LO() } else { DIM },
                "No LAN hosts found yet.",
            );
        }
        self.mp_field(
            out,
            MP_ADDR_RECT,
            "ADDRESS",
            &self.mp.join_addr,
            self.mp.field == Some(MpField::JoinAddr),
        );
        self.mp_field(
            out,
            MP_PASS_RECT,
            "PASSWORD",
            &self.mp.password,
            self.mp.field == Some(MpField::Password),
        );
        self.mp_button(out, MP_JOIN_BTN, "JOIN HUNT", false);
        self.mp_button(out, MP_OBSERVE_BTN, "OBSERVE", false);
    }

    fn draw_mp_host(&self, out: &mut Vec<Sprite>) {
        self.mp_field(
            out,
            MP_SESSION_RECT,
            "SESSION NAME",
            &self.mp.session_name,
            self.mp.field == Some(MpField::SessionName),
        );
        self.mp_field(
            out,
            MP_PORT_RECT,
            "UDP PORT",
            &self.mp.port_text,
            self.mp.field == Some(MpField::Port),
        );
        self.mp_field(
            out,
            MP_PASS_RECT,
            "PASSWORD",
            &self.mp.password,
            self.mp.field == Some(MpField::Password),
        );
        self.mp_button(out, MP_START_HOST_BTN, "START HOST", false);
    }

    fn lobby_roster(&self) -> Vec<(String, bool)> {
        let ready_flag = c2_multiplayer::hnet_proto::msg::PlayerFlags::READY;
        match &self.mp.session {
            Some(LobbySession::Host(host)) => {
                let host_stats = host.stats();
                host.adapter()
                    .session()
                    .roster()
                    .into_iter()
                    .map(|p| {
                        let label = match host_stats
                            .peers
                            .iter()
                            .find(|peer| peer.player == p.player)
                        {
                            Some(peer) if peer.rtt_ms > 0.0 || peer.loss_pct > 0.0 => {
                                format!("{} ({:.0}ms {:.0}%)", p.name, peer.rtt_ms, peer.loss_pct)
                            }
                            _ => p.name.clone(),
                        };
                        (label, p.flags.has(ready_flag))
                    })
                    .collect()
            }
            Some(LobbySession::Hunter(hunter)) => hunter
                .client()
                .client()
                .roster()
                .values()
                .map(|p| (p.name.clone(), p.flags.has(ready_flag)))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn lobby_roster_max_scroll(&self) -> usize {
        self.lobby_roster()
            .len()
            .saturating_sub(MP_ROSTER_VISIBLE_ROWS)
    }

    fn draw_mp_lobby(&self, out: &mut Vec<Sprite>) {
        use super::terminal::palette;
        let dhc = self.terminal_style();
        self.text(
            out,
            60.0,
            124.0,
            16.0,
            if dhc { palette::HI() } else { SAND },
            "SESSION LOBBY",
        );

        let roster = self.lobby_roster();
        if dhc {
            self.term_box(out, MP_ROSTER_RECT, palette::BG(), palette::LINE());
        } else {
            self.fill(out, MP_ROSTER_RECT, [0.04, 0.06, 0.04, 0.85]);
        }
        let header_col = if dhc { palette::MD() } else { HOVER };
        self.text(
            out,
            MP_ROSTER_RECT.0 + 10.0,
            MP_ROSTER_RECT.1 + 10.0,
            12.0,
            header_col,
            &format!("HUNTERS ({})", roster.len()),
        );
        let max_scroll = roster.len().saturating_sub(MP_ROSTER_VISIBLE_ROWS);
        if max_scroll > 0 {
            let up_col = if self.mp.roster_scroll > 0 {
                if dhc {
                    palette::HI()
                } else {
                    HOVER
                }
            } else if dhc {
                palette::LO()
            } else {
                [0.35, 0.38, 0.34, 0.7]
            };
            let dn_col = if self.mp.roster_scroll < max_scroll {
                if dhc {
                    palette::HI()
                } else {
                    HOVER
                }
            } else if dhc {
                palette::LO()
            } else {
                [0.35, 0.38, 0.34, 0.7]
            };
            self.text(
                out,
                MP_ROSTER_UP_BTN.0 + 4.0,
                MP_ROSTER_UP_BTN.1 + 4.0,
                12.0,
                up_col,
                "^",
            );
            self.text(
                out,
                MP_ROSTER_DOWN_BTN.0 + 4.0,
                MP_ROSTER_DOWN_BTN.1 + 4.0,
                12.0,
                dn_col,
                "v",
            );
        }
        let sep_rect = (
            MP_ROSTER_RECT.0 + 8.0,
            MP_ROSTER_RECT.1 + 28.0,
            MP_ROSTER_RECT.2 - 16.0,
            1.0,
        );
        self.fill(
            out,
            sep_rect,
            if dhc {
                palette::LINE()
            } else {
                [0.22, 0.28, 0.20, 0.7]
            },
        );

        let first = self.mp.roster_scroll.min(max_scroll);
        for (i, (name, is_ready)) in roster
            .iter()
            .skip(first)
            .take(MP_ROSTER_VISIBLE_ROWS)
            .enumerate()
        {
            let y = MP_ROSTER_RECT.1 + 36.0 + i as f32 * MP_ROSTER_ROW_H;
            let badge = if *is_ready { "[READY]" } else { "[...]" };
            let badge_w = self.text_width(12.0, badge);
            let badge_x = MP_ROSTER_RECT.0 + MP_ROSTER_RECT.2 - 14.0 - badge_w;
            let badge_col = if *is_ready {
                if dhc {
                    palette::HI()
                } else {
                    HOVER
                }
            } else if dhc {
                palette::MD()
            } else {
                SAND
            };
            let name_col = if dhc { palette::HI() } else { SAND };
            let max_name_w = (badge_x - (MP_ROSTER_RECT.0 + 10.0) - 6.0).max(20.0);
            let mut shown_name = name.clone();
            while !shown_name.is_empty() && self.text_width(12.0, &shown_name) > max_name_w {
                shown_name.pop();
            }
            self.text(out, MP_ROSTER_RECT.0 + 10.0, y, 12.0, name_col, &shown_name);
            self.text(out, badge_x, y, 12.0, badge_col, badge);
        }

        if max_scroll > 0 {
            let track_x = MP_ROSTER_RECT.0 + MP_ROSTER_RECT.2 - 6.0;
            let track_y = MP_ROSTER_RECT.1 + 34.0;
            let track_h = MP_ROSTER_RECT.3 - 42.0;
            let total = roster.len().max(1) as f32;
            let thumb_h = (track_h * (MP_ROSTER_VISIBLE_ROWS as f32 / total)).clamp(18.0, track_h);
            let thumb_y = track_y + (track_h - thumb_h) * (first as f32 / max_scroll as f32);
            self.fill(
                out,
                (track_x, track_y, 3.0, track_h),
                if dhc {
                    palette::LINE()
                } else {
                    [0.12, 0.16, 0.12, 0.7]
                },
            );
            self.fill(
                out,
                (track_x, thumb_y, 3.0, thumb_h),
                if dhc { palette::HI() } else { HOVER },
            );
        }

        let chat_box = (284.0, 152.0, 456.0, 260.0);
        if dhc {
            self.term_box(out, chat_box, palette::BG(), palette::LINE());
        } else {
            self.fill(out, chat_box, [0.04, 0.06, 0.04, 0.85]);
        }
        let start = self.mp.chat_log.len().saturating_sub(12);
        let chat_col = if dhc { palette::HI() } else { SAND };
        for (i, line) in self.mp.chat_log[start..].iter().enumerate() {
            self.text(out, 296.0, 164.0 + i as f32 * 20.0, 13.0, chat_col, line);
        }
        self.mp_field(
            out,
            MP_CHAT_INPUT_RECT,
            "CHAT",
            &self.mp.chat_input,
            self.mp.field == Some(MpField::Chat),
        );
        let action_label = match &self.mp.session {
            Some(LobbySession::Host(_)) => "START HUNT",
            Some(LobbySession::Hunter(_)) => {
                if self.mp.ready {
                    "READY (ON)"
                } else {
                    "READY"
                }
            }
            _ => "WAITING",
        };
        self.mp_button(out, MP_ACTION_BTN, action_label, self.mp.ready);
        self.mp_button(out, MP_LEAVE_BTN, "LEAVE", false);
    }

    fn mp_button(&self, out: &mut Vec<Sprite>, r: Rect, label: &str, active: bool) {
        use super::terminal::palette;
        let hovered = inside(self.cursor, r);
        let col = if self.terminal_style() {
            let (bg, line, col) = if active {
                (palette::MD(), palette::HI(), palette::INV())
            } else if hovered {
                (palette::LINE(), palette::HI(), palette::HI())
            } else {
                (palette::BG(), palette::LINE(), palette::MD())
            };
            self.term_box(out, r, bg, line);
            col
        } else {
            let bg = if active {
                [0.22, 0.36, 0.22, 0.95]
            } else if hovered {
                [0.18, 0.25, 0.18, 0.95]
            } else {
                [0.08, 0.11, 0.08, 0.9]
            };
            self.fill(out, r, bg);
            if hovered || active {
                HOVER
            } else {
                SAND
            }
        };
        let x = r.0 + (r.2 - self.text_width(14.0, label)) / 2.0;
        self.text(out, x, r.1 + 9.0, 14.0, col, label);
    }

    fn mp_field(&self, out: &mut Vec<Sprite>, r: Rect, label: &str, value: &str, focused: bool) {
        use super::terminal::palette;
        let dhc = self.terminal_style();
        self.text(
            out,
            r.0,
            r.1 - 18.0,
            12.0,
            if dhc { palette::LO() } else { DIM },
            label,
        );
        if dhc {
            self.term_box(
                out,
                r,
                if focused {
                    palette::LINE()
                } else {
                    palette::BG()
                },
                if focused {
                    palette::HI()
                } else {
                    palette::LINE()
                },
            );
        } else {
            self.fill(
                out,
                r,
                if focused {
                    [0.16, 0.22, 0.16, 0.95]
                } else {
                    [0.04, 0.06, 0.04, 0.9]
                },
            );
        }
        let shown = if focused {
            format!("{value}_")
        } else {
            value.to_owned()
        };
        let text_col = if dhc {
            if focused {
                palette::HI()
            } else {
                palette::MD()
            }
        } else if focused {
            HOVER
        } else {
            SAND
        };
        self.text(out, r.0 + 8.0, r.1 + 9.0, 14.0, text_col, &shown);
    }
}

fn content_id_str(ns: &str, raw: &str, fallback: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            let l = c.to_ascii_lowercase();
            if l.is_ascii_alphanumeric() || l == '_' || l == '-' || l == '.' {
                l
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('_');
    let slug = if trimmed.is_empty() {
        fallback
    } else {
        trimmed
    };
    format!("{ns}:{slug}")
}

/// Builds a `(unique_id, base_id)` pair for each `_RES.TXT` character slot.
///
/// Alt-skin variants often share the same display name as the default skin.
/// Assigning each duplicate a deterministic unique id (using its `.CAR` file
/// stem, or a numeric suffix on further collisions) prevents host and client
/// from collapsing alt-skins to the first matching `ctype`, while keeping
/// `base_id` intact for score-rule lookup.
pub(crate) fn species_content_ids(
    ns: &str,
    characters: &[c2_formats::res_txt::CharacterDef],
) -> Vec<(String, String)> {
    const MAX_ID_LEN: usize = 60;
    let mut used = std::collections::BTreeSet::new();
    let mut out = Vec::with_capacity(characters.len());
    let truncate_for = |base: &str, suffix_len: usize| -> String {
        let max_base = MAX_ID_LEN.saturating_sub(suffix_len);
        if base.len() <= max_base {
            base.to_owned()
        } else {
            base[..max_base].trim_end_matches(['_', '-', '.']).to_owned()
        }
    };
    for (i, dino) in characters.iter().enumerate() {
        let raw_name = dino.name.as_deref().unwrap_or("creature");
        let base_id = content_id_str(ns, raw_name, &format!("species_{i}"));
        let unique = if used.insert(base_id.clone()) {
            base_id.clone()
        } else {
            let stem = dino
                .file
                .as_deref()
                .and_then(|f| {
                    let tail = f.rsplit(['/', '\\']).next().unwrap_or(f);
                    let no_ext = tail.rsplit_once('.').map_or(tail, |(s, _)| s);
                    let clean: String = no_ext
                        .chars()
                        .map(|c| {
                            let l = c.to_ascii_lowercase();
                            if l.is_ascii_alphanumeric() || l == '_' || l == '-' {
                                l
                            } else {
                                '_'
                            }
                        })
                        .collect();
                    let trimmed = clean.trim_matches(['_', '-']);
                    (!trimmed.is_empty()).then(|| trimmed.to_owned())
                });
            let mut chosen = None;
            if let Some(stem) = stem {
                let suffix = format!(".{stem}");
                let cand = format!("{}{suffix}", truncate_for(&base_id, suffix.len()));
                if used.insert(cand.clone()) {
                    chosen = Some(cand);
                }
            }
            if let Some(c) = chosen {
                c
            } else {
                let mut n = 2u32;
                loop {
                    let suffix = format!("_{n}");
                    let cand = format!("{}{suffix}", truncate_for(&base_id, suffix.len()));
                    if used.insert(cand.clone()) {
                        break cand;
                    }
                    n = n.saturating_add(1);
                }
            }
        };
        out.push((unique, base_id));
    }
    out
}

fn session_can_play(session: &Option<ObserverSession>) -> bool {
    session
        .as_ref()
        .is_some_and(|s| s.hunter().is_some() || s.host().is_some())
}

fn species_clips_for_dino(
    huntdat: &std::path::Path,
    file: Option<&str>,
    clip_maps: Option<&std::collections::BTreeMap<String, c2_mods::mobile_base::ClipMap>>,
) -> Vec<u16> {
    let Some(file) = file else {
        return Vec::new();
    };
    let Some(path) = crate::area_view::find_file(huntdat, file) else {
        return Vec::new();
    };
    let Ok(bytes) = std::fs::read(&path) else {
        return Vec::new();
    };
    let Ok(car) = c2_formats::car::parse(&bytes) else {
        return Vec::new();
    };
    let local_clips: Vec<u16> = car
        .animations
        .iter()
        .take(64)
        .map(|a| c2_core::model::car_anim_duration_ms(a).clamp(1, u16::MAX as u32) as u16)
        .collect();
    if let Some(maps) = clip_maps {
        let stem = std::path::Path::new(file)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(file);
        if let Some(map) = maps
            .get(stem)
            .or_else(|| maps.get(&stem.to_ascii_lowercase()))
        {
            let mut apk_clips = vec![500u16; map.apk_clips.min(64)];
            for (local_idx, &apk_idx) in map.local_to_apk.iter().enumerate() {
                if apk_idx < apk_clips.len() {
                    if let Some(&ms) = local_clips.get(local_idx) {
                        apk_clips[apk_idx] = ms;
                    }
                }
            }
            return apk_clips;
        }
    }
    local_clips
}

fn parse_socket_addr(raw: &str) -> std::result::Result<SocketAddr, String> {
    let trimmed = raw.trim();
    if let Ok(addr) = trimmed.parse::<SocketAddr>() {
        return Ok(addr);
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, DEFAULT_MP_PORT));
    }
    Err("Invalid address (expected IP or IP:PORT).".to_owned())
}

const MP_BACK_RECT: Rect = (630.0, 36.0, 110.0, 32.0);
const MP_TAB_JOIN: Rect = (60.0, 82.0, 150.0, 32.0);
const MP_TAB_HOST: Rect = (220.0, 82.0, 120.0, 32.0);
const MP_REFRESH_RECT: Rect = (610.0, 122.0, 130.0, 30.0);
const MP_ADDR_RECT: Rect = (60.0, 396.0, 340.0, 32.0);
const MP_PASS_RECT: Rect = (420.0, 396.0, 320.0, 32.0);
const MP_JOIN_BTN: Rect = (60.0, 456.0, 160.0, 34.0);
const MP_OBSERVE_BTN: Rect = (236.0, 456.0, 160.0, 34.0);
const MP_SESSION_RECT: Rect = (60.0, 180.0, 340.0, 32.0);
const MP_PORT_RECT: Rect = (60.0, 250.0, 160.0, 32.0);
const MP_START_HOST_BTN: Rect = (60.0, 456.0, 180.0, 34.0);
const MP_ROSTER_RECT: Rect = (60.0, 152.0, 210.0, 260.0);
const MP_ROSTER_UP_BTN: Rect = (224.0, 156.0, 18.0, 20.0);
const MP_ROSTER_DOWN_BTN: Rect = (246.0, 156.0, 18.0, 20.0);
const MP_ROSTER_ROW_H: f32 = 22.0;
const MP_ROSTER_VISIBLE_ROWS: usize = 10;
const MP_CHAT_INPUT_RECT: Rect = (60.0, 444.0, 480.0, 32.0);
const MP_ACTION_BTN: Rect = (556.0, 444.0, 184.0, 32.0);
const MP_LEAVE_BTN: Rect = (556.0, 488.0, 184.0, 32.0);

/// A per-hunt seed for shuffling the map's spawn markers.
fn hunt_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64)
}

/// The weapons-list bits of the loadout's references (`weapon_refs`: the
/// id table's weapon entries, in list order).
fn loadout_mask(weapon_refs: &[u16], loadout: impl Iterator<Item = u16>) -> Bits {
    loadout
        .filter_map(|r| weapon_refs.iter().position(|&i| i == r))
        .collect()
}

#[cfg(test)]
mod loadout_tests {
    use super::*;

    #[test]
    fn the_loadout_mask_holds_weapons_past_127() {
        let refs: Vec<u16> = (0..700).map(|i| i + 5).collect();
        let m = loadout_mask(&refs, [5, 205, 605, 9999].into_iter());
        assert_eq!(m.iter().collect::<Vec<_>>(), [0, 200, 600]);
    }

    #[test]
    fn species_content_ids_disambiguate_alt_skins() {
        let mk = |name: &str, file: Option<&str>| c2_formats::res_txt::CharacterDef {
            name: Some(name.to_owned()),
            file: file.map(str::to_owned),
            ..Default::default()
        };
        let chars = vec![
            mk("Velociraptor", Some("VELO1.CAR")),
            mk("Velociraptor", Some("MODELS\\VELO2.CAR")),
            mk("Velociraptor", Some("VELO2.CAR")),
            mk("Velociraptor", None),
        ];
        let pairs = species_content_ids("c2", &chars);
        assert_eq!(pairs.len(), 4);
        assert_eq!(pairs[0], ("c2:velociraptor".to_owned(), "c2:velociraptor".to_owned()));
        assert_eq!(pairs[1], ("c2:velociraptor.velo2".to_owned(), "c2:velociraptor".to_owned()));
        assert_eq!(pairs[2], ("c2:velociraptor_2".to_owned(), "c2:velociraptor".to_owned()));
        assert_eq!(pairs[3], ("c2:velociraptor_3".to_owned(), "c2:velociraptor".to_owned()));
        // Every generated id must be a valid ContentId and unique.
        let mut seen = std::collections::BTreeSet::new();
        for (unique, _) in &pairs {
            assert!(ContentId::new(unique).is_some(), "invalid ContentId: {unique}");
            assert!(seen.insert(unique.clone()), "duplicate ContentId: {unique}");
        }
    }
}
