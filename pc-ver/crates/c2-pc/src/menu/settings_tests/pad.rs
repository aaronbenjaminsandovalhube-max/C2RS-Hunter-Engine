//! Controller and keyboard play.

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
    fn a_pad_player_sees_the_pad_layout_on_the_controls_tab(root) {
        let mut r = Rig::signed_in(root);
        r.options(2);
        r.pad(Button::DPadDown);
        assert!(r.shows("RIGHT TRIGGER"), "{:?}", r.text());
        assert!(!r.shows("Step left"), "no key list for a pad");
        let keys = r.save().options.keys;
        r.pad(A);
        r.pad(A);
        assert_eq!(r.m.binding, None);
        assert_eq!(r.save().options.keys, keys);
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
