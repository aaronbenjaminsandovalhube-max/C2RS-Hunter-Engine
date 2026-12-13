//! A guard on the simulation: the synthetic game's hunt, run headless for a
//! fixed number of ticks, must end in the state pinned here. The game files
//! are written by [`synthetic`](super::super::synthetic), so it runs in CI.
//!
//! The pinned values were taken from the tree before the multiplayer work.
//! A change in them means the single-player simulation changed: if that is
//! intended, re-pin with a note in `docs/DECISIONS.md`; if not, it is a bug.

use std::path::Path;

use c2_core::game::{GameEvent, HuntInput};
use c2_core::scenario::{state_hash, STATE_HASH_VERSION};

use super::{HeadlessHunt, TICK_MS};

/// Ticks of each run (60 s of game time).
const TICKS: u32 = 6000;

/// `STATE_HASH_VERSION` the pins below were taken with.
const PINNED_VERSION: u32 = 2;

/// Where the hash is taken, in ticks.
const CHECKPOINTS: [u32; 3] = [1000, 3000, TICKS];

/// The hashes at [`CHECKPOINTS`] for seeds 1 and 7.
const PINNED: [(u32, [u64; 3]); 2] = [
    (
        1,
        [0xcd25e8b494d53ad3, 0xc3297c9ca6fb5f46, 0x0ccd8e57bfb30b57],
    ),
    (
        7,
        [0x178561dc64d16133, 0x99fe6c97e25a4497, 0x8809e25a604dcf22],
    ),
];

/// Runs the synthetic hunt of `seed`; its state hash after each of the
/// given tick counts (ascending).
fn run(game: &Path, seed: u32, at: &[u32]) -> Vec<u64> {
    let mut h = HeadlessHunt::load(game, seed).unwrap();
    let cars: Vec<Option<&c2_formats::car::Car>> = h.game.cars.iter().map(Option::as_ref).collect();
    let mut events: Vec<GameEvent> = Vec::new();
    let mut out = Vec::new();
    for tick in 1..=TICKS {
        h.hunt.tick(
            &h.game.area,
            &cars,
            &HuntInput::default(),
            TICK_MS,
            &mut events,
        );
        events.clear();
        if at.contains(&tick) {
            out.push(state_hash(&h.hunt));
        }
    }
    out
}

#[test]
fn the_synthetic_hunt_ends_in_the_pinned_state() {
    assert_eq!(
        STATE_HASH_VERSION, PINNED_VERSION,
        "the hash's definition changed: re-pin"
    );
    let scratch = crate::test_support::Scratch::new("golden-hash");
    let game = scratch.path().join("game");
    super::super::synthetic::write(&game).unwrap();
    for (seed, pinned) in PINNED {
        let hashes = run(&game, seed, &CHECKPOINTS);
        // The same run again must agree (nothing but the seed decides it).
        assert_eq!(
            hashes,
            run(&game, seed, &CHECKPOINTS),
            "seed {seed} repeats"
        );
        assert_ne!(hashes[0], hashes[2], "seed {seed}: the hunt moved on");
        let now: Vec<String> = hashes.iter().map(|h| format!("{h:#018x}")).collect();
        assert_eq!(
            hashes, pinned,
            "seed {seed}: the state changed, now {now:?}"
        );
    }
}
