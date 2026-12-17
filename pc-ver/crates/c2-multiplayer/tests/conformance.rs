use std::error::Error;
use std::path::Path;

use c2_multiplayer::replay::run_replay;
use c2_multiplayer::synthetic::{SyntheticBase, SYNTHETIC_GRID_HASH, SYNTHETIC_SPECIES};
use hnet::record::{compare, DumpFile, Tolerances};

fn check_recording(name: &str) -> Result<(), Box<dyn Error>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/conformance");
    let rec_path = dir.join(format!("{name}.hnrec"));
    let exp_path = dir.join(format!("{name}.expected.json"));

    let bytes = std::fs::read(&rec_path)?;
    let exp_text = std::fs::read_to_string(&exp_path)?;

    let dump = run_replay(&format!("{name}.hnrec"), &bytes)?;
    let actual = DumpFile::parse(&dump.to_json()).map_err(std::io::Error::other)?;
    let expected = DumpFile::parse(&exp_text).map_err(std::io::Error::other)?;

    let report = compare(&expected, &actual, Tolerances::default());
    assert!(report.passed(), "{name}:\n{}", report.display(20));
    Ok(())
}

#[test]
fn synthetic_base_matches_canonical_grid_and_species_clips() -> Result<(), Box<dyn Error>> {
    let base = SyntheticBase::new()?;
    let hex: String = base
        .terrain
        .grid
        .hash()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(hex, SYNTHETIC_GRID_HASH);
    assert_eq!(base.cars.len(), SYNTHETIC_SPECIES.len());
    for (car, (id, clips)) in base.cars.iter().zip(SYNTHETIC_SPECIES) {
        assert_eq!(car.animations.len(), clips, "clip count for {id}");
    }
    Ok(())
}

#[test]
fn replay_puppets_basic() -> Result<(), Box<dyn Error>> {
    check_recording("puppets_basic")
}

#[test]
fn replay_puppets_loss() -> Result<(), Box<dyn Error>> {
    check_recording("puppets_loss")
}

#[test]
fn replay_bodies() -> Result<(), Box<dyn Error>> {
    check_recording("bodies")
}

#[test]
fn replay_flyers() -> Result<(), Box<dyn Error>> {
    check_recording("flyers")
}

#[test]
fn replay_clips_all() -> Result<(), Box<dyn Error>> {
    check_recording("clips_all")
}

#[test]
fn replay_weather() -> Result<(), Box<dyn Error>> {
    check_recording("weather")
}

#[test]
fn replay_late_join() -> Result<(), Box<dyn Error>> {
    check_recording("late_join")
}

#[test]
fn replay_reconnect() -> Result<(), Box<dyn Error>> {
    check_recording("reconnect")
}

#[test]
fn replay_shots() -> Result<(), Box<dyn Error>> {
    check_recording("shots")
}

#[test]
fn replay_hunters() -> Result<(), Box<dyn Error>> {
    check_recording("hunters")
}

#[test]
fn replay_kill_trophy() -> Result<(), Box<dyn Error>> {
    check_recording("kill_trophy")
}

#[test]
fn replay_helicopters() -> Result<(), Box<dyn Error>> {
    check_recording("helicopters")
}
