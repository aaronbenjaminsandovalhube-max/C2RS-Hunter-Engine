//! Respawn timing shared by the client and the host player.
//!
//! After a death the life machine goes `Dead -> Spectating -> Arriving ->
//! Alive`; the host allows `Spectating -> Arriving` only once the lobby's
//! respawn delay has passed since the death. The game keeps the death camera
//! until then ([`c2_core::game::Hunt::respawn_hold`]) and restarts the hunt at
//! the hunter's original drop point.

use hnet_proto::msg::{LobbyFlags, LobbySettings};

/// Added to the lobby's respawn delay before `Arriving` is asked for, so the
/// request does not reach the host ahead of its own clock for the death.
pub const RESPAWN_MARGIN_MS: i32 = 1_000;

/// Steps between two respawn requests while the host has not accepted one.
const RETRY_STEPS: u32 = 30;

/// How long after dying a hunter waits before asking to respawn, ms. `None`:
/// the lobby has respawning off.
pub fn respawn_wait_ms(lobby: &LobbySettings) -> Option<i32> {
    lobby
        .flags
        .has(LobbyFlags::RESPAWN)
        .then(|| i32::from(lobby.respawn_delay) * 1_000 + RESPAWN_MARGIN_MS)
}

/// A hunter's respawn bookkeeping: where it re-enters and when to ask.
#[derive(Debug, Default, Clone)]
pub struct Respawn {
    point: Option<[f32; 3]>,
    cooldown: u32,
}

impl Respawn {
    /// Sets the original drop point (C2RS local coordinates).
    pub fn set_point(&mut self, pos: [f32; 3]) {
        self.point = Some(pos);
    }

    /// The drop point, or `fallback` when none was set.
    pub fn point_or(&self, fallback: [f32; 3]) -> [f32; 3] {
        self.point.unwrap_or(fallback)
    }

    /// Whether a respawn request should go out now: respawning is on, the
    /// wait since the death (`death_ms`, `None` once the hunt restarted) is
    /// over, and the last request is not too recent.
    pub fn due(&mut self, death_ms: Option<i32>, wait_ms: Option<i32>) -> bool {
        self.cooldown = self.cooldown.saturating_sub(1);
        let Some(wait) = wait_ms else { return false };
        if self.cooldown > 0 || death_ms.is_some_and(|t| t < wait) {
            return false;
        }
        self.cooldown = RETRY_STEPS;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_only_after_the_wait_and_not_every_step() {
        let mut r = Respawn::default();
        assert!(!r.due(Some(5_000), Some(6_000)), "too early");
        assert!(!r.due(Some(20_000), None), "respawn is off");
        assert!(r.due(Some(6_000), Some(6_000)));
        assert!(!r.due(Some(6_100), Some(6_000)), "cooling down");
        for _ in 0..RETRY_STEPS - 2 {
            assert!(!r.due(Some(6_200), Some(6_000)));
        }
        assert!(r.due(Some(9_000), Some(6_000)), "asks again");
    }

    #[test]
    fn point_falls_back_to_the_current_position() {
        let mut r = Respawn::default();
        assert_eq!(r.point_or([1.0, 2.0, 3.0]), [1.0, 2.0, 3.0]);
        r.set_point([4.0, 5.0, 6.0]);
        assert_eq!(r.point_or([1.0, 2.0, 3.0]), [4.0, 5.0, 6.0]);
    }
}
