//! `play`'s arguments and game folders, on synthetic data.

use std::path::{Path, PathBuf};

use c2_mods::recipe::{locate_games, overlay_roots, sha256, Recipe, MODS_REQUIRED};

use super::*;
use crate::game::Game;

const RES: &str = "weapons {\r\n}\r\nprices {\r\n start = 100\r\n}\r\n.\r\n";

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Scratch {
    /// A scratch folder with a game in `game`.
    fn new(name: &str) -> Self {
        let d = std::env::temp_dir().join(format!("c2-vr-play-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let s = Self(d);
        s.game("game", b"base");
        s
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn write(&self, path: &str, data: &[u8]) {
        let p = self.path(path);
        std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
        std::fs::write(p, data).expect("write");
    }

    /// A game folder whose `ME.CAR` holds `data`.
    fn game(&self, name: &str, data: &[u8]) -> PathBuf {
        self.write(&format!("{name}/HUNTDAT/_RES.TXT"), RES.as_bytes());
        self.write(&format!("{name}/HUNTDAT/ME.CAR"), data);
        self.path(name)
    }

    /// A recipe pinning each of `overlays` (id, its `ME.CAR`), with `more`
    /// after them.
    fn recipe(&self, overlays: &[(&str, &[u8])], more: &str) -> PathBuf {
        let mut text = "[recipe]\nid = \"r\"\nbase = \"b\"\n".to_string();
        for (id, data) in overlays {
            text.push_str(&format!(
                "\n[[overlays]]\nid = \"{id}\"\nurl = \"https://example.com/{id}\"\n\
                 [overlays.files]\n\"HUNTDAT/_RES.TXT\" = \"{}\"\n\
                 \"HUNTDAT/ME.CAR\" = \"{}\"\n",
                sha256(RES.as_bytes()),
                sha256(data)
            ));
        }
        text.push_str(more);
        self.write("r.toml", text.as_bytes());
        self.path("r.toml")
    }

    /// The arguments the launcher gives for `recipe`: the game, the recipe,
    /// `--mods ID=FOLDER` for each of `mods`, then `more`.
    fn args(&self, recipe: &Path, mods: &[(&str, &Path)], more: &[&str]) -> PlayArgs {
        let mut a = vec![
            self.path("game").display().to_string(),
            "--recipe".into(),
            recipe.display().to_string(),
        ];
        for (id, dir) in mods {
            a.extend(["--mods".into(), format!("{id}={}", dir.display())]);
        }
        a.extend(more.iter().map(|s| s.to_string()));
        PlayArgs::parse(&a)
    }
}

fn refusal(a: &PlayArgs) -> String {
    match game_folders(a) {
        Ok(f) => panic!("loaded {f:?}"),
        Err(e) => format!("{e:#}"),
    }
}

fn overlays(a: &PlayArgs) -> Vec<PathBuf> {
    game_folders(a).unwrap_or_else(|e| panic!("{e:#}")).1
}

fn strings(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[test]
fn play_args_as_the_launcher_sends_them() {
    let a = PlayArgs::parse(&strings(&[
        "/g",
        "--overlay",
        "/me",
        "--mod",
        "/a",
        "--balance",
        "/b.toml",
        "--mobile-menu",
        "--bounded-flee",
        "--standalone",
        "/s",
        "--skip",
        "1=area2",
        "--menu-art",
        "/art",
        "--recipe",
        "/r.toml",
        "--mods",
        "me=/m",
        "--mods",
        "/downloads",
        "--accept-base",
        "--accept-overlay",
        "me",
        "--accept-overlay",
        "two",
        "--offer-survival",
    ]));
    let paths = |p: &[&str]| p.iter().map(PathBuf::from).collect::<Vec<_>>();
    assert_eq!(
        a,
        PlayArgs {
            game: Some("/g".into()),
            overlays: paths(&["/me"]),
            addons: paths(&["/a"]),
            standalones: paths(&["/s"]),
            recipe: Some("/r.toml".into()),
            mods: paths(&["me=/m", "/downloads"]),
            accept_overlays: strings(&["me", "two"]),
            bounded_flee: true,
            left_handed: false,
        }
    );
}

#[test]
fn a_flag_without_a_value_takes_nothing() {
    for flag in [
        "--accept-base",
        "--bounded-flee",
        "--left-handed",
        "--classic",
        "--dhc-only",
        "--mobile-menu",
        "--offer-survival",
        "--species-registry",
        "--no-species-registry",
    ] {
        let a = PlayArgs::parse(&strings(&[flag, "/g", flag, "--recipe", "/r.toml"]));
        assert_eq!(a.game, Some("/g".into()), "{flag}");
        assert_eq!(a.recipe, Some("/r.toml".into()), "{flag}");
    }
    // An option left without its value at the end.
    let a = PlayArgs::parse(&strings(&["/g", "--recipe"]));
    assert_eq!((a.game, a.recipe), (Some("/g".into()), None));
}

#[test]
fn pinned_overlays_are_loaded_in_the_recipes_order() {
    let s = Scratch::new("order");
    let (a, b) = (s.game("a", b"first"), s.game("b", b"second"));
    let unrelated = s.game("settings", b"settings");
    let recipe = s.recipe(&[("a", b"first"), ("b", b"second")], "");
    // `--mods` the other way round, and an `--overlay` the pins replace.
    let args = s.args(
        &recipe,
        &[("b", &b), ("a", &a)],
        &["--overlay", &unrelated.display().to_string()],
    );
    let (game, over) = game_folders(&args).expect("folders");
    assert_eq!(game, s.path("game"));
    assert_eq!(over, [a.clone(), b.clone()]);
    // The latest overlay's files come first, the game's last.
    let huntdat = Game::new(&game, &over).expect("game").huntdat;
    let want = [&b, &a, &game].map(|d| d.join("HUNTDAT"));
    assert_eq!(huntdat, want);
    // The folders `c2-pc` layers: its verdict on the same entries.
    let r = Recipe::load(&recipe).expect("recipe");
    let found = locate_games(&r.overlays, &args.mods);
    assert_eq!(overlay_roots(&found, &[]), Ok(over));
}

#[test]
fn a_pinned_overlay_is_found_in_a_download_and_by_searching() {
    let s = Scratch::new("search");
    let me = s.game("downloads/release/files", b"pinned");
    let recipe = s.recipe(&[("me", b"pinned")], "");
    // The folder above the game, given for it.
    let given = s.args(&recipe, &[("me", &s.path("downloads/release"))], &[]);
    assert_eq!(overlays(&given), std::slice::from_ref(&me));
    // A downloads folder looked through.
    let downloads = s.path("downloads").display().to_string();
    let searched = s.args(&recipe, &[], &["--mods", &downloads]);
    assert_eq!(overlays(&searched), [me]);
}

#[test]
fn a_differing_overlay_is_loaded_only_when_accepted() {
    let s = Scratch::new("differs");
    let me = s.game("me", b"another release");
    let recipe = s.recipe(&[("me", b"pinned")], "");
    for more in [
        &[][..],
        &["--accept-base"],
        &["--accept-overlay", "someone-else"],
    ] {
        let args = s.args(&recipe, &[("me", &me)], more);
        let why = refusal(&args);
        assert!(why.contains("--accept-overlay me"), "{more:?}: {why}");
        // The words `c2-pc` refuses with.
        let r = Recipe::load(&recipe).expect("recipe");
        let found = locate_games(&r.overlays, &args.mods);
        let accepted = &args.accept_overlays;
        assert_eq!(overlay_roots(&found, accepted), Err(why), "{more:?}");
    }
    // As the launcher sends both choices.
    let both = ["--accept-base", "--accept-overlay", "me"];
    assert_eq!(overlays(&s.args(&recipe, &[("me", &me)], &both)), [me]);
}

#[test]
fn an_overlay_that_cannot_be_used_is_refused() {
    let s = Scratch::new("unusable");
    let recipe = s.recipe(&[("me", b"pinned")], "");
    let accept = ["--accept-overlay", "me"];
    // Not given at all.
    assert_eq!(refusal(&s.args(&recipe, &[], &accept)), MODS_REQUIRED);
    // Gone, or no game.
    s.write("empty/readme.txt", b"x");
    for dir in [s.path("gone"), s.path("empty")] {
        let why = refusal(&s.args(&recipe, &[("me", &dir)], &accept));
        assert!(why.contains("was not found"), "{}: {why}", dir.display());
    }
    // A differing copy found by searching is not accepted.
    s.game("downloads/me", b"edited");
    let downloads = s.path("downloads").display().to_string();
    let why = refusal(&s.args(
        &recipe,
        &[],
        &["--mods", &downloads, "--accept-overlay", "me"],
    ));
    assert!(why.contains("was found by searching"), "{why}");
}

/// Listed files matching in a folder that holds no game: `c2-pc` refuses it
/// when it reads it, and so does VR rather than leaving it out.
#[test]
fn a_matching_folder_without_game_data_is_refused() {
    let s = Scratch::new("no-huntdat");
    s.write("me/notes.dat", b"x");
    s.write(
        "r.toml",
        format!(
            "[recipe]\nid = \"r\"\n[[overlays]]\nid = \"me\"\n\
             [overlays.files]\n\"me/notes.dat\" = \"{}\"\n",
            sha256(b"x")
        )
        .as_bytes(),
    );
    let args = s.args(&s.path("r.toml"), &[("me", &s.path("me"))], &[]);
    let why = refusal(&args);
    assert!(why.contains("HUNTDAT"), "{why}");
}

#[test]
fn without_pinned_overlays_the_overlay_folders_are_loaded() {
    let s = Scratch::new("unpinned");
    let me = s.game("me", b"x").display().to_string();
    // Add-ons and standalone games listed: VR loads none, and asks for no
    // `--mods`.
    let recipe = s.recipe(
        &[],
        "\n[[mods]]\nid = \"m\"\n[mods.files]\n\"HUNTDAT/A.CAR\" = \"sha256:00\"\n\n\
         [[standalones]]\nid = \"s\"\n[standalones.files]\n\"HUNTDAT/B.CAR\" = \"sha256:00\"\n",
    );
    for mods in [&[][..], &["--mods", "m=/nowhere"]] {
        let more = [&["--overlay", me.as_str()], mods].concat();
        assert_eq!(overlays(&s.args(&recipe, &[], &more)), [s.path("me")]);
    }
    // No recipe.
    let game = s.path("game").display().to_string();
    let plain = PlayArgs::parse(&strings(&[&game, "--overlay", &me]));
    assert_eq!(overlays(&plain), [s.path("me")]);
    assert!(overlays(&PlayArgs::parse(&strings(&[&game]))).is_empty());
}

/// `c2-pc play` combines `--standalone` games without reading the recipe.
#[test]
fn standalone_games_given_leave_the_recipes_overlays_aside() {
    let s = Scratch::new("standalone");
    let recipe = s.recipe(&[("me", b"pinned")], "");
    let args = s.args(&recipe, &[], &["--standalone", "/s"]);
    assert!(overlays(&args).is_empty());
}

#[test]
fn bad_folders_and_recipes_are_refused() {
    let s = Scratch::new("bad");
    let game = s.path("game").display().to_string();
    let none = PlayArgs::parse(&[]);
    assert!(refusal(&none).contains("no game folder"));
    s.write("empty/readme.txt", b"x");
    let empty = s.path("empty").display().to_string();
    let not_game = PlayArgs::parse(&strings(&[&empty]));
    assert!(refusal(&not_game).contains("not a game folder"));
    let recipe = s.recipe(&[("me", b"pinned")], "");
    // Every `--overlay` must hold a game, as for `c2-pc`, even one the pins
    // replace.
    let args = s.args(&recipe, &[], &["--overlay", &empty]);
    assert!(refusal(&args).contains("no HUNTDAT folder"));
    let missing = s.path("missing.toml").display().to_string();
    let args = PlayArgs::parse(&strings(&[&game, "--recipe", &missing]));
    assert!(refusal(&args).contains("missing.toml"));
}
