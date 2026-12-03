//! Holding the breath to steady the rifle (not in the original, which only
//! crouches to steady the aim). The breath is a reserve that drains while
//! held and refills while not; running dry leaves the hunter winded until
//! it has refilled part of the way, so it cannot be held for ever.

/// How long the breath can be held from a full reserve (ms).
pub const BREATH_MS: i32 = 3_000;
/// Refill speed: milliseconds of reserve per millisecond of rest (a full
/// reserve takes 6 s).
const REFILL_NUM: i32 = 1;
const REFILL_DEN: i32 = 2;
/// Once winded, the reserve that must come back before holding again (ms).
pub const WINDED_UNTIL_MS: i32 = 1_500;

/// The hunter's held breath.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Breath {
    /// Breath left (ms of holding), `0..=BREATH_MS`.
    pub reserve_ms: i32,
    /// Ran dry: no holding until the reserve is back to
    /// [`WINDED_UNTIL_MS`].
    pub winded: bool,
    /// Held this tick.
    pub holding: bool,
}

impl Default for Breath {
    fn default() -> Self {
        Self {
            reserve_ms: BREATH_MS,
            winded: false,
            holding: false,
        }
    }
}

impl Breath {
    /// One tick of `dt` ms with the hold button down or not; true while the
    /// breath is held.
    pub fn tick(&mut self, wants: bool, dt: i32) -> bool {
        let dt = dt.max(0);
        self.holding = wants && !self.winded && self.reserve_ms > 0;
        if self.holding {
            self.reserve_ms = (self.reserve_ms - dt).max(0);
            if self.reserve_ms == 0 {
                self.winded = true;
                self.holding = false;
            }
        } else {
            self.reserve_ms = (self.reserve_ms + dt * REFILL_NUM / REFILL_DEN).min(BREATH_MS);
            if self.winded && self.reserve_ms >= WINDED_UNTIL_MS {
                self.winded = false;
            }
        }
        self.holding
    }

    /// The reserve as a share of a full one, `0.0..=1.0`.
    pub fn fraction(&self) -> f32 {
        self.reserve_ms as f32 / BREATH_MS as f32
    }
}
