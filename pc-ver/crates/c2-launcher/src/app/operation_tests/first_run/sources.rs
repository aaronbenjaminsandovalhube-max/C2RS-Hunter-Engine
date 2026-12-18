//! The first-run source screens, the repair prompt and the what's-new
//! pop-up, driven through the whole window on synthetic folders.
use super::*;
use crate::app::sources::WHATS_NEW;
use crate::sources::Title;

/// A launcher settings file made before the window starts: an existing user.
fn existing_user() {
    let data = crate::config::data_dir();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("launcher.toml"), "").unwrap();
}

/// The instance file `name` makes in the recipes folder, removed after.
fn made(name: &str) -> Made {
    Made(crate::config::recipes_dir().join(format!("{}.toml", crate::instances::id_from(name))))
}

#[test]
fn a_new_player_sees_the_welcome_page_and_never_the_whats_new_popup() {
    isolated(
        "sources::a_new_player_sees_the_welcome_page_and_never_the_whats_new_popup",
        |_| {
            let mut w = Window::start();
            w.settle();
            assert!(w.shows("Welcome"), "{:?}", w.drawn);
            for t in Title::ALL {
                assert!(w.shows(t.label()), "{}", t.label());
            }
            assert!(w.shows("stand-alone mods that have their own executable"));
            assert!(!w.shows("ton of updates"));
            assert!(w.app.cfg.notices_seen.contains(WHATS_NEW));
            // Skipping leaves the home screen and is kept.
            w.click("Skip for now");
            assert!(w.app.ui.sources.stage.is_none() && w.app.cfg.sources.setup_done);
            assert!(!w.shows("Welcome"));
        },
    );
}

#[test]
fn an_existing_user_skips_the_welcome_page_and_sees_the_popup_once() {
    isolated(
        "sources::an_existing_user_skips_the_welcome_page_and_sees_the_popup_once",
        |s| {
            existing_user();
            let mut w = Window::past_notices(s);
            w.app.ui.sources = Default::default();
            w.settle();
            assert!(!w.shows("Welcome"));
            assert!(w.shows("ton of updates"), "{:?}", w.drawn);
            w.click("Not now");
            assert!(w.app.cfg.notices_seen.contains(WHATS_NEW));
            w.settle();
            assert!(!w.shows("ton of updates"), "shown once");
            let (back, _) = Config::load();
            assert!(
                back.notices_seen.contains(WHATS_NEW),
                "kept in launcher.toml"
            );
        },
    );
}

#[test]
fn the_popup_opens_the_changelog() {
    isolated("sources::the_popup_opens_the_changelog", |s| {
        existing_user();
        let mut w = Window::past_notices(s);
        w.settle();
        w.click("Check out what's new");
        assert!(w.shows("Unreleased") || w.shows("##"), "{:?}", w.drawn);
        w.click("Close");
        assert!(w.app.cfg.notices_seen.contains(WHATS_NEW));
    });
}

#[test]
fn tiles_lead_to_a_confirm_page_and_only_yes_games_get_instances() {
    isolated(
        "sources::tiles_lead_to_a_confirm_page_and_only_yes_games_get_instances",
        |s| {
            let name = format!("first-run-src-{}", std::process::id());
            let game = s.join(&name);
            std::fs::create_dir_all(game.join("HUNTDAT")).unwrap();
            std::fs::write(game.join("HUNTDAT/_RES.TXT"), "x").unwrap();
            let instance = made(&name);
            let mut w = Window::start();
            w.settle();
            w.app.ui.sources.tiles.insert(Title::C2Pc, game.clone());
            // The same folder on a second tile is accepted once.
            w.app.ui.sources.tiles.insert(Title::IceAgePc, game.clone());
            w.settle();
            w.click("Continue");
            assert!(w.shows("Found games"), "{:?}", w.drawn);
            assert_eq!(w.app.ui.sources.confirm.as_ref().unwrap().bases.len(), 1);
            // Off: nothing is made.
            w.click("Yes");
            assert!(w.shows("No") && w.shows("Nothing to create"));
            w.click("No");
            assert!(w.shows("Create 1 instance"));
            w.click("Create 1 instance");
            assert!(w.app.ui.sources.stage.is_none());
            assert!(instance.0.is_file(), "{}", instance.0.display());
            let used = w
                .app
                .cfg
                .remembered
                .iter()
                .find(|u| u.path == instance.0)
                .unwrap();
            assert_eq!(used.game.as_deref(), Some(game.as_path()));
            assert_eq!(w.app.cfg.sources.path(Title::C2Pc), Some(game.as_path()));
            assert!(w.app.cfg.sources.setup_done);
        },
    );
}

#[test]
fn a_missing_remembered_folder_asks_before_anything_is_cleared() {
    isolated(
        "sources::a_missing_remembered_folder_asks_before_anything_is_cleared",
        |s| {
            existing_user();
            let mut w = Window::past_notices(s);
            w.app.cfg.notices_seen.insert(WHATS_NEW.into());
            w.app.cfg.sources.remember(Title::C2Pc, &s.join("gone"));
            w.app.ui.sources.repair = w.app.cfg.sources.problems().into();
            w.settle();
            assert!(
                w.shows("Choose a new path") && w.shows("not there any more"),
                "{:?}",
                w.drawn
            );
            assert!(
                w.app.cfg.sources.path(Title::C2Pc).is_some(),
                "still remembered"
            );
            w.click("Ask me later");
            assert!(w.app.cfg.sources.path(Title::C2Pc).is_some());
            w.app.ui.sources.repair = w.app.cfg.sources.problems().into();
            w.settle();
            w.click("Remove");
            assert!(w.app.cfg.sources.path(Title::C2Pc).is_none());
        },
    );
}
