//! The host's view of each remote hunter's figure clip.
//!
//! A client's figure comes from its sample buffer; the host has only each
//! hunter's newest accepted state and the shots it accepted, which are what
//! a [`FigureTrack`] needs (NETWORK 8.10).

use std::collections::BTreeMap;

use hnet::sync::world::StoredHunter;
use hnet_proto::figure::{FigureLengths, FigurePose, FigureTrack};
use hnet_proto::types::Time32;

/// One track per remote hunter.
#[derive(Default)]
pub(crate) struct HostFigures {
    tracks: BTreeMap<u8, FigureTrack>,
}

impl HostFigures {
    /// Notes the hunter's newest state.
    pub fn state(&mut self, player: u8, stored: &StoredHunter) {
        self.tracks
            .entry(player)
            .or_default()
            .states(stored.sample_time, [(stored.sample_time, &stored.state)]);
    }

    /// Notes a shot the hunter fired.
    pub fn shot(&mut self, player: u8, fire_time: Time32) {
        self.tracks.entry(player).or_default().shot(fire_time);
    }

    /// The hunter's clip at session time `t`.
    pub fn pose(&mut self, player: u8, t: Time32, lengths: &FigureLengths) -> Option<FigurePose> {
        let track = self.tracks.get_mut(&player)?;
        track.prune(t);
        track.pose(t, lengths)
    }

    /// Forgets a hunter who left.
    pub fn forget(&mut self, player: u8) {
        self.tracks.remove(&player);
    }

    pub fn clear(&mut self) {
        self.tracks.clear();
    }
}
