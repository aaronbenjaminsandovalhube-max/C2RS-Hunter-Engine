//! Creature behavior's senses (`dino::behave`, an instance setting):
//! multipliers and range caps on the original's sight, smell and hearing.

use super::support::setup;
use crate::area::Area;
use crate::dino::behave::Rules;
use crate::game::{Hunt, HuntInput};
use crate::CELL;
#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

/// The hunt's one animal (a herbivore called "Stego"), no wind. `text`:
/// the settings file (`None`: creature behavior off).
fn hunt_with(text: Option<&str>) -> (Area, Hunt) {
    let (area, mut hunt, _) = setup(false);
    hunt.wind.speed = 0.0;
    hunt.herd.species[1].info.name = "Stego".into();
    hunt.herd.behavior = text.and_then(|t| {
        let f = c2_formats::behavior::Behavior::parse(t.as_bytes());
        Rules::from_file(&f, &hunt.herd.species)
    });
    (area, hunt)
}

/// Puts the animal `d` units in front of the hunter, facing him.
fn stand(hunt: &mut Hunt, d: f32) {
    let c = &mut hunt.herd.chars[0];
    c.pos = [hunt.player.x, c.pos[1], hunt.player.z - d];
    (c.lookx, c.lookz) = (0.0, 1.0);
}

fn value(hunt: &mut Hunt, area: &Area, d: f32) -> Option<f32> {
    stand(hunt, d);
    hunt.notice(area, 0, false).map(|n| n.0)
}

/// Vanilla is unchanged: no settings, or settings that name nothing,
/// leave every detection value and every noise as the original's.
#[test]
fn without_values_detection_is_the_originals() {
    for text in [
        None,
        Some("behavior 1\n"),
        Some("behavior 1\nanimal Other\nsight 300\n"),
    ] {
        let (area, mut plain) = hunt_with(None);
        let (_, mut set) = hunt_with(text);
        for cells in [4, 10, 30, 60, 90, 120] {
            let d = cells as f32 * CELL;
            assert_eq!(
                value(&mut plain, &area, d),
                value(&mut set, &area, d),
                "{text:?} at {cells} cells"
            );
        }
        for h in [&mut plain, &mut set] {
            stand(h, 30.0 * CELL);
            h.make_noise([h.player.x, 640.0, h.player.z], 40.0 * CELL);
        }
        assert_eq!(plain.herd.chars[0].state, set.herd.chars[0].state);
    }
}

/// Above the alarm threshold the value scales with the senses (below
/// it the original clamps the value to the distance factor).
#[test]
fn sight_and_smell_multipliers_scale_detection() {
    let (area, mut plain) = hunt_with(None);
    let (_, mut dull) = hunt_with(Some("behavior 1\nanimal stego\nsight 50\nsmell 50\n"));
    let d = (4..400)
        .map(|cells| cells as f32 * CELL)
        .find(|&d| value(&mut plain, &area, d).is_some_and(|k| k > 1.1))
        .expect("an unnoticed distance in range");
    let (Some(k0), Some(k1)) = (value(&mut plain, &area, d), value(&mut dull, &area, d)) else {
        panic!("out of range at {d}");
    };
    assert!((k1 - k0 * 2.0).abs() < 1e-4, "{k0} -> {k1}");
    // Keener senses notice him there.
    let (_, mut keen) = hunt_with(Some("behavior 1\nanimal stego\nsight 200\nsmell 200\n"));
    assert!(value(&mut keen, &area, d).is_some_and(|k| k < 1.0));
}

#[test]
fn a_range_cap_hides_the_hunter_beyond_it() {
    let (area, mut capped) = hunt_with(Some(
        "behavior 1\nanimal Stego\nsight_range 5\nsmell_range 5\n",
    ));
    let (_, mut plain) = hunt_with(None);
    let d = 10.0 * CELL;
    assert!(value(&mut plain, &area, d).is_some_and(|k| k < 1.0), "seen");
    assert!(value(&mut capped, &area, d).is_some_and(|k| k.is_infinite()));
    capped.check_afraid(&area, 10);
    assert_eq!(capped.herd.chars[0].state, 0, "not alarmed");
    assert!(value(&mut capped, &area, 4.0 * CELL).is_some_and(|k| k < 1.0));
}

#[test]
fn hearing_scales_and_caps_how_far_a_noise_carries() {
    let noise = |text: Option<&str>, cells: f32| {
        let (_, mut h) = hunt_with(text);
        stand(&mut h, cells * CELL);
        // The hunter's own position: far from any sight or smell check.
        h.make_noise([h.player.x, 640.0, h.player.z], 40.0 * CELL);
        h.herd.chars[0].state != 0
    };
    assert!(!noise(None, 50.0), "out of earshot");
    assert!(noise(Some("behavior 1\nanimal Stego\nhearing 150\n"), 50.0));
    assert!(noise(None, 20.0));
    assert!(!noise(
        Some("behavior 1\nanimal Stego\nhearing_range 10\n"),
        20.0
    ));
}

/// Two runs with the same seed and settings repeat exactly.
#[test]
fn a_hunt_with_behavior_repeats() {
    let run = || {
        let (area, mut hunt) = hunt_with(Some("behavior 1\nanimal Stego\nsight 150\n"));
        stand(&mut hunt, 25.0 * CELL);
        let mut out = Vec::new();
        for _ in 0..300 {
            hunt.tick(&area, &[], &HuntInput::default(), 10, &mut out);
        }
        let c = &hunt.herd.chars[0];
        (c.pos, c.state, c.tgx, c.tgz, c.afraid_time)
    };
    assert_eq!(run(), run());
}
