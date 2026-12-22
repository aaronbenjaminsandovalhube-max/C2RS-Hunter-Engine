//! The APK paths on the Settings "Game source folders" page.
use super::*;
use crate::source_text as text;
use crate::sources::Title;

fn settings_page(w: &mut Window) {
    w.app.cfg.sources.setup_done = true;
    w.app.open_source_folders();
    w.settle();
}

fn saved(title: Title) -> Option<PathBuf> {
    let w = Window::start();
    w.app.cfg.sources.path(title).map(Path::to_path_buf)
}

#[test]
fn a_chosen_apk_is_saved_and_nothing_is_made() {
    isolated(
        "settings_apk::a_chosen_apk_is_saved_and_nothing_is_made",
        |scratch| {
            let apk = scratch.join("game.apk");
            std::fs::write(&apk, b"apk").unwrap();
            for title in [Title::DhcApk, Title::IceAgeApk] {
                let mut w = Window::past_notices(scratch);
                settings_page(&mut w);
                w.app.source_picked(Some(title), apk.clone());
                w.settle();
                assert_eq!(saved(title), Some(apk.clone()));
                assert_eq!(w.app.cfg.sources.paths[&title].size, Some(3));
                assert!(w.shows(text::SAVED), "{:?}", w.drawn);
                assert!(w.app.job.current().is_none(), "nothing is built");
                assert!(w.app.cfg.remembered.is_empty(), "no instance");
                assert!(!crate::config::data_dir().join("apk-base").exists());
            }
        },
    );
}

#[test]
fn clearing_a_tile_forgets_the_saved_path() {
    isolated(
        "settings_apk::clearing_a_tile_forgets_the_saved_path",
        |scratch| {
            let apk = scratch.join("game.apk");
            std::fs::write(&apk, b"apk").unwrap();
            let mut w = Window::past_notices(scratch);
            w.app.cfg.sources.remember(Title::DhcApk, &apk);
            w.app.save();
            settings_page(&mut w);
            w.click(text::TILE_CLEAR);
            assert_eq!(w.app.cfg.sources.path(Title::DhcApk), None);
            assert_eq!(saved(Title::DhcApk), None);
            assert!(!w.shows(text::SAVED));
            assert!(apk.is_file());
        },
    );
}

#[test]
fn a_saved_apk_that_is_gone_is_reported() {
    isolated(
        "settings_apk::a_saved_apk_that_is_gone_is_reported",
        |scratch| {
            let apk = scratch.join("gone.apk");
            let mut w = Window::past_notices(scratch);
            w.app.cfg.sources.remember(Title::IceAgeApk, &apk);
            settings_page(&mut w);
            assert!(w.shows(&apk.display().to_string()), "{:?}", w.drawn);
            assert!(w.shows(text::SAVED_FILE_GONE), "{:?}", w.drawn);
        },
    );
}
