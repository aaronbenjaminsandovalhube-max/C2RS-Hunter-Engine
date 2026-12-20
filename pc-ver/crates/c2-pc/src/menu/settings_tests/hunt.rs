//! The options opened over a hunt (`Menu::open_settings`): they end by
//! telling the hunt, never write the hunter's save, and leave out the rows
//! that set what a hunt is made of.

use super::*;

/// Every tab's rows in the terminal's look, or both panels' on the board.
fn rows(r: &mut Rig, terminal: bool) -> Vec<&'static str> {
    let name = |o: Opt| match o {
        Opt::Slider(n, _) | Opt::Toggle(n, _, _) | Opt::PcSlider(n, _) | Opt::PcToggle(n, _) => n,
        Opt::ClearTrophies => "clear",
        Opt::GetFromPc => "get from pc",
        Opt::Benchmark(crate::benchmark::Pass::Fast) => "benchmark fast",
        Opt::Benchmark(crate::benchmark::Pass::Full) => "benchmark full",
        Opt::Header(n) => n,
    };
    let mut out = Vec::new();
    for tab in 0..if terminal { 4 } else { 1 } {
        r.m.term_opt_tab = tab;
        r.frame();
        out.extend(r.m.option_rows().into_iter().map(|(o, _)| name(o)));
    }
    out
}

/// What the hunt's settings do not offer.
const LEFT_OUT: [&str; 14] = [
    "Aggressiveness",
    "Density",
    "All dinos huntable",
    "Total number of secret dinos on map",
    "Dynamic time",
    "Pitch black night",
    "Multi ammo",
    "Advanced observer mode",
    "Bounded fleeing",
    HARDCORE_SURVIVAL,
    DHC_TERMINAL,
    ADVANCED_DHC_UI,
    "clear",
    "Remember last hunt",
];

/// Leaving ends them without a trace on disk, and the rows that decide a
/// hunt's makeup are not there; the rest are, and change the hunter's
/// options and the PC settings in place.
fn leaves_without_saving(root: &Path, terminal: bool) {
    let mut r = Rig::over_hunt(root, terminal);
    assert!(!r.m.settings_done());
    let shown = rows(&mut r, terminal);
    for gone in LEFT_OUT.into_iter().chain(["Classic texture filter"]) {
        assert!(!shown.contains(&gone), "{gone} is offered in a hunt");
    }
    for kept in [
        "Measurement",
        "Blood",
        "Render distance",
        "Foliage distance",
    ] {
        assert!(shown.contains(&kept), "{kept} is not offered: {shown:?}");
    }
    r.m.term_opt_tab = 0;
    r.frame();
    // A change lands in the settings' copy of the save at once.
    let before = (r.save().options.sys, r.m.pc.blood);
    let row = r.option_row("Measurement");
    r.click(middle(row));
    let row = r.option_row("Blood");
    r.click(middle(row));
    assert_ne!(r.save().options.sys, before.0);
    assert_ne!(r.m.pc.blood, before.1);
    // The crosshair dot is live there too (scrolled to on the board).
    let dot = r.m.pc.crosshair_dot;
    r.scroll_to("Crosshair dot");
    let row = r.option_row("Crosshair dot");
    r.click(middle(row));
    assert_eq!(r.m.pc.crosshair_dot, 1 - dot);
    // Both looks draw it.
    r.snapshot(if terminal {
        "hunt-settings-terminal"
    } else {
        "hunt-settings-board"
    });
    // Escape leaves: done, nothing written for the hunter.
    assert!(!r.m.settings_done());
    r.key(KeyCode::Escape);
    assert!(r.m.settings_done());
    assert!(
        crate::save::players(&game(root)).is_empty(),
        "the save is the hunt's to write"
    );
    assert_eq!(crate::save::load(&game(root), 0).options.sys, 0);
    // Done once left: the changes stay in what the hunt reads back.
    assert_eq!(r.m.settings_save().unwrap().options.sys, 1 - before.0);
    assert_ne!(r.m.settings_pc().blood, before.1);
}

menu_test! {
    fn the_terminals_settings_over_a_hunt_end_without_saving(root) {
        leaves_without_saving(root, true);
    }
}

menu_test! {
    fn the_boards_settings_over_a_hunt_end_without_saving(root) {
        leaves_without_saving(root, false);
    }
}

menu_test! {
    fn the_back_button_and_a_pad_b_end_them_too(root) {
        // The terminal's Back, tapped.
        let mut r = Rig::over_hunt(root, true);
        let back = r.m.back_rect();
        r.tap(middle(back));
        assert!(r.m.settings_done());
        // The pad's B is Escape there.
        let mut r = Rig::over_hunt(root, true);
        r.pad(Button::East);
        assert!(r.m.settings_done());
        assert!(crate::save::players(&game(root)).is_empty());
    }
}

menu_test! {
    fn the_main_menus_options_still_save_and_go_home(root) {
        let mut r = Rig::signed_in(root);
        r.options(0);
        r.key(KeyCode::Escape);
        assert!(!r.m.settings_done(), "not the hunt's settings");
        assert!(r.term().screen == TScreen::Main);
    }
}
