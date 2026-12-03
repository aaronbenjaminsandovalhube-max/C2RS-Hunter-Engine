//! Touch (and the mouse where it behaves the same).

use c2_core::dhc::prep::Stage;

use super::*;

menu_test! {
    fn a_tap_on_a_sliders_label_keeps_its_value(root) {
        let mut r = Rig::signed_in(root);
        r.options(0);
        let row = r.option_row("Aggressiveness");
        let before = r.save().options.agres;
        r.tap((row.0 + 10.0, row.1 + row.3 / 2.0));
        assert_eq!(r.save().options.agres, before, "a finger on the label");
        r.click((row.0 + 10.0, row.1 + row.3 / 2.0));
        assert_eq!(r.save().options.agres, before, "the mouse on the label");
        // The track still sets it, at the finger.
        r.tap((row.0 + row.2 - 12.0, row.1 + row.3 / 2.0));
        assert!(r.save().options.agres > 240);
    }
}

menu_test! {
    fn a_tap_after_picking_a_binding_binds_nothing(root) {
        let mut r = Rig::signed_in(root);
        r.options(2);
        let row = r.m.key_rows()[0].1;
        let before = r.save().options.keys;
        r.tap(middle(row));
        assert_eq!(r.m.binding, Some(0));
        r.tap(middle(row));
        r.tap((700.0, 300.0));
        assert_eq!(r.save().options.keys, before);
        assert!(r.shows("CANCEL"), "{:?}", r.text());
    }
}

menu_test! {
    fn a_finger_cannot_be_bound_in_the_original_options(root) {
        let mut r = Rig::signed_in(root);
        r.m.pc.dhc_terminal = 0;
        r.m.screen = Screen::Options;
        r.frame();
        let before = r.save().options.keys;
        r.m.binding = Some(0);
        r.tap((400.0, 300.0));
        assert_eq!(r.save().options.keys, before);
        assert_eq!(r.m.binding, None, "a touch cancels");
        // The mouse still binds its buttons there.
        r.m.binding = Some(6);
        r.click((400.0, 300.0));
        assert_eq!(r.save().options.keys.fire, crate::keys::VK_LBUTTON);
    }
}

menu_test! {
    fn a_press_acts_when_it_lifts(root) {
        let mut r = Rig::signed_in(root);
        let row = r.m.geom().main_row(0);
        r.finger(1, TouchPhase::Started, middle(row));
        r.frame();
        assert_eq!(r.term().screen, TScreen::Main, "nothing on touch-down");
        r.finger(1, TouchPhase::Ended, middle(row));
        r.frame();
        assert_eq!(r.term().screen, TScreen::Setup);
    }
}

menu_test! {
    fn a_press_that_slides_off_its_target_does_nothing(root) {
        let mut r = Rig::signed_in(root);
        let row = r.m.geom().main_row(0);
        r.drag(middle(row), (700.0, 500.0));
        assert_eq!(r.term().screen, TScreen::Main);
    }
}

menu_test! {
    fn a_drag_scrolls_the_hunt_setups_list(root) {
        let mut r = Rig::signed_in(root);
        r.setup(Tab::Targets);
        let list = r.m.geom().list();
        let x = list.0 + 60.0;
        r.drag((x, list.1 + 300.0), (x, list.1 + 20.0));
        let v = r.m.term.as_ref().unwrap();
        assert!(v.first[Tab::Targets.index()] >= 5, "{}", v.first[Tab::Targets.index()]);
        assert!(v.term.loadout().animals.is_empty(), "a drag picks nothing");
    }
}

menu_test! {
    fn a_drag_scrolls_the_field_guide_index_and_a_file(root) {
        let mut r = Rig::signed_in(root);
        r.index();
        let list = r.m.geom().index_list();
        let x = list.0 + 60.0;
        r.drag((x, list.1 + 400.0), (x, list.1 + 100.0));
        let tab = r.term().index_tab();
        assert!(r.m.term.as_ref().unwrap().index_first[tab.index()] >= 5);
        assert_eq!(r.term().screen, TScreen::Specimens, "a drag opens nothing");
        // An area's survey lists all 30 animals: more than the panel holds.
        r.m.term.as_mut().unwrap().term.act(Action::Tab(Tab::Area));
        r.frame();
        r.key(KeyCode::Enter);
        r.step(5.0);
        r.frame();
        assert_eq!(r.term().screen, TScreen::Specimen);
        let facts = r.m.geom().file_facts();
        let x = facts.0 + 60.0;
        r.drag((x, facts.1 + 400.0), (x, facts.1 + 60.0));
        assert!(r.m.term.as_ref().unwrap().file_scroll > 5);
        assert_eq!(r.term().files().len(), 1, "a drag opens no link");
    }
}

menu_test! {
    fn two_taps_do_not_remove_the_trophies(root) {
        let mut r = Rig::signed_in(root);
        r.m.me_mut().unwrap().bodies[0].ctype = 10;
        r.options(0);
        let row = r.option_row("clear");
        r.tap(middle(row));
        r.tap(middle(row));
        assert_eq!(r.save().bodies[0].ctype, 10);
        assert!(r.shows("KEEP"), "a confirmation is up: {:?}", r.text());
    }
}

menu_test! {
    fn the_options_tabs_hold_their_names(root) {
        let mut r = Rig::signed_in(root);
        r.options(2);
        let tab = r.m.geom().opt_tab(2);
        let w = r.m.text_width(14.0, "3 CONTROLS");
        assert!(r.shows("3 CONTROLS"));
        assert!(w <= tab.2 - 4.0, "{w} in {}", tab.2);
    }
}

menu_test! {
    fn a_loadout_row_is_removed_by_holding_it_not_by_a_tap(root) {
        let mut r = Rig::signed_in(root);
        r.prep(Stage::Dinos);
        r.key(KeyCode::Space);
        let picked = r.term().loadout().animals.clone();
        assert_eq!(picked.len(), 1);
        let row = r.m.loadout_remove_rect();
        r.tap(middle(row));
        assert_eq!(r.term().loadout().animals, picked, "a tap keeps it");
        r.finger(1, TouchPhase::Started, middle(row));
        for _ in 0..50 {
            r.frame();
        }
        r.finger(1, TouchPhase::Ended, middle(row));
        r.frame();
        assert!(r.term().loadout().animals.is_empty(), "holding removes it");
    }
}

menu_test! {
    fn a_finger_sets_a_slider_by_a_tap_or_a_drag_across(root) {
        let mut r = Rig::signed_in(root);
        r.options(0);
        let row = r.option_row("Aggressiveness");
        let (left, right) = (row.0 + row.2 - 120.0, row.0 + row.2 - 20.0);
        let y = row.1 + row.3 / 2.0;
        let before = r.save().options.agres;
        // A drag down from the track scrolls (here: nothing), not the value.
        r.drag((left, y), (left + 4.0, y + 80.0));
        assert_eq!(r.save().options.agres, before);
        r.drag((left, y), (right, y + 3.0));
        assert!(r.save().options.agres > 220);
        // The held slider is let go with the finger.
        assert!(r.m.drag.is_none());
    }
}

menu_test! {
    fn a_touch_screen_without_a_mouse_works_the_menus(root) {
        let mut r = Rig::signed_in(root);
        let row = r.m.geom().main_row(0);
        // A desktop's touch events move no cursor and click nothing.
        for phase in [TouchPhase::Started, TouchPhase::Ended] {
            r.input.touch(7, phase, middle(row));
            r.frame();
        }
        assert_eq!(r.term().screen, TScreen::Setup);
        // Down and up within one frame.
        let tab = r.m.geom().tab(2);
        r.input.touch(8, TouchPhase::Started, middle(tab));
        r.input.touch(8, TouchPhase::Ended, middle(tab));
        r.frame();
        assert_eq!(r.term().tab, Tab::Arms);
    }
}

menu_test! {
    fn a_scripted_click_still_acts(root) {
        let mut r = Rig::signed_in(root);
        let at = middle(r.m.geom().main_row(0));
        r.m.script(&r.gpu, &format!("{},{}", at.0, at.1)).unwrap();
        assert_eq!(r.term().screen, TScreen::Setup);
    }
}

menu_test! {
    fn the_system_keyboard_stays_off_ours(root) {
        let mut r = Rig::signed_in(root);
        r.m.screen = Screen::Register;
        r.frame();
        assert!(r.m.wants_text());
        r.pad(Button::North);
        assert!(!r.m.wants_text());
        // A finger on our keyboard types there, still without the system's.
        r.tap((170.0, 220.0));
        assert!(!r.m.wants_text(), "{:?}", r.m.name);
        assert_eq!(r.m.name.len(), 1);
    }
}

menu_test! {
    fn a_finger_on_the_name_field_opens_the_keyboard(root) {
        let mut r = Rig::signed_in(root);
        r.m.screen = Screen::Register;
        r.m.name.clear();
        r.m.picked = None;
        r.frame();
        let field = r.m.geom().id_field();
        r.click(middle(field));
        assert!(r.m.ui.keyboard.is_none(), "a mouse has a keyboard beside it");
        r.tap(middle(field));
        assert!(r.m.ui.keyboard.is_some());
    }
}

menu_test! {
    fn a_tap_skips_the_boot_log_and_picks_nothing(root) {
        let mut r = Rig::signed_in(root);
        r.m.term = Some(r.m.build_terminal(true));
        r.m.screen = Screen::Terminal;
        r.frame();
        assert_eq!(r.term().screen, TScreen::Boot);
        // The tap skips the log; lifting it picks nothing under it.
        r.tap(middle(r.m.geom().main_row(0)));
        assert_eq!(r.term().screen, TScreen::Main);
    }
}

menu_test! {
    fn the_trail_at_the_top_skips_stages_and_the_name_goes_home(root) {
        let mut r = Rig::signed_in(root);
        r.prep(Stage::Dinos);
        let stage = |r: &Rig| r.m.term.as_ref().unwrap().prep.stage;
        // Ahead to the equipment, then back to the map.
        r.tap(middle(r.m.trail_rect(Some(Stage::Gear))));
        assert_eq!(stage(&r), Stage::Gear);
        r.click(middle(r.m.trail_rect(Some(Stage::Map))));
        assert_eq!(stage(&r), Stage::Map);
        // The corporation's name leaves for the main menu from any stage.
        r.click(middle(r.m.trail_rect(None)));
        assert_eq!(r.term().screen, TScreen::Main);
    }
}

menu_test! {
    fn the_tranquilizer_question_dims_the_whole_window(root) {
        let mut r = Rig::signed_in(root);
        r.m.tranq_ask = true;
        r.m.screen_size = (1920, 1080);
        let mut out = Vec::new();
        r.m.draw_tranq_ask(&mut out);
        assert!(
            out.iter().any(|d| {
                d.size.is_some_and(|z| z[0] >= 1919.0 && z[1] >= 1079.0) && d.x <= 1.0 && d.y <= 1.0
            }),
            "a dim reaches both edges of a wide window"
        );
    }
}

menu_test! {
    fn the_dinosaur_sheet_scrolls_its_description_and_shows_sense_bars(root) {
        let mut r = Rig::signed_in(root);
        r.prep(Stage::Dinos);
        // A long description with the hunt menu's own meters in it.
        let mut text: Vec<String> = (1..=40).map(|i| format!("Field note {i}.")).collect();
        text.extend(["Sight: ===^", "Scent: ={^^", "Hearing: ==={"].map(String::from));
        let k = {
            let v = r.m.term.as_ref().unwrap();
            v.map[1][v.prep.highlight(&v.term, Stage::Dinos)]
        };
        r.m.columns[1].texts[k] = text.clone();
        r.m.columns[1].texts_us[k] = text;
        r.frame();
        r.snapshot("sheet-top");
        assert!(r.shows("SENSES") && r.shows("SIGHT") && r.shows("HEARING"));
        assert!(r.shows("Field note 1."));
        assert!(!r.shows("Sight: ==="), "the menu's own meters are dropped");
        let info = r.m.info_rect();
        // The wheel over the panel scrolls the description, not the carousel.
        let at = {
            let v = r.m.term.as_ref().unwrap();
            v.prep.highlight(&v.term, Stage::Dinos)
        };
        r.input.cursor = Some(middle(info));
        r.input.scroll = -1.0;
        r.frame();
        let v = r.m.term.as_ref().unwrap();
        assert!(v.info_scroll > 0, "the description scrolled");
        assert_eq!(v.prep.highlight(&v.term, Stage::Dinos), at, "the carousel stayed");
        assert!(!r.shows("Field note 1."));
        // Elsewhere the wheel browses, and a new animal starts at the top.
        r.input.cursor = Some((10.0, 300.0));
        r.input.scroll = -1.0;
        r.frame();
        r.frame();
        let v = r.m.term.as_ref().unwrap();
        assert_ne!(v.prep.highlight(&v.term, Stage::Dinos), at);
        assert_eq!(v.info_scroll, 0);
        r.snapshot("sheet");
    }
}
