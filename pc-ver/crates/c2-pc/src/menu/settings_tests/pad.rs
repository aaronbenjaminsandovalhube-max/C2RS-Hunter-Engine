//! Controller and keyboard play.

use c2_core::dhc::filter::Kind;
use c2_core::dhc::prep::Stage;

use super::*;

// Face buttons as PC and Android pads label them (`c2_pad::Frame::pc_layout`).
const A: Button = Button::South;
const B: Button = Button::East;
const X: Button = Button::West;
const Y: Button = Button::North;

menu_test! {
    fn a_pad_moves_and_changes_the_options(root) {
        let mut r = Rig::signed_in(root);
        r.options(0);
        let (agres, sys) = (r.save().options.agres, r.save().options.sys);
        r.pad(Button::DPadRight);
        assert!(r.save().options.agres > agres, "D-pad right steps the focused slider");
        r.pad_times(Button::DPadDown, 3);
        r.pad(A);
        assert_ne!(r.save().options.sys, sys, "A flips the focused toggle");
        r.pad(B);
        assert_eq!(r.m.screen, Screen::Terminal, "B goes back");
    }
}

menu_test! {
    fn the_keyboard_moves_and_changes_the_options(root) {
        let mut r = Rig::signed_in(root);
        r.options(0);
        let (agres, sys) = (r.save().options.agres, r.save().options.sys);
        r.key(KeyCode::ArrowLeft);
        assert!(r.save().options.agres < agres);
        for _ in 0..3 {
            r.key(KeyCode::ArrowDown);
        }
        r.key(KeyCode::Enter);
        assert_ne!(r.save().options.sys, sys);
    }
}

menu_test! {
    fn a_pad_answers_the_tranquilizer_question(root) {
        let mut r = Rig::signed_in(root);
        r.m.pc.multi_ammo = 1;
        r.m.pc.half_tranq = 1;
        r.setup(Tab::Targets);
        r.pad(Button::Select);
        assert!(r.m.tranq_ask, "Select asks which tranquilizer");
        r.pad(Button::DPadRight);
        r.pad(A);
        assert!(!r.m.tranq_ask, "A answers");
        assert!(r.m.tranq());
        assert_eq!(r.m.pc.half_tranq, 0, "the focused answer was Full");
    }
}

menu_test! {
    fn a_pad_registers_a_hunter(root) {
        let mut r = Rig::new(root);
        r.hunter("Alpha");
        r.m.screen = Screen::Register;
        r.m.name.clear();
        r.m.picked = None;
        r.frame();
        r.pad(Button::DPadDown);
        r.pad(A);
        // The on-screen keyboard: its first key, then Start for OK.
        r.pad(A);
        r.pad(Button::Start);
        assert_eq!(r.m.screen, Screen::Waiver, "a new name asks the waiver");
        r.pad(A);
        let names: Vec<String> = r.m.players.iter().map(|p| p.player_name()).collect();
        assert_eq!(names, ["Alpha", "A"]);
    }
}

menu_test! {
    fn a_pad_deletes_a_hunter_after_asking(root) {
        let mut r = Rig::new(root);
        r.hunter("Alpha");
        r.m.screen = Screen::Register;
        r.m.name.clear();
        r.m.picked = None;
        r.frame();
        r.pad(X);
        assert_eq!(r.m.screen, Screen::Delete);
        // The safe answer is focused first.
        r.pad(A);
        assert_eq!((r.m.screen, r.m.players.len()), (Screen::Register, 1));
        r.pad(X);
        r.pad(Button::DPadLeft);
        r.pad(A);
        assert!(r.m.players.is_empty(), "A confirms the focused answer");
    }
}

menu_test! {
    fn the_log_off_prompt_starts_on_stay(root) {
        let mut r = Rig::signed_in(root);
        r.pad(B);
        assert_eq!(r.m.screen, Screen::Quit);
        r.pad(A);
        assert!(!r.m.quit, "A on the first frame stays");
        assert_eq!(r.m.screen, Screen::Terminal);
        r.pad(B);
        r.pad(Button::DPadLeft);
        assert!(r.shows("> [Y] LOG OFF"), "{:?}", r.text());
        r.pad(A);
        assert!(r.m.quit);
    }
}

menu_test! {
    fn a_pad_removes_trophies_only_from_the_confirmation(root) {
        let mut r = Rig::signed_in(root);
        r.m.me_mut().unwrap().bodies[0].ctype = 10;
        r.options(0);
        // The last row.
        r.pad_times(Button::DPadDown, 40);
        r.pad(A);
        r.pad(A);
        assert_eq!(r.save().bodies[0].ctype, 10, "the safe answer is focused");
        r.pad(A);
        r.pad(Button::DPadLeft);
        r.pad(A);
        assert_eq!(r.save().bodies[0].ctype, 0);
    }
}

menu_test! {
    fn a_pad_cannot_bind_a_key_in_the_original_options(root) {
        let mut r = Rig::signed_in(root);
        r.m.pc.dhc_terminal = 0;
        r.m.screen = Screen::Options;
        r.frame();
        let before = r.save().options.keys.forward;
        r.m.binding = Some(0);
        r.pad(A);
        assert_eq!(r.save().options.keys.forward, before);
        r.pad(B);
        assert_eq!(r.m.binding, None, "B cancels");
    }
}

menu_test! {
    fn the_controls_row_lists_the_controllers_buttons_and_rebinds_them(root) {
        let mut r = Rig::signed_in(root);
        r.options(2);
        // The Controls row is the first: A switches it to the controller.
        assert!(r.shows("Controls"), "{:?}", r.text());
        assert!(r.shows("Step left"), "the keys first");
        r.pad(A);
        assert_eq!(r.m.pc.pad_controls, 1);
        r.frame();
        assert!(r.shows("Draw / holster"), "{:?}", r.text());
        assert!(!r.shows("Step left"), "no keys on the controller's list");
        let keys = r.save().options.keys;
        // Select Fire (the second) and press Y for it.
        r.pad(Button::DPadDown);
        r.pad(Button::DPadDown);
        r.pad(A);
        assert!(r.m.binding.is_some());
        r.pad(Button::North);
        assert_eq!(r.m.binding, None);
        assert_eq!(
            r.m.pc.pad_map.action(Button::North),
            c2_pad::Action::Fire
        );
        assert_eq!(r.save().options.keys, keys);
    }
}

menu_test! {
    fn a_pad_reaches_the_field_guide_filters(root) {
        let mut r = Rig::signed_in(root);
        r.index();
        r.pad(Button::DPadUp);
        r.pad_times(Button::DPadRight, 2);
        r.pad(A);
        assert_ne!(r.term().index_filter().kind, Kind::All);
        // Down returns to the list.
        r.pad(Button::DPadDown);
        r.pad(Button::DPadDown);
        assert_eq!(r.term().index_row(), 1);
    }
}

menu_test! {
    fn the_field_guide_search_asks_for_the_soft_keyboard(root) {
        let mut r = Rig::signed_in(root);
        r.index();
        assert!(!r.m.wants_text());
        r.key(KeyCode::Slash);
        assert!(r.term().index_searching());
        assert!(r.m.wants_text());
    }
}

menu_test! {
    fn the_equipment_hints_name_the_buttons_the_pad_uses(root) {
        let mut r = Rig::signed_in(root);
        r.prep(Stage::Gear);
        r.pad(Button::DPadDown);
        assert!(r.shows("[X] TIME"), "{:?}", r.text());
        assert!(r.shows("[Y] OBSERVE"));
        r.m.pc.hints = 1;
        r.frame();
        // The time chip's hint, beside the tranquilizer's.
        assert!(r.shows("(X) (SELECT)"), "{:?}", r.text());
        let time = r.term().time;
        r.pad(X);
        assert_ne!(r.term().time, time, "X changes the time");
        r.pad(Y);
        assert!(r.term().observer, "Y observes");
    }
}

menu_test! {
    fn a_pad_types_the_field_guide_search(root) {
        let mut r = Rig::signed_in(root);
        r.index();
        r.pad(Button::DPadUp);
        r.pad(A);
        assert!(r.term().index_searching() && !r.m.wants_text());
        assert!(r.shows("SHIFT"), "the on-screen keyboard: {:?}", r.text());
        // A, then B across.
        r.pad(A);
        r.pad(Button::DPadRight);
        r.pad(A);
        assert_eq!(r.term().index_filter().query, "Ab");
        r.pad(X);
        assert_eq!(r.term().index_filter().query, "A");
        r.pad(Button::Start);
        assert!(!r.term().index_searching() && r.m.ui.keyboard.is_none());
        assert_eq!(r.term().index_filter().query, "A");
        // Cancel brings the text back.
        r.pad(A);
        r.pad(A);
        r.pad(B);
        assert!(!r.term().index_searching());
        assert_eq!(r.term().index_filter().query, "A");
        assert_eq!(r.term().screen, TScreen::Specimens);
    }
}

menu_test! {
    fn the_triggers_page_the_long_lists(root) {
        let mut r = Rig::signed_in(root);
        r.setup(Tab::Targets);
        r.pad(Button::R2);
        assert_eq!(r.term().focused(Tab::Targets), Some(17));
        r.pad(Button::L2);
        assert_eq!(r.term().focused(Tab::Targets), Some(0));
        r.index();
        r.pad(Button::R2);
        assert_eq!(r.term().index_row(), 19);
        r.options(1);
        r.pad(Button::R2);
        assert_eq!(r.m.ui.opt_focus, 7);
    }
}

menu_test! {
    fn the_options_are_saved_when_the_app_is_suspended(root) {
        let mut r = Rig::signed_in(root);
        r.options(0);
        for _ in 0..3 {
            r.pad(Button::DPadDown);
        }
        r.pad(A);
        // The first toggle after the sliders, and a PC setting.
        r.pad(Button::DPadDown);
        r.pad(A);
        let (reg, sys, blood) = (
            r.save().reg_number,
            r.save().options.sys,
            r.m.pc.blood,
        );
        let stored = || crate::save::load(Path::new("none"), reg).options.sys;
        assert_ne!(stored(), sys, "not saved yet");
        r.m.suspend();
        assert_eq!(stored(), sys);
        assert_eq!(PcSettings::load().blood, blood);
    }
}

menu_test! {
    fn a_key_row_s_name_starts_past_its_longest_label(root) {
        let mut r = Rig::signed_in(root);
        for pad in [0, 1] {
            r.m.pc.pad_controls = pad;
            for px in [12.0, 18.0] {
                let at = r.m.key_value_offset(px, 170.0);
                for i in 0..control_count(&r.m.pc) {
                    let w = r.m.text_width(px, control_label(&r.m.pc, i));
                    assert!(w + 8.0 <= at, "{} is {w} wide, the name starts at {at}", control_label(&r.m.pc, i));
                }
            }
        }
    }
}
