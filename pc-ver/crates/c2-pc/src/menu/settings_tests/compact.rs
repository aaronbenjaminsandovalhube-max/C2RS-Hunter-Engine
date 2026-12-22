//! The compact sizes ("DHC OS large menu text"; Android's small screens).

use c2_core::dhc::prep::Stage;

use super::*;

/// A new hunter's menu in the compact sizes.
fn compact(root: &Path) -> Rig {
    let mut r = Rig::signed_in(root);
    r.m.pc.dhc_large_menu = 1;
    r.frame();
    assert!(r.m.geom().compact);
    r
}

/// Every target is at least a row tall and none covers another.
fn finger_sized(screen: &str, rects: &[Rect]) {
    for (i, a) in rects.iter().enumerate() {
        assert!(a.2 >= 56.0 && a.3 >= 56.0, "{screen}: {a:?} is too small");
        for b in &rects[i + 1..] {
            let apart =
                a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1;
            assert!(apart, "{screen}: {a:?} and {b:?} overlap");
        }
    }
}

/// No text on screen is smaller than the compact size.
fn large_text(screen: &str, r: &mut Rig) {
    let smallest =
        r.m.compose()
            .iter()
            .filter(|s| r.m.hud.glyph_char(s).is_some())
            .filter_map(|s| s.size.map(|s| s[1]))
            .fold(f32::MAX, f32::min);
    assert!(smallest >= 17.9, "{screen}: text {smallest} tall");
}

fn check(screen: &str, r: &mut Rig, rects: Vec<Rect>) {
    assert!(!rects.is_empty(), "{screen}");
    finger_sized(screen, &rects);
    large_text(screen, r);
    r.snapshot(screen);
}

fn hits(r: &Rig) -> Vec<Rect> {
    r.m.terminal_hits().into_iter().map(|h| h.0).collect()
}

menu_test! {
    fn every_compact_screen_has_finger_sized_targets_and_large_text(root) {
        let mut r = compact(root);
        let rects = hits(&r);
        check("main", &mut r, rects);
        for tab in Tab::ALL {
            r.setup(tab);
            let rects = hits(&r);
            check(&format!("setup-{}", tab.index()), &mut r, rects);
        }
        r.index();
        let rects = hits(&r);
        check("index", &mut r, rects);
        // A weapon's file and an area's, with its links.
        for (name, tab) in [("file-animal", Tab::Targets), ("file-area", Tab::Area)] {
            r.index();
            r.m.term.as_mut().unwrap().term.act(Action::Tab(tab));
            r.frame();
            r.key(KeyCode::Enter);
            r.step(5.0);
            r.frame();
            let rects = hits(&r);
            check(name, &mut r, rects);
        }
        for tab in 0..5 {
            r.options(tab);
            let mut rects: Vec<Rect> = r.m.option_rows().into_iter().map(|o| o.1).collect();
            rects.extend(r.m.key_rows().into_iter().map(|k| k.1));
            rects.push(r.m.back_rect());
            rects.extend((0..5).map(|i| r.m.geom().opt_tab(i)));
            check(&format!("options-{tab}"), &mut r, rects);
        }
        r.options(3);
        // The mouse rows and the Controls row come first: scroll to the keys.
        r.m.ui.opt_first = 8;
        r.frame();
        r.tap(middle(r.m.key_rows()[3].1));
        assert!(r.m.binding.is_some());
        r.snapshot("binding");
        r.key(KeyCode::Escape);
        r.options(3);
        r.pad(Button::DPadDown);
        r.snapshot("options-pad");
        r.key(KeyCode::ArrowDown);
        r.m.me_mut().unwrap().bodies[0].ctype = 10;
        r.options(2);
        r.options(1);
        for _ in 0..30 {
            r.key(KeyCode::ArrowDown);
        }
        r.snapshot("options-game-end");
        r.key(KeyCode::Enter);
        let g = r.m.geom();
        check("trophies", &mut r, vec![g.yes(), g.no()]);
        r.key(KeyCode::Escape);
        r.setup(Tab::Targets);
        r.m.pc.multi_ammo = 1;
        r.tap(middle(g.tranq()));
        assert!(r.m.tranq_ask);
        let rects = r.m.term_tranq_rects().1.to_vec();
        check("tranq", &mut r, rects);
        r.key(KeyCode::Escape);
        r.m.screen = Screen::Quit;
        r.frame();
        check("quit", &mut r, vec![g.yes(), g.no(), g.back()]);
        r.m.screen = Screen::Waiver;
        r.frame();
        check("waiver", &mut r, vec![g.yes(), g.no(), g.back()]);
        r.m.screen = Screen::Register;
        r.m.picked = Some(0);
        r.frame();
        let mut rects: Vec<Rect> = vec![g.record_row(0), g.login(), g.delete(), g.back()];
        check("records", &mut r, rects.clone());
        r.m.screen = Screen::Delete;
        r.frame();
        rects = vec![g.yes(), g.no(), g.back()];
        check("delete", &mut r, rects);
        r.m.screen = Screen::Register;
        r.m.picked = None;
        r.m.name.clear();
        r.pad(Button::North);
        r.snapshot("keyboard");
        r.key(KeyCode::Escape);
        // The Advanced UI keeps its sizes; its Back button grows.
        for (name, stage) in [("prep-map", Stage::Map), ("prep-gear", Stage::Gear)] {
            r.prep(stage);
            let back = r.m.back_rect();
            finger_sized(name, &[back]);
            r.snapshot(name);
            r.tap(middle(back));
            let v = r.m.term.as_ref().unwrap();
            let left = v.term.screen != TScreen::Setup || v.prep.stage != stage;
            assert!(left, "{name}: Back goes back");
        }
    }
}

menu_test! {
    fn the_normal_sizes_are_unchanged_by_default(root) {
        let mut r = Rig::signed_in(root);
        assert!(!r.m.geom().compact);
        r.snapshot("normal-main");
        r.setup(Tab::Targets);
        r.snapshot("normal-setup");
        r.index();
        r.snapshot("normal-index");
        for tab in 0..4 {
            r.options(tab);
            r.snapshot(&format!("normal-options-{tab}"));
        }
        r.options(2);
        r.pad(Button::DPadDown);
        r.snapshot("normal-options-pad");
        r.m.screen = Screen::Register;
        r.m.picked = None;
        r.m.name.clear();
        r.pad(Button::DPadDown);
        r.snapshot("normal-records");
        r.pad(Button::North);
        r.snapshot("normal-keyboard");
        // The original screens ignore the option.
        r.m.pc.dhc_large_menu = 1;
        r.m.pc.dhc_terminal = 0;
        r.m.screen = Screen::Options;
        r.frame();
        assert!(!r.m.geom().compact);
    }
}

menu_test! {
    fn the_pad_and_a_drag_scroll_the_compact_options_to_every_row(root) {
        let mut r = compact(root);
        r.options(2);
        let first = r.m.option_rows()[0].0;
        for _ in 0..40 {
            r.pad(Button::DPadDown);
        }
        let targets = r.m.term_option_targets();
        assert_eq!(r.m.ui.opt_focus, targets.len() - 1);
        assert!(targets.last().unwrap().1.is_some(), "the focused row shows");
        assert!(targets[0].1.is_none(), "the first has scrolled away");
        for _ in 0..40 {
            r.pad(Button::DPadUp);
        }
        assert_eq!(format!("{:?}", r.m.option_rows()[0].0), format!("{first:?}"));
        // A drag up the rows scrolls on, and changes nothing.
        let (pc, save) = (r.m.pc, r.save().clone());
        let list = r.m.geom().opt_wide();
        let x = list.0 + 40.0;
        r.drag((x, list.1 + 400.0), (x, list.1 + 40.0));
        assert!(r.m.ui.opt_first >= 5, "{}", r.m.ui.opt_first);
        assert!(r.m.pc == pc && *r.save() == save);
    }
}

menu_test! {
    fn the_compact_hunter_list_scrolls_to_every_record(root) {
        let mut r = compact(root);
        for i in 0..9 {
            r.hunter(&format!("Hunter {i}"));
        }
        r.m.screen = Screen::Register;
        r.m.picked = None;
        r.m.name.clear();
        r.frame();
        let list = r.m.geom().records();
        let x = list.0 + 60.0;
        r.drag((x, list.1 + 440.0), (x, list.1 + 40.0));
        assert_eq!(r.m.ui.records_first, 2);
        assert_eq!(r.m.picked, None, "a drag picks nothing");
        // The pad's focus stays in view.
        for _ in 0..12 {
            r.pad(Button::DPadUp);
        }
        assert_eq!((r.m.picked, r.m.ui.records_first), (Some(0), 0));
    }
}

menu_test! {
    fn turning_large_text_on_keeps_the_options_tab_and_row(root) {
        let mut r = Rig::signed_in(root);
        r.options(3);
        // "DHC OS large menu text": the two benchmark rows now end the tab
        // after it, as the Video tab is full.
        for _ in 0..12 {
            r.key(KeyCode::ArrowDown);
        }
        for _ in 0..2 {
            r.key(KeyCode::ArrowUp);
        }
        let focus = r.m.ui.opt_focus;
        r.key(KeyCode::Enter);
        r.frame();
        assert_eq!(r.m.pc.dhc_large_menu, 1);
        assert!(r.m.geom().compact);
        assert_eq!((r.m.term_opt_tab, r.m.ui.opt_focus), (4, focus));
        r.key(KeyCode::Enter);
        r.frame();
        assert_eq!((r.m.term_opt_tab, r.m.ui.opt_focus), (3, focus));
    }
}

menu_test! {
    fn the_mouse_holding_a_compact_slider_scrolls_nothing(root) {
        let mut r = compact(root);
        r.options(0);
        let row = r.option_row("Aggressiveness");
        let at = (row.0 + row.2 - 200.0, row.1 + 20.0);
        r.input.cursor = Some(at);
        (r.input.clicked, r.input.mouse_down) = (true, true);
        r.frame();
        for dy in [40.0, 120.0, 200.0] {
            r.input.cursor = Some((at.0 + 60.0, at.1 + dy));
            r.frame();
        }
        r.input.mouse_down = false;
        r.frame();
        assert_eq!(r.m.ui.opt_first, 0);
        assert!(r.m.drag.is_none());
    }
}

menu_test! {
    fn the_compact_back_button_aborts_the_deploy_sequence(root) {
        let mut r = compact(root);
        r.setup(Tab::Targets);
        r.tap(middle(r.m.geom().list_row(0)));
        r.tap(middle(r.m.geom().tab(Tab::Arms.index())));
        r.tap(middle(r.m.geom().list_row(0)));
        r.tap(middle(r.m.geom().deploy()));
        assert_eq!(r.term().screen, TScreen::Deploy);
        r.tap(middle(r.m.back_rect()));
        assert_eq!(r.term().screen, TScreen::Setup);
        assert!(r.m.launch.is_none());
    }
}
