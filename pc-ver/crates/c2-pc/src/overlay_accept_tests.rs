//! `--accept-overlay` through the command line: `recipe verify`, `recipe
//! build` and `recipe preview` use a pinned overlay that differs only when
//! it is accepted. Synthetic data only.

use std::path::{Path, PathBuf};

use c2_mods::recipe::sha256;

use crate::cli::run;

const RES: &str = "weapons {\r\n{\r\n name = 'Pistol'\r\n power = 1\r\n}\r\n}\r\n\
                   prices {\r\n start = 100\r\n}\r\n.\r\n";
const MENU: &str = "menu {\r\n}\r\n.\r\n";

pub(crate) struct Fixture {
    dir: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Fixture {
    pub(crate) fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("c2rs-overlay-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = Self { dir };
        f.game("game", b"base");
        f
    }

    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// A game folder whose `X.CAR` holds `data`.
    fn game(&self, name: &str, data: &[u8]) -> PathBuf {
        let h = self.dir.join(name).join("HUNTDAT");
        std::fs::create_dir_all(&h).expect("game");
        std::fs::write(h.join("_RES.TXT"), RES).expect("res");
        std::fs::write(h.join("_MENU.TXT"), MENU).expect("menu");
        std::fs::write(h.join("X.CAR"), data).expect("car");
        self.path(name)
    }

    /// A recipe `id` with the entries `tables`, each `(table, id)` pinning
    /// `X.CAR` as `pinned`.
    fn recipe(&self, id: &str, base: &str, tables: &[(&str, &str)]) -> PathBuf {
        let mut text = format!("[recipe]\nid = \"{id}\"\nbase = \"{base}\"\n");
        for (table, entry) in tables {
            text.push_str(&format!(
                "\n[[{table}]]\nid = \"{entry}\"\n\n[{table}.files]\n\
                 \"HUNTDAT/X.CAR\" = \"{}\"\n",
                sha256(b"pinned")
            ));
        }
        let path = self.path(&format!("{id}.toml"));
        std::fs::write(&path, text).expect("recipe");
        path
    }

    /// A base hash list `bases/b.toml` the game differs from.
    fn base_list(&self) {
        std::fs::create_dir_all(self.path("bases")).expect("bases");
        let list = format!(
            "[base]\nid = \"b\"\n\n[files]\n\"HUNTDAT/X.CAR\" = \"{}\"\n",
            sha256(b"the listed base")
        );
        std::fs::write(self.path("bases/b.toml"), list).expect("list");
    }

    /// `c2-pc recipe SUB RECIPE --base game [--mods ID=FOLDER]... [more]`.
    pub(crate) fn run(
        &self,
        sub: &str,
        recipe: &Path,
        mods: &[(&str, &Path)],
        more: &[&str],
    ) -> Result<(), String> {
        let mut a: Vec<String> = vec![
            "recipe".into(),
            sub.into(),
            recipe.display().to_string(),
            "--base".into(),
            self.path("game").display().to_string(),
        ];
        for (id, dir) in mods {
            a.extend(["--mods".into(), format!("{id}={}", dir.display())]);
        }
        if sub != "verify" {
            let out = self.path(&format!("out-{sub}"));
            a.extend(["--out".into(), out.display().to_string()]);
        }
        a.extend(more.iter().map(|s| s.to_string()));
        run(a).map_err(|e| format!("{e:#}"))
    }
}

#[test]
fn a_differing_overlay_is_built_only_when_accepted() {
    let f = Fixture::new("build");
    let me = f.game("me", b"another release");
    let recipe = f.recipe("overlay-build", "", &[("overlays", "me")]);
    let mods = [("me", me.as_path())];
    for sub in ["verify", "build"] {
        let why = f.run(sub, &recipe, &mods, &[]).expect_err(sub);
        assert!(why.contains("--accept-overlay me"), "{sub}: {why}");
    }
    assert!(!f.path("out-build").exists(), "nothing written");
    let accept = ["--accept-overlay", "me"];
    f.run("verify", &recipe, &mods, &accept).expect("verify");
    f.run("build", &recipe, &mods, &accept).expect("build");
    let built = std::fs::read(f.path("out-build/HUNTDAT/X.CAR")).expect("built");
    assert_eq!(built, b"another release");
}

#[test]
fn accepting_the_base_never_accepts_an_overlay_and_the_reverse() {
    let f = Fixture::new("separate");
    f.base_list();
    let me = f.game("me", b"edited");
    let recipe = f.recipe("overlay-separate", "b", &[("overlays", "me")]);
    let mods = [("me", me.as_path())];
    for sub in ["verify", "build"] {
        let why = f
            .run(sub, &recipe, &mods, &["--accept-base"])
            .expect_err("overlay");
        assert!(why.contains("--accept-overlay me"), "{sub}: {why}");
        let why = f
            .run(sub, &recipe, &mods, &["--accept-overlay", "me"])
            .expect_err("base");
        assert!(why.contains("--accept-base"), "{sub}: {why}");
        f.run(
            sub,
            &recipe,
            &mods,
            &["--accept-base", "--accept-overlay", "me"],
        )
        .expect(sub);
    }
}

#[test]
fn an_overlay_not_found_is_never_accepted() {
    let f = Fixture::new("not-found");
    let recipe = f.recipe("overlay-not-found", "", &[("overlays", "me")]);
    let empty = f.path("empty");
    std::fs::create_dir_all(&empty).expect("empty");
    for dir in [f.path("gone"), empty] {
        for sub in ["verify", "build"] {
            let accept = ["--accept-overlay", "me"];
            let result = f.run(sub, &recipe, &[("me", &dir)], &accept);
            assert!(result.is_err(), "{sub} {}", dir.display());
        }
    }
}

/// Add-ons and standalone games stay checked, whatever is accepted.
#[test]
fn add_ons_and_standalones_cannot_be_accepted() {
    for table in ["mods", "standalones"] {
        let f = Fixture::new(table);
        let other = f.game("other", b"edited");
        let recipe = f.recipe(&format!("overlay-{table}"), "", &[(table, "other")]);
        for sub in ["verify", "build"] {
            let accept = ["--accept-overlay", "other"];
            let result = f.run(sub, &recipe, &[("other", &other)], &accept);
            assert!(result.is_err(), "{table} {sub}");
        }
    }
}

/// The launcher's species preview finds files by name: an accepted overlay
/// may be missing some.
#[test]
fn the_preview_takes_an_accepted_overlay_with_missing_files() {
    let f = Fixture::new("preview");
    let me = f.game("me", b"edited");
    std::fs::remove_file(me.join("HUNTDAT/X.CAR")).expect("remove");
    // One file of it present, so the folder is the overlay's.
    let recipe = f.recipe("overlay-preview", "", &[("overlays", "me")]);
    let mut text = std::fs::read_to_string(&recipe).expect("recipe");
    text.push_str(&format!(
        "\"HUNTDAT/_RES.TXT\" = \"{}\"\n",
        sha256(RES.as_bytes())
    ));
    std::fs::write(&recipe, text).expect("recipe");
    let mods = [("me", me.as_path())];
    let why = f.run("preview", &recipe, &mods, &[]).expect_err("refused");
    assert!(why.contains("--accept-overlay me"), "{why}");
    f.run("preview", &recipe, &mods, &["--accept-overlay", "me"])
        .expect("preview");
}
