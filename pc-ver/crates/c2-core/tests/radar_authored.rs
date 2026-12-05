//! Authored radar data through the whole path: `_RES.TXT` text, the
//! resolved block for a map, time and pick (`Tables::read`,
//! `read_picked_anywhere`), `Tuning`, and the shared radar classifier.
//! Synthetic data always; Fallen Kings' own file when `C2_FALLEN_KINGS_RES`
//! names it (skipped otherwise).
// Reads `_RES.TXT` through `c2_core::mee`, which portable-hunt leaves out.
#![cfg(any(feature = "std", feature = "portable-load"))]

use c2_core::dino::Tuning;
use c2_core::game::radar::{classify, RadarInput, RadarKind, RadarPolicy};
use c2_core::mee::{read_picked_anywhere, tuning};
use c2_formats::bits::Bits;
use c2_formats::mee::Hunt;
use c2_formats::res_txt::ResTxt;

/// The resolved tuning of every character for one hunt.
fn resolved(text: &str, area: u32, time: u8, picked: Bits) -> Vec<(String, Tuning)> {
    let res = ResTxt::parse(text).unwrap_or_else(|e| panic!("{e}"));
    let h = Hunt {
        area: Some(area),
        time,
        picked,
    };
    let m = read_picked_anywhere(&res, &h, &[]);
    m.tables
        .characters
        .iter()
        .map(|c| {
            (
                c.block
                    .get(&["name"])
                    .unwrap_or_default()
                    .trim()
                    .trim_matches('\'')
                    .to_string(),
                tuning(&c.block),
            )
        })
        .collect()
}

fn named<'a>(all: &'a [(String, Tuning)], name: &str) -> &'a Tuning {
    all.iter()
        .find(|(n, _)| n == name)
        .map(|(_, t)| t)
        .unwrap_or_else(|| panic!("{name} missing"))
}

/// Fallen Kings' shapes: a boss marked inside an area block, a pick block
/// that sets a colour next to `radar = FALSE`, a time-conditional mark,
/// and an unmarked roamer.
const RES: &str = "characters {\n\
{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Boss'\n ai = 32\n\
 overwrite area4 {\n  Mystery = TRUE\n  radar =TRUE\n  radR = 240\n  radG = 100\n  radB = 240\n }\n}\n\
{\n name = 'Hidden'\n ai = 10\n callNo = 1\n\
 overwrite char5 {\n  radar = FALSE\n  radG = 240\n }\n}\n\
{\n name = 'Dusk'\n ai = 11\n\
 overwrite time2 {\n  radar = TRUE\n  radR = 10\n }\n}\n\
{\n name = 'Roamer'\n ai = 12\n}\n}\n.\n";

#[test]
fn authored_marks_follow_the_map() {
    let on = resolved(RES, 4, 1, Bits::NONE);
    let t = named(&on, "Boss");
    assert_eq!(t.radar, Some(true));
    assert_eq!(t.radar_rgb, Some([240, 100, 240]));
    assert!(t.mystery);
    let off = resolved(RES, 1, 1, Bits::NONE);
    let t = named(&off, "Boss");
    assert_eq!((t.radar, t.radar_rgb, t.mystery), (None, None, false));
}

#[test]
fn authored_marks_follow_the_time() {
    assert_eq!(
        named(&resolved(RES, 1, 2, Bits::NONE), "Dusk").radar,
        Some(true)
    );
    assert_eq!(named(&resolved(RES, 1, 0, Bits::NONE), "Dusk").radar, None);
    // A missing channel is 0 (the engine's zeroed entry).
    assert_eq!(
        named(&resolved(RES, 1, 2, Bits::NONE), "Dusk").radar_rgb,
        Some([10, 0, 0])
    );
}

#[test]
fn a_pick_keeps_an_explicit_false_and_never_writes_a_flag() {
    let picked = resolved(RES, 1, 1, Bits::bit(5));
    let t = named(&picked, "Hidden");
    assert_eq!(t.radar, Some(false), "authored FALSE survives the pick");
    assert_eq!(t.radar_rgb, Some([0, 240, 0]));
    // Unpicked: no flag at all (missing, not FALSE).
    assert_eq!(
        named(&resolved(RES, 1, 1, Bits::NONE), "Hidden").radar,
        None
    );
    // Picking another animal writes nothing onto the roamer.
    assert_eq!(named(&picked, "Roamer").radar, None);
}

#[test]
fn original_data_has_no_radar_fields() {
    let all = resolved(
        "characters {\n{\n name = 'Moschops'\n ai = 10\n}\n}\n.\n",
        1,
        1,
        Bits::NONE,
    );
    let t = &all[0].1;
    assert_eq!((t.radar, t.radar_rgb, t.mystery), (None, None, false));
}

#[test]
fn the_classifier_agrees_with_the_resolved_data() {
    let picked = resolved(RES, 4, 1, Bits::bit(5));
    let input = |name: &str, picked_flag: bool| {
        let t = named(&picked, name);
        RadarInput {
            picked: picked_flag,
            authored: t.radar,
            rgb: t.radar_rgb,
            mystery: t.mystery,
            huntable: true,
            ..Default::default()
        }
    };
    let boss = classify(&input("Boss", false), RadarPolicy::ON).expect("shown");
    assert_eq!(
        (boss.kind, boss.rgb, boss.mystery),
        (RadarKind::Authored, Some([240, 100, 240]), true)
    );
    let roamer = classify(&input("Roamer", false), RadarPolicy::ON).expect("shown");
    assert_eq!(roamer.kind, RadarKind::Secret);
}

#[test]
fn fallen_kings_bosses() {
    let Some(path) = std::env::var_os("C2_FALLEN_KINGS_RES") else {
        return;
    };
    let text = String::from_utf8_lossy(&std::fs::read(path).expect("read _RES.TXT")).into_owned();
    // Mother Tartaurus: purple on area 7 only, without "?".
    let t = named(&resolved(&text, 7, 1, Bits::NONE), "Mother Tartaurus").clone();
    assert_eq!(
        (t.radar, t.radar_rgb, t.mystery),
        (Some(true), Some([240, 100, 240]), false)
    );
    // Same block elsewhere: the plain Proceratosaurus, no mark.
    let elsewhere = resolved(&text, 1, 1, Bits::NONE);
    assert_eq!(elsewhere[9].0, "Proceratosaurus");
    assert_eq!(elsewhere[9].1.radar, None);
    // Prognathodon: an aquatic boss, purple "?" on area 4.
    let t = named(&resolved(&text, 4, 1, Bits::NONE), "Prognathodon").clone();
    assert_eq!(
        (t.radar, t.radar_rgb, t.mystery),
        (Some(true), Some([240, 100, 240]), true)
    );
    // Callovosaurus: only with Giant Herbivores (slot 5) picked, hidden but
    // coloured; picking keeps the flag as written.
    let t = named(&resolved(&text, 1, 1, Bits::bit(5)), "Callovosaurus").clone();
    assert_eq!((t.radar, t.radar_rgb), (Some(false), Some([0, 240, 0])));
}

#[test]
fn bilewaters_hornet_is_hidden_when_picked() {
    let Some(path) = std::env::var_os("C2_BILEWATERS_RES") else {
        eprintln!("skipped: C2_BILEWATERS_RES not set");
        return;
    };
    let text = String::from_utf8_lossy(&std::fs::read(path).expect("read _RES.TXT")).into_owned();
    let picked = resolved(&text, 1, 1, Bits::bit(2));
    let hornet = picked
        .iter()
        .find(|(n, t)| n == "Hornet" && t.mee_ai == Some(10))
        .map(|(_, t)| t)
        .expect("the huntable Hornet");
    assert_eq!(hornet.radar, Some(false));
    let input = RadarInput {
        picked: true,
        authored: hornet.radar,
        rgb: hornet.radar_rgb,
        mystery: hornet.mystery,
        huntable: true,
        ..Default::default()
    };
    assert_eq!(
        classify(&input, RadarPolicy::ON).map(|d| d.kind),
        Some(RadarKind::Secret)
    );
    assert_eq!(classify(&input, RadarPolicy::OFF), None);
}

/// The registry's radar choices (`radarDotR/G/B`, `radarHide`,
/// `radarAlways`, `radarColorOf`) reach `Tuning`, and the original's data has none.
#[test]
fn the_species_registrys_radar_marks_reach_the_tuning() {
    let all = resolved(
        "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Skin'\n ai = 10\n radar = TRUE\n radR = 240\n radarDotR = 0\n radarDotG = 128\n radarDotB = 300\n radarAlways = TRUE\n radarColorOf = 3\n}\n\
{\n name = 'Gone'\n ai = 10\n radarHide = TRUE\n}\n\
{\n name = 'Plain'\n ai = 10\n}\n}\n.\n",
        1,
        1,
        Bits::NONE,
    );
    let t = named(&all, "Skin");
    assert_eq!(t.radar_dot_rgb, Some([0, 128, 255]));
    assert!(t.radar_always && !t.radar_hide);
    assert_eq!(t.radar_color_of, Some(3));
    assert_eq!(t.radar_rgb, Some([240, 0, 0]), "the authored colour stays");
    assert!(named(&all, "Gone").radar_hide);
    let p = named(&all, "Plain");
    assert_eq!(
        (
            p.radar_dot_rgb,
            p.radar_hide,
            p.radar_always,
            p.radar_color_of
        ),
        (None, false, false, None)
    );
}
