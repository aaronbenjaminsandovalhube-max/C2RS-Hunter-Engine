//! Shared client-side mod decision, `JoinReport`, and `Capabilities` helpers
//! for [`crate::hunter::HunterClient`] and [`crate::observer::ObserverClient`].

use hnet::clock::Clock;
use hnet::session::data::{edition, set_hash};
use hnet::session::{Client, ClientConfig, JoinRequest};
use hnet::socket::DatagramSocket;
use hnet_mods::decision::{
    Capabilities, JoinDecision, JoinReport, Joiner, ListAccess, ListedVersion, Outcome, OwnMod,
    RowC,
};
use hnet_mods::{ContentHash, SetHash};
use hnet_proto::types::{Engine, Hash33, Reason};

use crate::Error;

/// Client-side mod policy and capability inputs used during `SESSION_INFO` negotiation.
#[derive(Clone, Debug)]
pub struct ModJoinConfig {
    /// Player's own enabled/disabled mods in load order.
    pub own_mods: Vec<OwnMod>,
    /// Content hashes present in the local session mod store.
    pub store: Vec<ContentHash>,
    /// Session set hash of the cached mod set, if any.
    pub cached_set: Option<SetHash>,
    /// Base games this edition can play.
    pub playable_games: Vec<String>,
    /// Base games installed locally.
    pub installed_games: Vec<String>,
    /// Known community mod list entries (for `ListAccess::Reachable`).
    pub mod_list: Vec<ListedVersion>,
    /// Highest script API level supported (0 for none).
    pub script_api: u16,
    /// Whether this client executes Lua scripts.
    pub lua: bool,
    /// Supported engine feature flags.
    pub features: Vec<String>,
    /// Whether to download needed session mods without prompting.
    pub download_without_asking: bool,
    /// Whether the connection is metered.
    pub metered: bool,
}

impl ModJoinConfig {
    /// Builds default join mod settings for `game_id`.
    pub fn for_game(game_id: &str) -> Self {
        Self {
            own_mods: Vec::new(),
            store: Vec::new(),
            cached_set: None,
            playable_games: vec![game_id.to_owned()],
            installed_games: vec![game_id.to_owned()],
            mod_list: Vec::new(),
            script_api: 0,
            lua: false,
            features: Vec::new(),
            download_without_asking: false,
            metered: false,
        }
    }
}

/// Applies capability fields from `cfg` onto an `hnet` [`ClientConfig`].
pub(crate) fn apply_client_caps(client_cfg: &mut ClientConfig, cfg: &ModJoinConfig) {
    client_cfg.script_api = cfg.script_api;
    client_cfg.lua = cfg.lua;
    client_cfg.features = cfg.features.clone();
}

/// Tracks the mod decision and `JoinReport` for a single client connection.
pub(crate) struct ModJoinState {
    joiner: Joiner,
    mod_list: Vec<ListedVersion>,
    decision: Option<JoinDecision>,
    report: Option<JoinReport>,
}

impl ModJoinState {
    pub(crate) fn new(engine: Engine, engine_version: &str, cfg: ModJoinConfig) -> Self {
        let ed = edition(engine);
        let caps = Capabilities {
            edition: ed,
            version: engine_version.to_owned(),
            mod_kinds: ed.loads().to_vec(),
            content_api: 1,
            script_api: cfg.script_api,
            lua: cfg.lua,
            features: cfg.features,
        };
        let joiner = Joiner {
            caps,
            playable_games: cfg.playable_games,
            installed_games: cfg.installed_games,
            own_mods: cfg.own_mods,
            store: cfg.store,
            cached_set: cfg.cached_set,
            download_without_asking: cfg.download_without_asking,
            metered: cfg.metered,
        };
        Self {
            joiner,
            mod_list: cfg.mod_list,
            decision: None,
            report: None,
        }
    }

    pub(crate) fn decision(&self) -> Option<&JoinDecision> {
        self.decision.as_ref()
    }

    /// Runs `Client::decide` on `SESSION_INFO` and either sends `HELLO` or leaves with the refusal reason.
    ///
    /// Returns `Ok(None)` when joining proceeds, or `Ok(Some((reason, text)))` when the join is
    /// blocked by the decision table.
    pub(crate) fn on_session_info<S: DatagramSocket, C: Clock>(
        &mut self,
        client: &mut Client<S, C>,
        password: Option<String>,
        observer: bool,
    ) -> Result<Option<(Reason, String)>, Error> {
        let decision = client
            .decide(&self.joiner, ListAccess::Reachable(&self.mod_list))
            .ok_or_else(|| Error::Session("missing session info".to_owned()))?;
        let outcome = decision.outcome;
        let report = decision.report();
        let refusal = refusal_reason(&decision);
        self.decision = Some(decision);

        match outcome {
            Outcome::Join | Outcome::JoinCached => {
                self.report = report;
                client
                    .join(JoinRequest { password, observer })
                    .map_err(|e| Error::Session(e.to_string()))?;
                Ok(None)
            }
            Outcome::DownloadAndJoin { .. } | Outcome::CannotJoin => {
                let (reason, text) = refusal;
                client.leave(reason, &text);
                Ok(Some((reason, text)))
            }
        }
    }

    /// Returns the `JoinReport` produced by `decide`, or a fallback empty report for `fallback_set_hash`.
    pub(crate) fn build_join_report(
        &self,
        fallback_set_hash: &Hash33,
    ) -> Result<JoinReport, Error> {
        if let Some(report) = &self.report {
            return Ok(report.clone());
        }
        let hash = set_hash(fallback_set_hash)
            .ok_or_else(|| Error::Session("session info had invalid set_hash".to_owned()))?;
        Ok(JoinReport {
            set_hash: hash,
            own_mods: Vec::new(),
        })
    }
}

fn refusal_reason(decision: &JoinDecision) -> (Reason, String) {
    let text = decision
        .texts
        .first()
        .map(hnet_mods::text::Text::english)
        .unwrap_or_else(|| "cannot join session due to mod policy".to_owned());
    let reason = if decision.reason == Some(hnet_mods::decision::Reason::ModsListInvalid) {
        Reason::ModsListInvalid
    } else if decision
        .rows
        .iter()
        .any(|r| matches!(r, RowC::C1 | RowC::C2))
    {
        Reason::BaseGameMismatch
    } else {
        Reason::ModsMismatch
    };
    (reason, text)
}
