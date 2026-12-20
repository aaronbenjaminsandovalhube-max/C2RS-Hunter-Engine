//! The Wii U benchmark's hunts: the console's own `bench_scene.rs` run on
//! the host over the original game. Each scene must end in the state the
//! 3DS benchmark records, so results compare across the two consoles.
#![allow(dead_code)] // included console sources: some items are read only by the console build
#![allow(clippy::expect_used)]

extern crate alloc;

// The Wii U sources keep their own workspace's style.
#[allow(dead_code)]
#[rustfmt::skip]
#[allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::unwrap_used,
    clippy::large_enum_variant,
    clippy::chunks_exact_to_as_chunks
)]
#[path = "../../../../wiiu-ver/perf-probe/src/pick_mask.rs"]
mod pick_mask;
#[path = "../../../../wiiu-ver/perf-probe/src/install.rs"]
mod install;
#[allow(dead_code)]
#[rustfmt::skip]
#[allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::unwrap_used,
    clippy::large_enum_variant,
    clippy::chunks_exact_to_as_chunks
)]
#[path = "../../../../wiiu-ver/perf-probe/src/hunt_setup.rs"]
mod hunt_setup;
#[allow(dead_code)]
#[rustfmt::skip]
#[path = "../../../../wiiu-ver/perf-probe/src/bench_scene.rs"]
mod bench_scene;
mod real_data;

use std::path::Path;

use c2_core::bench_plan::{self as plan, Scene};
use c2_vfs::{DirBackend, Vfs};

/// Animals and `state` per scene, as the 3DS benchmark (version 1) records
/// them on an Old 3DS.
const EXPECTED: [(&str, usize, u32); 6] = [
    ("area1-spin", 19, 0xde61_6a77),
    ("area1-travel", 19, 0xd99c_8b54),
    ("area1-crowd20", 27, 0x2cd3_9ef8),
    ("area1-crowd40", 47, 0x9ec2_b9f4),
    ("area3-spin", 19, 0xe73b_548a),
    ("area3-travel", 19, 0x5109_94db),
];

/// The animals and final state of `scene`, run to its end.
fn run(install: &install::Install, scene: &Scene) -> (usize, u32) {
    let mut l = bench_scene::load(install, scene).expect("the scene loads");
    let start = (l.hunt.player.x, l.hunt.player.z);
    let cars: Vec<_> = l.cars.iter().map(Option::as_ref).collect();
    let mut events = Vec::new();
    for frame in 0..plan::SETTLE + plan::MEASURE {
        events.clear();
        bench_scene::step(
            &mut l.hunt,
            &l.area,
            &cars,
            scene,
            start,
            frame,
            &mut events,
        );
    }
    (l.hunt.herd.chars.len(), bench_scene::state(&l.hunt))
}

#[test]
fn real_benchmark_scenes_end_as_on_the_3ds() {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source/c2-original");
    if !game.join("HUNTDAT").is_dir() {
        real_data::skip("local base game not present");
        return;
    }
    let mut vfs = Vfs::new();
    vfs.push(
        "game",
        Box::new(DirBackend::new(&game).expect("the game folder opens")),
    );
    let info = install::Info::parse("areas = AREA1,AREA2,AREA3,AREA4,AREA5,TROPHY\n");
    let install = install::Install::open(vfs, info).expect("the game has rules");
    let got: Vec<_> = plan::SCENES
        .iter()
        .map(|s| {
            let (animals, state) = run(&install, s);
            (s.name, animals, state)
        })
        .collect();
    assert_eq!(got, EXPECTED, "{got:x?}");
}
