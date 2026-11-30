//! Pinned overlays (`[[overlays]]`) that differ from the recipe: the shared
//! verdict of `c2-pc`, `c2-vr`, the console cooker and the launcher, and the
//! folders the game is then read from. Synthetic data.
#![allow(clippy::expect_used)]

use std::path::{Path, PathBuf};

use c2_mods::recipe::{
    check_folder, locate_games, overlay_roots, recipe_folders, sha256, Located, OverlayCheck,
    Recipe, RecipeMod,
};

const RES: &str = "weapons {\r\n}\r\nprices {\r\n start = 100\r\n}\r\n.\r\n";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("c2-overlay-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("scratch");
        Self(d)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write(root: &Path, path: &str, data: &[u8]) {
    let p = root.join(path);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    std::fs::write(p, data).expect("write");
}

/// A game folder whose `ME.CAR` holds `data`.
fn game(root: &Path, name: &str, data: &[u8]) -> PathBuf {
    let dir = root.join(name);
    write(&dir, "HUNTDAT/_RES.TXT", RES.as_bytes());
    write(&dir, "HUNTDAT/ME.CAR", data);
    dir
}

/// An overlay entry `id` pinning the rules and `ME.CAR` as `pinned`.
fn entry(id: &str) -> RecipeMod {
    RecipeMod {
        id: id.into(),
        url: format!("https://example.com/{id}"),
        files: [
            ("HUNTDAT/_RES.TXT".to_string(), sha256(RES.as_bytes())),
            ("HUNTDAT/ME.CAR".to_string(), sha256(b"pinned")),
        ]
        .into(),
        ..Default::default()
    }
}

/// `--mods ID=FOLDER`.
fn given(id: &str, dir: &Path) -> PathBuf {
    PathBuf::from(format!("{id}={}", dir.display()))
}

fn roots(found: &[Located], accept: &[&str]) -> Result<Vec<PathBuf>, String> {
    let accept: Vec<String> = accept.iter().map(|s| s.to_string()).collect();
    overlay_roots(found, &accept)
}

#[test]
fn a_matching_overlay_needs_no_acceptance() {
    let s = Scratch::new("matches");
    let me = game(&s.0, "release", b"pinned");
    let found = locate_games(&[entry("me")], &[given("me", &me)]);
    assert_eq!(found[0].overlay_check(), OverlayCheck::Matches(&me));
    assert_eq!(roots(&found, &[]), Ok(vec![me.clone()]));
    assert_eq!(roots(&found, &["me"]), Ok(vec![me]));
}

#[test]
fn a_differing_overlay_is_used_only_when_accepted() {
    let s = Scratch::new("differs");
    let me = game(&s.0, "release", b"another release");
    let found = locate_games(&[entry("me")], &[given("me", &me)]);
    assert_eq!(found[0].overlay_check(), OverlayCheck::Differs(&me));
    let why = roots(&found, &[]).expect_err("refused");
    assert!(why.contains("1 different"), "{why}");
    assert!(why.contains("--accept-overlay me"), "{why}");
    assert_eq!(roots(&found, &["me"]), Ok(vec![me]));
}

#[test]
fn an_accepted_overlay_may_be_missing_files() {
    let s = Scratch::new("missing-file");
    let me = game(&s.0, "release", b"pinned");
    std::fs::remove_file(me.join("HUNTDAT/ME.CAR")).expect("remove");
    let found = locate_games(&[entry("me")], &[given("me", &me)]);
    let why = roots(&found, &[]).expect_err("refused");
    assert!(why.contains("1 missing"), "{why}");
    assert_eq!(roots(&found, &["me"]), Ok(vec![me]));
}

#[test]
fn a_wrapper_folder_given_for_an_overlay_is_accepted_as_its_game() {
    let s = Scratch::new("wrapper");
    let inner = game(&s.0, "download/inner", b"edited");
    let found = locate_games(&[entry("me")], &[given("me", &s.0.join("download"))]);
    assert_eq!(roots(&found, &["me"]), Ok(vec![inner]));
}

#[test]
fn accepting_one_overlay_accepts_no_other() {
    let s = Scratch::new("one");
    let (a, b) = (game(&s.0, "a", b"edited a"), game(&s.0, "b", b"edited b"));
    let found = locate_games(&[entry("a"), entry("b")], &[given("a", &a), given("b", &b)]);
    let why = roots(&found, &["a"]).expect_err("b is refused");
    assert!(why.contains("--accept-overlay b"), "{why}");
    assert_eq!(roots(&found, &["a", "b"]), Ok(vec![a, b]));
}

#[test]
fn a_folder_without_the_overlay_or_a_games_data_is_never_accepted() {
    let s = Scratch::new("never");
    let empty = s.0.join("empty");
    std::fs::create_dir_all(&empty).expect("empty");
    // Files, but no game data.
    let notes = s.0.join("notes");
    write(&notes, "readme.txt", b"notes");
    // A HUNTDAT without a game's rules.
    let bare = s.0.join("bare");
    write(&bare, "HUNTDAT/ME.CAR", b"edited");
    // Paths pinned from the unpacked download, with no game in it.
    let wrapped = s.0.join("Release");
    write(&wrapped, "notes.txt", b"edited");
    let mut from_above = entry("me");
    from_above.files = [("Release/notes.txt".to_string(), sha256(b"pinned"))].into();
    for (name, e, dir) in [
        ("gone", entry("me"), s.0.join("gone")),
        ("empty", entry("me"), empty),
        ("notes", entry("me"), notes),
        ("bare", entry("me"), bare),
        ("above", from_above, wrapped),
    ] {
        let found = locate_games(std::slice::from_ref(&e), &[given("me", &dir)]);
        assert_eq!(found[0].overlay_check(), OverlayCheck::NotFound, "{name}");
        assert!(roots(&found, &["me"]).is_err(), "{name}");
        let one = check_folder(&e, &dir, true);
        assert_eq!(one.overlay_check(), OverlayCheck::NotFound, "{name}");
    }
}

/// A search (`--mods DOWNLOADS`) can settle on any folder holding some of
/// the files, the base game included: that is never accepted.
#[test]
fn a_folder_found_by_searching_is_not_accepted() {
    let s = Scratch::new("search");
    let other = game(&s.0, "downloads/me", b"some other game");
    let found = locate_games(&[entry("me")], &[s.0.join("downloads")]);
    assert_eq!(found[0].overlay_check(), OverlayCheck::NotGiven(&other));
    let why = roots(&found, &["me"]).expect_err("refused");
    assert!(why.contains("--mods me=FOLDER"), "{why}");
}

/// A downloads folder searched too may hold a differing copy with more of
/// the files: the folder given for the overlay is still the one judged.
#[test]
fn the_folder_given_for_an_overlay_wins_over_one_found_by_searching() {
    let s = Scratch::new("given-wins");
    // Neither matches `ME.CAR`; only the searched copy has the rules as pinned.
    let mine = game(&s.0, "mine", b"my edit");
    write(&mine, "HUNTDAT/_RES.TXT", b"my rules");
    game(&s.0, "downloads/me", b"an older copy");
    for dirs in [
        [s.0.join("downloads"), given("me", &mine)],
        [given("me", &mine), s.0.join("downloads")],
    ] {
        let found = locate_games(&[entry("me")], &dirs);
        assert_eq!(found[0].overlay_check(), OverlayCheck::Differs(&mine));
        assert_eq!(roots(&found, &["me"]), Ok(vec![mine.clone()]));
    }
}

/// The folder given for the overlay holds none of it, so the search falls
/// back to another entry's folder: that one is not the accepted overlay.
#[test]
fn another_entrys_folder_never_stands_in_for_an_accepted_overlay() {
    let s = Scratch::new("fallback");
    let gone = s.0.join("gone");
    let standalone = game(&s.0, "standalone", b"standalone");
    let dirs = [given("me", &gone), given("sa", &standalone)];
    let found = locate_games(&[entry("me")], &dirs);
    assert!(roots(&found, &["me"]).is_err(), "{found:?}");
}

/// The launcher's recipe page checks the one folder given for the entry.
#[test]
fn a_folder_checked_alone_is_the_one_given_for_the_entry() {
    let s = Scratch::new("alone");
    let me = game(&s.0, "any name", b"edited");
    let found = check_folder(&entry("me"), &me, true);
    assert_eq!(found.overlay_check(), OverlayCheck::Differs(&me));
}

/// The game, then the recipe's pinned overlays in its order, whatever
/// `--overlay` folders were given; without pins, the folders as given.
#[test]
fn pinned_overlays_take_the_place_of_the_overlay_folders() {
    let s = Scratch::new("layers");
    let (a, b) = (game(&s.0, "a", b"pinned"), game(&s.0, "b", b"edited"));
    let bases = [s.0.join("game"), s.0.join("settings")];
    let mut r = Recipe {
        overlays: vec![entry("b"), entry("a")],
        ..Default::default()
    };
    let found = locate_games(&r.overlays, &[given("a", &a), given("b", &b)]);
    let accept = ["b".to_string()];
    assert_eq!(
        recipe_folders(&r, &bases, &found, &accept),
        Ok(vec![bases[0].clone(), b, a])
    );
    assert_eq!(
        recipe_folders(&r, &bases, &found, &[]),
        Err(roots(&found, &[]).expect_err("b differs"))
    );
    assert!(recipe_folders(&r, &[], &found, &accept).is_err());
    r.overlays.clear();
    assert_eq!(recipe_folders(&r, &bases, &[], &[]), Ok(bases.to_vec()));
}

/// The lines `c2-pc recipe verify` and `c2-vr play` print.
#[test]
fn the_report_lists_what_differs_and_what_was_accepted() {
    let s = Scratch::new("report");
    let me = game(&s.0, "release", b"another release");
    let found = locate_games(&[entry("me")], &[given("me", &me)]);
    let mut lines = vec![
        format!("  overlay me: NEEDS ATTENTION ({})", me.display()),
        "    different HUNTDAT/ME.CAR".to_string(),
        "    get it from https://example.com/me".to_string(),
    ];
    assert_eq!(found[0].report("overlay", &[]), lines);
    let accept = ["me".to_string()];
    // Only an overlay is ever used anyway.
    assert_eq!(found[0].report("mod", &accept)[1..], lines[1..]);
    lines.push("    used anyway (--accept-overlay me)".into());
    assert_eq!(found[0].report("overlay", &accept), lines);
    let gone = locate_games(&[entry("me")], &[given("me", &s.0.join("gone"))]);
    let lines = gone[0].report("overlay", &accept);
    assert_eq!(lines[0], "  overlay me: NEEDS ATTENTION (not found)");
    assert!(
        lines.iter().all(|l| !l.contains("used anyway")),
        "{lines:?}"
    );
}
