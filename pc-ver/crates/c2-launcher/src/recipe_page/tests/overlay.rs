//! Pinned overlays that differ: "Use this folder anyway".
use std::collections::BTreeMap;
use std::path::Path;

use super::*;

const RES: &str = "weapons {\n}\n.\n";

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "c2rs-recipe-overlay-accept-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        Self(dir)
    }

    /// A game folder whose `X.CAR` holds `data`.
    fn game(&self, name: &str, data: &[u8]) -> PathBuf {
        let h = self.0.join(name).join("HUNTDAT");
        std::fs::create_dir_all(&h).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(h.join("_RES.TXT"), RES).unwrap_or_else(|e| panic!("{e}"));
        std::fs::write(h.join("X.CAR"), data).unwrap_or_else(|e| panic!("{e}"));
        self.0.join(name)
    }

    /// A recipe with one entry `me` in `table`, pinning `X.CAR` as `pinned`.
    fn recipe(&self, table: &str) -> PathBuf {
        let text = format!(
            "[recipe]\nid = \"t\"\n\n[[{table}]]\nid = \"me\"\n\n[{table}.files]\n\
             \"HUNTDAT/X.CAR\" = \"{}\"\n\"HUNTDAT/_RES.TXT\" = \"{}\"\n",
            recipe::sha256(b"pinned"),
            recipe::sha256(RES.as_bytes())
        );
        let path = self.0.join("t.toml");
        std::fs::write(&path, text).unwrap_or_else(|e| panic!("{e}"));
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The page of the recipe at `path` with `folder` remembered for `me` and
/// `accepted` the folder accepted before, as the launcher opens it.
fn open(path: &Path, folder: &Path, accepted: Option<&Path>, downloads: Option<&Path>) -> Page {
    let used = RecipeUse {
        path: path.to_path_buf(),
        folders: [("me".to_string(), folder.to_path_buf())].into(),
        ..Default::default()
    };
    // The recipe names no base, so any game folder does.
    let game = path.with_file_name("game");
    std::fs::create_dir_all(game.join("HUNTDAT")).unwrap_or_else(|e| panic!("{e}"));
    let game = vec![game];
    let mut p = Page::open(path, Some(&used), game, Vec::new()).unwrap_or_else(|e| panic!("{e}"));
    p.set_accepted_overlays(
        accepted
            .map(|a| ("me".to_string(), a.to_path_buf()))
            .into_iter()
            .collect(),
    );
    p.scan(downloads.map(Path::to_path_buf).into_iter().collect());
    settle(&mut p);
    p
}

fn chosen(folder: &Path) -> BTreeMap<String, PathBuf> {
    [("me".to_string(), folder.to_path_buf())].into()
}

#[test]
fn a_differing_overlay_lists_its_files_and_waits_for_the_player() {
    let s = Scratch::new("waits");
    let (me, recipe) = (s.game("me", b"edited"), s.recipe("overlays"));
    let mut p = open(&recipe, &me, None, None);
    assert!(!p.ready() && !p.rows[0].accept);
    let d = p.rows[0].differs.clone().unwrap_or_default();
    assert_eq!(d.mismatched, ["HUNTDAT/X.CAR"]);
    assert!(d.missing.is_empty());
    assert_eq!(p.missing().len(), 1);
    assert!(p.accepted_overlays().is_empty());
    p.rows[0].accept = true;
    assert!(p.ready());
    assert!(p.missing().is_empty());
    assert_eq!(p.accepted_overlays(), chosen(&me));
    // Accepting an overlay accepts no base.
    assert!(!p.accept_base);
    assert_eq!(p.base_accepted_game(), None);
}

#[test]
fn an_accepted_overlay_is_remembered_for_its_folder_only() {
    let s = Scratch::new("remembered");
    let recipe = s.recipe("overlays");
    let (me, other) = (s.game("me", b"edited"), s.game("other", b"edited too"));
    let again = open(&recipe, &me, Some(&me), None);
    assert!(again.ready(), "accepted before: not asked again");
    assert_eq!(again.accepted_overlays(), chosen(&me));
    let mut moved = open(&recipe, &other, Some(&me), None);
    assert!(!moved.ready() && !moved.rows[0].accept);
    // Back on the accepted folder: ticked again.
    moved.check_row(0, me.clone());
    assert!(!moved.ready(), "not before it is checked");
    settle(&mut moved);
    assert!(moved.ready());
}

#[test]
fn a_matching_folder_clears_the_acceptance() {
    let s = Scratch::new("matching");
    let (me, recipe) = (s.game("me", b"pinned"), s.recipe("overlays"));
    let p = open(&recipe, &me, Some(&me), None);
    assert!(p.ready());
    assert!(p.rows[0].differs.is_none());
    assert!(p.accepted_overlays().is_empty());
}

/// A matching copy in a search folder replaces a differing folder, but not
/// one the player chose to use.
#[test]
fn a_search_does_not_replace_an_accepted_overlay() {
    let s = Scratch::new("search");
    let recipe = s.recipe("overlays");
    let me = s.game("mine", b"edited");
    let release = s.game("downloads/me", b"pinned");
    let downloads = s.0.join("downloads");
    let mut kept = open(&recipe, &me, Some(&me), Some(&downloads));
    assert_eq!(kept.rows[0].folder.as_ref(), Some(&me));
    kept.scan(vec![downloads.clone()]);
    settle(&mut kept);
    assert_eq!(kept.rows[0].folder.as_ref(), Some(&me));
    assert!(kept.ready());
    let plain = open(&recipe, &me, None, Some(&downloads));
    assert_eq!(plain.rows[0].folder.as_ref(), Some(&release));
    assert!(plain.ready());
    // The accepted folder gone: a search may find the overlay again.
    let gone = s.0.join("gone");
    let mut lost = open(&recipe, &gone, Some(&gone), None);
    lost.scan(vec![downloads]);
    settle(&mut lost);
    assert_eq!(lost.rows[0].folder.as_ref(), Some(&release));
    assert!(lost.accepted_overlays().is_empty());
}

#[test]
fn a_folder_not_found_or_without_a_game_is_never_accepted() {
    let s = Scratch::new("never");
    let recipe = s.recipe("overlays");
    let empty = s.0.join("empty");
    std::fs::create_dir_all(&empty).unwrap_or_else(|e| panic!("{e}"));
    for dir in [s.0.join("gone"), empty] {
        let mut p = open(&recipe, &dir, Some(&dir), None);
        p.rows[0].accept = true;
        assert!(p.rows[0].differs.is_none(), "{}", dir.display());
        assert!(!p.ready() && p.accepted_overlays().is_empty());
    }
}

#[test]
fn add_ons_and_standalones_cannot_be_accepted() {
    for table in ["mods", "standalones"] {
        let s = Scratch::new(table);
        let (me, recipe) = (s.game("me", b"edited"), s.recipe(table));
        let mut p = open(&recipe, &me, Some(&me), None);
        assert!(!p.rows[0].accept, "{table}");
        p.rows[0].accept = true;
        assert!(p.rows[0].differs.is_none(), "{table}");
        assert!(!p.ready() && p.accepted_overlays().is_empty(), "{table}");
    }
}

#[test]
fn the_page_draws_the_choice() {
    let s = Scratch::new("draws");
    let (me, recipe) = (s.game("me", b"edited"), s.recipe("overlays"));
    let mut p = open(&recipe, &me, None, None);
    let mut handle = crate::jobs::Handle::default();
    let ctx = eframe::egui::Context::default();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        eframe::egui::CentralPanel::default().show(ui, |ui| {
            p.ui(ui, &[], false, true, &mut handle);
        });
    });
    output.textures_delta.clear();
    assert!(!p.rows[0].accept, "drawing it chooses nothing");
}
