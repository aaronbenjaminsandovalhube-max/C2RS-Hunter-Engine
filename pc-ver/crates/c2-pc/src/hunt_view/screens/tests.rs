//! The DHC OS screens' layout, input and saving, without a window.

use c2_core::dhc::hunt_end::{Choice, HuntScreens, Nav, Page, ARM_MS};
use c2_core::game::{Hunt, HuntInput};
use c2_formats::sav;
use c2_pad::Action as Pad;
use winit::event::TouchPhase;
use winit::keyboard::KeyCode;

use super::input::{held, Pointer};
use super::layout::{inside, layout, menu_tab, unit, Layout, Rect, Shape, BUTTON_H, ROW_H};
use crate::hunt_view::flow::tests::{die, hunt, Dir};
use crate::hunt_view::flow::{Flow, Step};
use crate::input::Input;
use crate::save::pending::lock;

const SCREEN: (u32, u32) = (1280, 720);

fn dhc_flow(dir: &Dir) -> Flow {
    Flow::new(dir.books())
}

fn lay(flow: &Flow, hunt: &Hunt) -> Layout {
    let page = flow.screens.dialog().expect("a screen").page();
    layout(SCREEN, page, &flow.screens.buttons(hunt))
}

fn centre(lay: &Layout, c: Choice) -> (f32, f32) {
    let (_, (x, y, w, h)) = lay
        .buttons
        .iter()
        .find(|(b, _)| *b == c)
        .copied()
        .expect("the button");
    (x + w / 2.0, y + h / 2.0)
}

fn focused(flow: &Flow, hunt: &Hunt) -> Choice {
    let buttons = flow.screens.buttons(hunt);
    buttons[flow.screens.dialog().expect("open").focused(&buttons)].choice
}

fn pad(a: Pad) -> Input {
    let mut i = Input::default();
    i.pad.press(a);
    i
}

fn key(k: KeyCode) -> Input {
    let mut i = Input::default();
    i.key(k, true);
    i
}

/// A frame of `input` for the open screen, as the view gives it.
fn frame(flow: &mut Flow, pointer: &mut Pointer, hunt: &mut Hunt, input: &Input) -> Option<Step> {
    let lay = lay(flow, hunt);
    flow.screens.touch = input.touch_mode;
    flow.screens.rows = super::layout::ROWS;
    flow.screens.step(16, held(input));
    let armed = flow.screens.dialog().is_some_and(|d| d.armed());
    for nav in pointer.navs(input, &lay, armed, 0.016) {
        if let Some(command) = flow.screens.input(nav, hunt) {
            return flow.command(command, hunt, true);
        }
    }
    None
}

fn arm(flow: &mut Flow) {
    flow.screens.step(ARM_MS, false);
}

/// A tap at `at`: down on one frame, up on the next, as Android gives it (the
/// hunt owns the pointer, and the first finger is the mouse too).
fn tap(flow: &mut Flow, p: &mut Pointer, hunt: &mut Hunt, at: (f32, f32)) -> Option<Step> {
    let mut input = Input::default();
    input.grabbed = true;
    input.touch(1, TouchPhase::Started, at);
    input.clicked = true;
    input.mouse_down = true;
    input.cursor = Some(at);
    let first = frame(flow, p, hunt, &input);
    input.end_frame();
    input.touch(1, TouchPhase::Ended, at);
    input.mouse_down = false;
    first.or_else(|| frame(flow, p, hunt, &input))
}

/// A hunt left alive with one kill, its recap open.
fn recap(dir: &Dir) -> (Flow, Hunt) {
    let (area, mut hunt) = hunt();
    let mut flow = dhc_flow(dir);
    hunt.leave_now();
    for _ in 0..410 {
        hunt.tick(&area, &[], &HuntInput::default(), 10, &mut Vec::new());
    }
    hunt.room.score += 25;
    assert_eq!(flow.after_ticks(&mut hunt, true, true), None);
    (flow, hunt)
}

#[test]
fn every_button_is_big_enough_apart_and_on_screen() {
    for screen in [
        (640, 480),
        (800, 600),
        (1280, 720),
        (2400, 1080),
        (1280, 800),
        (720, 1280),
    ] {
        let k = unit(screen);
        let dir = Dir::new("layout");
        let (_, mut h) = hunt();
        let mut flow = dhc_flow(&dir);
        h.press_escape();
        flow.after_ticks(&mut h, true, true);
        flow.screens.touch = true;
        let mut pages: Vec<(Page, HuntScreens)> = Vec::new();
        let push = |flow: &Flow, pages: &mut Vec<(Page, HuntScreens)>| {
            let page = flow.screens.dialog().expect("open").page().clone();
            pages.push((page, flow.screens.clone()));
        };
        push(&flow, &mut pages);
        let (done, _) = recap(&dir);
        push(&done, &mut pages);
        flow.screens.save_failed("no".into(), false);
        push(&flow, &mut pages);
        for (page, screens) in pages {
            let buttons = screens.buttons(&h);
            let l = layout(screen, &page, &buttons);
            let within = |(x, y, w, h): Rect, (px, py, pw, ph): Rect| {
                x >= px - 0.5 && y >= py - 0.5 && x + w <= px + pw + 0.5 && y + h <= py + ph + 0.5
            };
            let window = (0.0, 0.0, screen.0 as f32, screen.1 as f32);
            assert!(within(l.panel, window), "{screen:?} {:?}", l.shape);
            assert_eq!(l.buttons.len(), buttons.len());
            for (i, &(_, r)) in l.buttons.iter().enumerate() {
                assert!(r.3 >= BUTTON_H * k - 0.5 && r.2 >= 200.0 * k);
                assert!(within(r, l.panel), "{screen:?} {:?}", l.shape);
                for &(_, o) in &l.buttons[i + 1..] {
                    let apart = r.0 + r.2 <= o.0 || r.1 + r.3 <= o.1 || o.1 + o.3 <= r.1;
                    assert!(apart, "{screen:?} {:?}", l.shape);
                }
                if let Some(list) = l.list {
                    assert!(list.1 + list.3 <= r.1, "the list is above the buttons");
                }
            }
        }
        assert!(within_screen(menu_tab(screen), screen));
    }
}

fn within_screen((x, y, w, h): Rect, screen: (u32, u32)) -> bool {
    x >= 0.0 && y >= 0.0 && x + w <= screen.0 as f32 && y + h <= screen.1 as f32
}

#[test]
fn the_pad_moves_the_focus_and_answers() {
    let dir = Dir::new("pad");
    let (_, mut h) = hunt();
    let mut flow = dhc_flow(&dir);
    let mut p = Pointer::default();
    h.press_escape();
    flow.after_ticks(&mut h, true, true);
    arm(&mut flow);
    // The D-pad: down to Leave, down to Restart, up again.
    for (a, to) in [
        (Pad::NextCall, Choice::Leave),
        (Pad::NextCall, Choice::Restart),
        (Pad::Crouch, Choice::Leave),
        (Pad::Rack, Choice::Restart),
        (Pad::Reload, Choice::Leave),
    ] {
        frame(&mut flow, &mut p, &mut h, &pad(a));
        assert_eq!(focused(&flow, &h), to);
    }
    // The stick moves it once a push.
    let mut stick = Input::default();
    stick.pad.walk = [0.0, 1.0];
    frame(&mut flow, &mut p, &mut h, &stick);
    frame(&mut flow, &mut p, &mut h, &stick);
    assert_eq!(focused(&flow, &h), Choice::Resume);
    // Y is not the menu's; B resumes.
    frame(&mut flow, &mut p, &mut h, &pad(Pad::NextWeapon));
    assert!(matches!(
        flow.screens.dialog().map(|d| d.page()),
        Some(Page::Menu)
    ));
    frame(&mut flow, &mut p, &mut h, &pad(Pad::FireMode));
    assert!(flow.screens.dialog().is_none() && !h.show_exit());
    // A leaves from the focused row.
    h.press_escape();
    flow.after_ticks(&mut h, true, true);
    arm(&mut flow);
    frame(&mut flow, &mut p, &mut h, &pad(Pad::NextCall));
    frame(&mut flow, &mut p, &mut h, &pad(Pad::Jump));
    assert!(h.evacuation_seconds().is_some());
}

#[test]
fn a_tap_answers_although_the_hunt_owns_the_pointer() {
    let dir = Dir::new("tap");
    let (mut flow, mut h) = recap(&dir);
    let mut p = Pointer::default();
    let l = lay(&flow, &h);
    // Before the screen is armed: nothing.
    assert_eq!(
        tap(&mut flow, &mut p, &mut h, centre(&l, Choice::Exit)),
        None
    );
    arm(&mut flow);
    // Beside the buttons: nothing.
    assert_eq!(tap(&mut flow, &mut p, &mut h, (4.0, 4.0)), None);
    let step = tap(&mut flow, &mut p, &mut h, centre(&l, Choice::TryAgain));
    assert_eq!(step, Some(Step::Restart));
}

#[test]
fn a_drag_does_not_press_and_scrolls_the_list() {
    let dir = Dir::new("drag");
    let (mut flow, mut h) = recap(&dir);
    let mut p = Pointer::default();
    arm(&mut flow);
    let l = lay(&flow, &h);
    let button = centre(&l, Choice::Exit);
    let mut input = Input::default();
    input.touch(1, TouchPhase::Started, button);
    frame(&mut flow, &mut p, &mut h, &input);
    input.end_frame();
    // Away and back again: a drag.
    input.touch(1, TouchPhase::Moved, (button.0, button.1 - 100.0));
    frame(&mut flow, &mut p, &mut h, &input);
    input.end_frame();
    input.touch(1, TouchPhase::Ended, button);
    assert_eq!(frame(&mut flow, &mut p, &mut h, &input), None);
    assert!(!flow.done);
    // Dragging the list up by three rows asks for three rows.
    let list = l.list.expect("a list");
    let from = (list.0 + 20.0, list.1 + list.3 - 5.0);
    let mut input = Input::default();
    input.touch(2, TouchPhase::Started, from);
    p.navs(&input, &l, true, 0.0);
    input.end_frame();
    input.touch(2, TouchPhase::Moved, (from.0, from.1 - 3.2 * ROW_H * l.k));
    let navs = p.navs(&input, &l, true, 0.0);
    assert_eq!(navs, [Nav::Scroll(3)]);
    assert!(inside(from, list));
}

#[test]
fn the_mouse_presses_on_release_over_the_same_button() {
    let dir = Dir::new("mouse");
    let (mut flow, mut h) = recap(&dir);
    let mut p = Pointer::default();
    arm(&mut flow);
    let l = lay(&flow, &h);
    let (again, exit) = (centre(&l, Choice::TryAgain), centre(&l, Choice::Exit));
    // Down on one button, up on the other.
    let mut input = Input::default();
    input.cursor = Some(again);
    input.clicked = true;
    input.mouse_down = true;
    assert_eq!(frame(&mut flow, &mut p, &mut h, &input), None);
    input.end_frame();
    input.cursor = Some(exit);
    input.mouse_down = false;
    assert_eq!(frame(&mut flow, &mut p, &mut h, &input), None);
    // Hovering focused it.
    assert_eq!(focused(&flow, &h), Choice::Exit);
    // A captured pointer has no place: its clicks are not the screen's.
    let mut captured = Input::default();
    captured.grabbed = true;
    captured.cursor = Some(again);
    captured.clicked = true;
    assert_eq!(frame(&mut flow, &mut p, &mut h, &captured), None);
    // A click within one frame.
    let mut click = Input::default();
    click.cursor = Some(exit);
    click.clicked = true;
    assert_eq!(frame(&mut flow, &mut p, &mut h, &click), Some(Step::Over));
}

#[test]
fn keys_and_buttons_held_from_the_hunt_arm_nothing() {
    let mut input = Input::default();
    assert!(!held(&input));
    input.key(KeyCode::Space, true);
    assert!(held(&input));
    input.key(KeyCode::Space, false);
    input.pad.hold(Pad::Fire, true);
    assert!(held(&input));
    let mut sticks = Input::default();
    sticks.pad.walk = [1.0, 0.0];
    assert!(!held(&sticks), "a stick is no button");
}

#[test]
fn try_again_comes_after_the_save_and_keeps_what_was_earned() {
    let dir = Dir::new("again");
    let (mut flow, mut h) = recap(&dir);
    // The recap shows: the hunt is on disk already.
    let saved =
        sav::parse(&std::fs::read(dir.0.join("trophy00.sav")).expect("saved")).expect("a save");
    assert_eq!(saved.score, 125);
    assert_eq!(dir.record().hunts_on("AREA1"), 1);
    // Nothing more is written by the frames that follow, nor by closing.
    assert_eq!(flow.after_ticks(&mut h, true, true), None);
    arm(&mut flow);
    let mut p = Pointer::default();
    assert_eq!(
        frame(&mut flow, &mut p, &mut h, &key(KeyCode::KeyR)),
        Some(Step::Restart)
    );
    flow.next_hunt();
    drop(flow);
    assert_eq!(dir.record().hunts_on("AREA1"), 1);
    assert_eq!(dir.record().deploys_on("AREA1"), 1);
}

#[test]
fn a_death_is_recorded_when_its_recap_shows_and_waits_there() {
    let dir = Dir::new("dhc-death");
    let (_, mut h) = hunt();
    let mut flow = dhc_flow(&dir);
    die(&mut h, 100);
    assert_eq!(flow.after_ticks(&mut h, true, true), None);
    assert!(flow.screens.dialog().is_none());
    die(&mut h, 6_001);
    assert_eq!(flow.after_ticks(&mut h, true, true), None);
    assert_eq!(dir.record().deaths_on("AREA1"), 1);
    assert!(!dir.saved(), "a death banks nothing");
    // The original's 12 s pass: the recap stays.
    die(&mut h, 40_000);
    assert_eq!(flow.after_ticks(&mut h, true, true), None);
    assert!(!flow.done);
    arm(&mut flow);
    let mut p = Pointer::default();
    assert_eq!(
        frame(&mut flow, &mut p, &mut h, &pad(Pad::NextWeapon)),
        Some(Step::Restart),
        "Y retries"
    );
    drop(flow);
    assert_eq!(dir.record().deploys_on("AREA1"), 1);
}

#[test]
fn a_failed_save_is_shown_and_holds_the_recap_back() {
    for drop_it in [false, true] {
        let dir = Dir::new("dhc-failed");
        std::fs::create_dir(dir.0.join("trophy00.sav")).expect("in the way");
        let (mut flow, mut h) = recap(&dir);
        let page = |flow: &Flow| flow.screens.dialog().expect("open").page().clone();
        // The screen names the file and the reason, not the folder.
        let Page::SaveFailed { reason, .. } = page(&flow) else {
            panic!("not shown: {:?}", page(&flow));
        };
        assert!(reason.starts_with("Could not write trophy00.sav: "));
        assert!(!reason.contains(&*dir.0.to_string_lossy()));
        // Its own screen: no corner notice.
        assert!(!lock(&dir.1).failing());
        assert!(matches!(
            page(&flow),
            Page::SaveFailed {
                restarts: false,
                ..
            }
        ));
        arm(&mut flow);
        let mut p = Pointer::default();
        // Saving again while it still can't: shown again, nothing leaves.
        let step = frame(&mut flow, &mut p, &mut h, &key(KeyCode::Enter));
        assert_eq!(step, None);
        assert!(matches!(page(&flow), Page::SaveFailed { .. }));
        arm(&mut flow);
        // The retry key starts no new hunt.
        assert_eq!(frame(&mut flow, &mut p, &mut h, &key(KeyCode::KeyR)), None);
        if drop_it {
            // Leave without saving, asked twice.
            frame(&mut flow, &mut p, &mut h, &key(KeyCode::Escape));
            assert!(matches!(page(&flow), Page::ConfirmDrop { .. }));
            arm(&mut flow);
            frame(&mut flow, &mut p, &mut h, &key(KeyCode::ArrowRight));
            let step = frame(&mut flow, &mut p, &mut h, &key(KeyCode::Enter));
            assert_eq!(step, Some(Step::Over));
            std::fs::remove_dir(dir.0.join("trophy00.sav")).expect("cleared");
            drop(flow);
            assert!(!dir.saved(), "given up for good");
        } else {
            std::fs::remove_dir(dir.0.join("trophy00.sav")).expect("cleared");
            let step = frame(&mut flow, &mut p, &mut h, &key(KeyCode::Enter));
            assert_eq!(step, None);
            assert!(matches!(page(&flow), Page::Recap { .. }));
            drop(flow);
            assert!(dir.saved());
            assert_eq!(dir.record().deploys_on("AREA1"), 1);
        }
    }
}

#[test]
fn a_restart_that_cannot_record_asks_before_going_on() {
    let dir = Dir::new("dhc-restart");
    std::fs::create_dir(dir.0.join("trophy00.rec")).expect("in the way");
    let (_, mut h) = hunt();
    let mut flow = dhc_flow(&dir);
    h.press_escape();
    flow.after_ticks(&mut h, true, true);
    arm(&mut flow);
    let mut p = Pointer::default();
    // Restart, then yes.
    frame(&mut flow, &mut p, &mut h, &key(KeyCode::KeyR));
    arm(&mut flow);
    frame(&mut flow, &mut p, &mut h, &key(KeyCode::ArrowRight));
    assert_eq!(frame(&mut flow, &mut p, &mut h, &key(KeyCode::Enter)), None);
    let page = flow.screens.dialog().expect("open").page().clone();
    assert!(matches!(page, Page::SaveFailed { restarts: true, .. }));
    std::fs::remove_dir(dir.0.join("trophy00.rec")).expect("cleared");
    arm(&mut flow);
    assert_eq!(
        frame(&mut flow, &mut p, &mut h, &key(KeyCode::Enter)),
        Some(Step::Restart)
    );
    assert_eq!(dir.record().deploys_on("AREA1"), 1);
    assert_eq!(Shape::Question, layout(SCREEN, &page, &[]).shape);
}

#[test]
fn a_resting_pointer_leaves_the_safe_answer_focused() {
    let dir = Dir::new("resting");
    let (_, mut h) = hunt();
    let mut flow = dhc_flow(&dir);
    h.press_escape();
    flow.after_ticks(&mut h, true, true);
    arm(&mut flow);
    let mut p = Pointer::default();
    frame(&mut flow, &mut p, &mut h, &key(KeyCode::KeyR));
    arm(&mut flow);
    // The pointer sits over RESTART as the question opens.
    let l = lay(&flow, &h);
    let mut rest = Input::default();
    rest.cursor = Some(centre(&l, Choice::ConfirmRestart));
    frame(&mut flow, &mut p, &mut h, &rest);
    frame(&mut flow, &mut p, &mut h, &rest);
    assert_eq!(focused(&flow, &h), Choice::KeepHunting);
}

/// On a touch screen, a mouse used after a finger still clicks.
#[test]
fn the_mouse_works_after_a_touch() {
    let dir = Dir::new("both");
    let (mut flow, mut h) = recap(&dir);
    let mut p = Pointer::default();
    arm(&mut flow);
    let l = lay(&flow, &h);
    let mut click = Input::default();
    click.touch_mode = true;
    click.cursor = Some(centre(&l, Choice::Exit));
    click.clicked = true;
    assert_eq!(frame(&mut flow, &mut p, &mut h, &click), Some(Step::Over));
}

#[test]
fn another_hunts_failed_save_does_not_hold_this_recap_back() {
    let other = Dir::new("other");
    let dir = Dir::new("own");
    std::fs::create_dir(other.0.join("trophy00.sav")).expect("in the way");
    // An earlier hunt of another hunter still waits in the same queue.
    let books = other.books();
    lock(&dir.1).push(
        (&books.sav, &books.rec),
        Some(c2_core::profile::new_player("o", 0, 1)),
        None,
        false,
    );
    let (flow, _) = recap(&dir);
    let page = flow.screens.dialog().expect("open").page();
    assert!(matches!(page, Page::Recap { .. }), "{page:?}");
    assert!(dir.saved() && lock(&dir.1).failing());
}

/// A key whose release another window got (the app calls `release_all` when
/// it loses the focus) must not keep the menu from taking answers.
#[test]
fn a_key_held_as_the_window_lost_the_focus_does_not_block_the_menu() {
    let dir = Dir::new("focus-lost");
    let (_, mut h) = hunt();
    let mut flow = dhc_flow(&dir);
    let mut p = Pointer::default();
    let mut input = key(KeyCode::KeyW);
    input.mouse_down = true;
    h.press_escape();
    flow.after_ticks(&mut h, true, true);
    let armed = |flow: &Flow| flow.screens.dialog().expect("open").armed();
    for _ in 0..100 {
        input.end_frame();
        frame(&mut flow, &mut p, &mut h, &input);
    }
    assert!(!armed(&flow), "a held key keeps it waiting");
    input.release_all();
    assert!(!held(&input));
    frame(&mut flow, &mut p, &mut h, &input);
    assert!(armed(&flow));
    frame(&mut flow, &mut p, &mut h, &key(KeyCode::Escape));
    assert!(flow.screens.dialog().is_none() && !h.show_exit(), "resumed");
}
