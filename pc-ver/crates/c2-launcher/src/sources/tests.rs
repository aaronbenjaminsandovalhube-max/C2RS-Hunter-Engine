use std::fs;
use std::path::Path;

use super::scan::{inspect, walk, Pins};
use super::*;
use crate::publish::tests::Temp;

const ICE_AGE_RES: &str =
    "characters {\n{\n name = 'Mammoth'\n file = 'mamm.car'\n ai = 17\n}\n}\n";

/// A synthetic game folder: `HUNTDAT/_RES.TXT` holding `res`.
fn game(dir: &Path, res: &str) {
    fs::create_dir_all(dir.join("HUNTDAT")).unwrap();
    fs::write(dir.join("HUNTDAT/_RES.TXT"), res).unwrap();
}

fn no_log(_: String) {}

fn pins_for(title: Title, dir: &Path) -> Pins {
    let mut b = Base::default();
    b.base.id = title.base_id().into();
    let data = fs::read(dir.join("HUNTDAT/_RES.TXT")).unwrap();
    b.files
        .insert("HUNTDAT/_RES.TXT".into(), c2_mods::recipe::sha256(&data));
    Pins([(title, b)].into())
}

use c2_mods::recipe::Base;

#[test]
fn a_scan_finds_games_to_three_folders_deep_and_no_further() {
    let t = Temp::new();
    game(&t.0.join("a/b/c2"), "x");
    game(&t.0.join("a/b/c/deep"), "x");
    fs::write(t.0.join("a/phone.APK"), b"apk").unwrap();
    let c = walk(&t.0);
    assert_eq!(c.dirs, vec![t.0.join("a/b/c2")]);
    assert_eq!(c.apks, vec![t.0.join("a/phone.APK")]);
}

#[cfg(unix)]
#[test]
fn a_scan_does_not_follow_links_or_hidden_folders() {
    let t = Temp::new();
    game(&t.0.join("real"), "x");
    std::os::unix::fs::symlink(t.0.join("real"), t.0.join("link")).unwrap();
    game(&t.0.join(".hidden/g"), "x");
    assert_eq!(walk(&t.0).dirs, vec![t.0.join("real")]);
}

fn apk_pins(title: Title, bytes: &[u8]) -> Pins {
    let mut b = Base::default();
    b.base.apk = c2_mods::recipe::sha256(bytes);
    Pins([(title, b)].into())
}

fn ask(title: Option<Title>, path: &Path) -> Ask {
    Ask {
        title,
        path: path.to_path_buf(),
    }
}

#[test]
fn a_pc_folder_is_recognised_by_its_files() {
    let t = Temp::new();
    game(&t.0.join("c2"), "plain");
    game(&t.0.join("ia"), ICE_AGE_RES);
    let r = inspect(Some(&t.0), &[], &Pins::default(), &no_log);
    let titles: Vec<_> = r.found.iter().map(|f| f.title).collect();
    assert_eq!(titles, vec![Title::C2Pc, Title::IceAgePc]);
    assert!(r.found.iter().all(|f| !f.verified && f.note.is_some()));
}

#[test]
fn matching_hashes_verify_and_a_differing_game_with_a_program_is_an_other_game() {
    let t = Temp::new();
    game(&t.0.join("retail"), "plain");
    game(&t.0.join("mod"), "modded");
    fs::write(t.0.join("mod/Mod.exe"), b"x").unwrap();
    fs::write(t.0.join("mod/unins000.exe"), b"x").unwrap();
    game(&t.0.join("edited"), "edited");
    let pins = pins_for(Title::C2Pc, &t.0.join("retail"));
    let r = inspect(Some(&t.0), &[], &pins, &no_log);
    let retail = r.found.iter().find(|f| f.path.ends_with("retail")).unwrap();
    assert!(retail.verified && retail.note.is_none());
    assert_eq!(r.others.len(), 1);
    assert_eq!(r.others[0].name, "mod");
    assert!(r.others[0].program.ends_with("Mod.exe"));
    let edited = r.found.iter().find(|f| f.path.ends_with("edited")).unwrap();
    assert!(!edited.verified && edited.note.is_some());
}

#[test]
fn an_apk_is_recognised_by_its_hash_in_a_scan() {
    let t = Temp::new();
    fs::write(t.0.join("dhc.apk"), b"dinosaur hunter").unwrap();
    fs::write(t.0.join("other.apk"), b"something else").unwrap();
    let pins = apk_pins(Title::DhcApk, b"dinosaur hunter");
    let r = inspect(Some(&t.0), &[], &pins, &no_log);
    assert_eq!(r.found.len(), 1, "an unknown APK is not listed from a scan");
    assert_eq!(
        (r.found[0].title, r.found[0].verified),
        (Title::DhcApk, true)
    );
}

#[test]
fn an_unknown_apk_named_on_its_tile_is_used_as_chosen_and_a_folder_there_is_refused() {
    let t = Temp::new();
    fs::write(t.0.join("mine.apk"), b"other version").unwrap();
    game(&t.0.join("folder"), "x");
    let pins = apk_pins(Title::DhcApk, b"dinosaur hunter");
    let asks = [
        ask(Some(Title::IceAgeApk), &t.0.join("mine.apk")),
        ask(Some(Title::DhcApk), &t.0.join("folder")),
    ];
    let r = inspect(None, &asks, &pins, &no_log);
    assert_eq!(r.found.len(), 1);
    assert_eq!(
        (r.found[0].title, r.found[0].verified),
        (Title::IceAgeApk, false)
    );
    assert_eq!(r.skipped.len(), 1, "{:?}", r.skipped);
}

#[test]
fn a_game_on_the_wrong_tile_is_accepted_under_its_own_title_with_a_note() {
    let t = Temp::new();
    game(&t.0.join("ia"), ICE_AGE_RES);
    let r = inspect(
        None,
        &[ask(Some(Title::C2Pc), &t.0.join("ia"))],
        &Pins::default(),
        &no_log,
    );
    assert_eq!(r.found[0].title, Title::IceAgePc);
    assert!(r.found[0]
        .note
        .as_deref()
        .unwrap()
        .contains("Recognised as"));
}

#[test]
fn one_folder_named_for_two_tiles_or_also_scanned_is_accepted_once() {
    let t = Temp::new();
    game(&t.0.join("g"), "plain");
    let asks = [
        ask(Some(Title::C2Pc), &t.0.join("g")),
        ask(Some(Title::IceAgePc), &t.0.join("g")),
    ];
    let r = inspect(Some(&t.0), &asks, &Pins::default(), &no_log);
    assert_eq!(r.found.len(), 1, "{:?}", r.found);
    assert_eq!(r.found[0].asked, vec![Title::C2Pc, Title::IceAgePc]);
    assert!(r.found[0].note.is_some());
}

fn report_of(t: &Temp) -> Report {
    game(&t.0.join("one"), "plain");
    game(&t.0.join("two"), ICE_AGE_RES);
    game(&t.0.join("mod"), "m");
    fs::write(t.0.join("mod/M.exe"), b"x").unwrap();
    let mut r = inspect(Some(&t.0), &[], &Pins::default(), &no_log);
    r.others.push(Standalone {
        name: "My Mod".into(),
        folder: t.0.join("mod"),
        program: t.0.join("mod/M.exe"),
    });
    r
}

#[test]
fn only_games_switched_on_get_an_instance_and_a_remembered_path() {
    let t = Temp::new();
    let mut c = Confirm::from_report(report_of(&t), &|_| false, &|_| false);
    assert_eq!(c.to_create().len(), c.bases.len(), "all start on");
    c.toggle_base(0);
    c.toggle_other(0);
    assert!(!c.bases[0].on && !c.others[0].on);
    assert!(c
        .to_create()
        .iter()
        .all(|f| f.path != c.bases[0].found.path));
    let (mut s, mut others) = (Sources::default(), Vec::new());
    assert_eq!(c.commit(&mut s, &mut others), 0);
    assert!(others.is_empty());
    // `mod` is off: the other Carnivores 2 folder is the one kept.
    assert_eq!(s.path(Title::C2Pc), Some(t.0.join("one").as_path()));
    assert!(s.path(Title::IceAgePc).is_some());
    c.toggle_base(0);
    c.toggle_other(0);
    assert_eq!(c.commit(&mut s, &mut others), 1);
    assert_eq!(others[0].id, "my-mod");
    // Again: nothing is added twice.
    assert_eq!(c.commit(&mut s, &mut others), 0);
}

#[test]
fn a_game_that_already_has_an_instance_starts_off() {
    let t = Temp::new();
    let had = t.0.join("one");
    let c = Confirm::from_report(report_of(&t), &|p| p == had, &|_| false);
    let one = c.bases.iter().find(|b| b.found.path == had).unwrap();
    assert!(one.has_instance && !one.on);
    assert!(c.to_create().iter().all(|f| f.path != had));
}

#[test]
fn a_missing_or_changed_remembered_path_is_a_problem_not_cleared() {
    let t = Temp::new();
    game(&t.0.join("pc"), "x");
    fs::write(t.0.join("a.apk"), b"12345").unwrap();
    let mut s = Sources::default();
    s.remember(Title::C2Pc, &t.0.join("pc"));
    s.remember(Title::DhcApk, &t.0.join("a.apk"));
    assert!(s.problems().is_empty());
    fs::write(t.0.join("a.apk"), b"123456789").unwrap();
    fs::remove_dir_all(t.0.join("pc/HUNTDAT")).unwrap();
    let p = s.problems();
    assert_eq!(p.len(), 2);
    assert!(p.iter().all(|p| p.why == Why::Changed));
    fs::remove_dir_all(t.0.join("pc")).unwrap();
    assert_eq!(s.problems()[0].why, Why::Missing);
    assert!(s.problems()[0].message().contains("not there"));
    assert_eq!(s.paths.len(), 2, "nothing was cleared");
    s.forget(Title::C2Pc);
    assert_eq!(s.paths.len(), 1);
}

#[test]
fn the_remembered_apk_overlays_android_builds_only() {
    let t = Temp::new();
    fs::write(t.0.join("a.apk"), b"x").unwrap();
    let mut s = Sources::default();
    s.remember(Title::DhcApk, &t.0.join("a.apk"));
    s.remember(Title::IceAgeApk, &t.0.join("gone.apk"));
    assert_eq!(
        s.android_overlay(Build::Android, Title::C2Pc),
        Some(t.0.join("a.apk"))
    );
    for b in [Build::Windows, Build::ThreeDs, Build::WiiU] {
        assert_eq!(s.android_overlay(b, Title::C2Pc), None);
    }
    // The Ice Age APK is remembered but gone; an APK base needs no overlay.
    assert_eq!(s.android_overlay(Build::Android, Title::IceAgePc), None);
    assert_eq!(s.android_overlay(Build::Android, Title::DhcApk), None);
}

#[test]
fn sources_are_kept_in_the_settings_file() {
    let mut s = Sources {
        setup_done: true,
        ..Default::default()
    };
    s.paths.insert(
        Title::IceAgeApk,
        Remembered {
            path: "/x/ia.apk".into(),
            size: Some(7),
        },
    );
    let cfg = crate::config::Config {
        sources: s.clone(),
        ..Default::default()
    };
    let back: crate::config::Config = toml::from_str(&toml::to_string(&cfg).unwrap()).unwrap();
    assert_eq!(back.sources, s);
}

#[test]
fn the_whats_new_view_is_the_newest_changelog_section() {
    let log = "# Changelog\n\n## Unreleased\n\n- a\n\n## 0.1\n\n- b\n";
    let s = latest_changes(log);
    assert!(s.contains("- a") && !s.contains("- b"));
    assert!(latest_changes(include_str!("../../../../../CHANGELOG.md")).contains("##"));
}
