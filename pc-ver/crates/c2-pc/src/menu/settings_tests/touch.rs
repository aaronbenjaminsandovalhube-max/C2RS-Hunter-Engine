//! Touch (and the mouse where it behaves the same).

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
