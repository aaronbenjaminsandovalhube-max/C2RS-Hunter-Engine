//! The consoles' DHC OS hunt screens (`dhc::hunt_end::console`): input,
//! saving and what follows.

use super::support::setup;
use crate::dhc::hunt_end::console::{frozen, Books, Console, Input, Step, Store};
use crate::dhc::hunt_end::{Buttons, Choice, Page, Targets, Touch, ARM_MS};
use crate::game::{Ending, Hunt, HuntInput, HuntRecord, SurvivalOptions};
#[cfg(not(feature = "std"))]
use alloc::{string::String, string::ToString, vec, vec::Vec};
use c2_formats::car::Car;
use c2_formats::sav::Save;

/// What was written, in order, and what refuses to be.
#[derive(Default)]
struct Files {
    log: Vec<&'static str>,
    rooms: Vec<(Save, bool)>,
    records: Vec<HuntRecord>,
    room_fails: bool,
    record_fails: bool,
}

impl Store for Files {
    fn save_room(&mut self, room: &Save, survival: bool) -> Result<(), String> {
        if self.room_fails {
            return Err("card full".to_string());
        }
        self.log.push("room");
        self.rooms.push((room.clone(), survival));
        Ok(())
    }

    fn add_record(&mut self, lines: &HuntRecord) -> Result<(), String> {
        if self.record_fails {
            return Err("card full".to_string());
        }
        self.log.push("record");
        self.records.push(lines.clone());
        Ok(())
    }
}

struct Sim {
    area: crate::area::Area,
    hunt: Hunt,
    car: Car,
    console: Console,
    files: Files,
    targets: Targets,
}

const A: Buttons = Buttons {
    activate: true,
    ..NONE
};
const B: Buttons = Buttons { back: true, ..NONE };
const DOWN: Buttons = Buttons { down: true, ..NONE };
const MENU: Buttons = Buttons { menu: true, ..NONE };
const PAUSE: Buttons = Buttons {
    pause: true,
    ..NONE
};
const NONE: Buttons = Buttons {
    up: false,
    down: false,
    left: false,
    right: false,
    previous: false,
    next: false,
    activate: false,
    back: false,
    menu: false,
    again: false,
    pause: false,
};

impl Sim {
    fn new() -> Self {
        let (area, hunt, car) = setup(false);
        let books = Books {
            map: "AREA1".into(),
            area: "Delta".into(),
            weapons: vec!["Rifle".into()],
        };
        let mut s = Sim {
            area,
            hunt,
            car,
            console: Console::new(books, 3),
            files: Files::default(),
            targets: Targets::default(),
        };
        // Nothing held: the controls are the hunt's.
        s.frame(Input::default());
        assert!(!s.console.blocks_hunt());
        s
    }

    /// One 10 ms frame as a console runs it.
    fn frame(&mut self, mut input: Input) -> Option<Step> {
        input.ms = 10;
        let step = self
            .console
            .frame(&mut self.hunt, &mut self.files, &input, &self.targets);
        if step.is_some() {
            return step;
        }
        if !frozen(&self.hunt) {
            let cars = [None, Some(&self.car)];
            self.hunt.tick(
                &self.area,
                &cars,
                &HuntInput::default(),
                10,
                &mut Vec::new(),
            );
        }
        self.console.after_ticks(&mut self.hunt, &mut self.files)
    }

    fn run(&mut self, ms: u32) -> Option<Step> {
        (0..ms / 10).find_map(|_| self.frame(Input::default()))
    }

    fn arm(&mut self) {
        assert_eq!(self.run(ARM_MS + 20), None);
    }

    /// A button pressed and let go.
    fn press(&mut self, buttons: Buttons) -> Option<Step> {
        let step = self.frame(Input {
            buttons,
            held: true,
            ..Input::default()
        });
        step.or_else(|| self.frame(Input::default()))
    }

    fn page(&self) -> Option<&Page> {
        self.console.screens().dialog().map(|d| d.page())
    }

    fn die(&mut self) {
        self.hunt
            .kill_hunter(&self.area, Some(0), 0, false, &mut Vec::new());
    }

    fn bag(&mut self) {
        self.hunt.herd.species[1].info.base_score = 40.0;
        self.hunt.debug_bag(&self.area, 0, &mut Vec::new());
    }

    /// Opens the live field menu and arms it.
    fn menu(&mut self) {
        self.hunt.press_escape();
        self.arm();
        assert_eq!(self.page(), Some(&Page::Menu));
    }
}

#[test]
fn a_held_press_is_not_the_new_hunts() {
    let (area, mut hunt, _) = setup(false);
    let mut files = Files::default();
    let mut console = Console::new(Books::default(), 3);
    let held = Input {
        held: true,
        ..Input::default()
    };
    assert!(console.blocks_hunt());
    console.frame(&mut hunt, &mut files, &held, &Targets::default());
    assert!(console.blocks_hunt());
    console.frame(
        &mut hunt,
        &mut files,
        &Input::default(),
        &Targets::default(),
    );
    assert!(!console.blocks_hunt());
    drop(area);
}

#[test]
fn the_field_menu_takes_the_controls_until_the_answer_is_let_go() {
    let mut s = Sim::new();
    s.menu();
    assert!(s.console.blocks_hunt() && !s.hunt.paused);
    // A resumes; while it stays down the hunt doesn't get it.
    s.frame(Input {
        buttons: A,
        held: true,
        ..Input::default()
    });
    assert_eq!(s.page(), None);
    assert!(s.console.blocks_hunt());
    s.frame(Input {
        held: true,
        ..Input::default()
    });
    assert!(s.console.blocks_hunt());
    s.frame(Input::default());
    assert!(!s.console.blocks_hunt());
}

#[test]
fn start_and_b_close_the_menu_and_pause_freezes_and_frees_it() {
    for back in [MENU, B] {
        let mut s = Sim::new();
        s.menu();
        s.press(back);
        assert_eq!(s.page(), None);
        assert!(!s.hunt.exit_prompt && !s.hunt.paused);
    }
    let mut s = Sim::new();
    s.menu();
    s.press(PAUSE);
    assert!(s.hunt.paused, "the live menu stays, frozen");
    assert_eq!(s.page(), Some(&Page::Menu));
    s.press(PAUSE);
    assert!(!s.hunt.paused);
    assert_eq!(s.page(), None);
    // Y means nothing in the field.
    s.menu();
    s.press(Buttons {
        again: true,
        ..NONE
    });
    assert_eq!(s.page(), Some(&Page::Menu));
}

#[test]
fn a_restart_asks_and_records_the_hunt_given_up_once_without_its_points() {
    let mut s = Sim::new();
    s.bag();
    s.menu();
    // Resume, Pause, Leave, Restart.
    for _ in 0..3 {
        s.press(DOWN);
    }
    s.press(A);
    assert!(matches!(s.page(), Some(Page::Confirm(_))));
    assert!(s.files.log.is_empty());
    s.arm();
    s.press(DOWN);
    assert_eq!(s.press(A), Some(Step::Restart));
    assert_eq!(s.files.log, ["record"]);
    let r = &s.files.records[0];
    assert_eq!(r.kills.len(), 1);
    assert!(r.hunt.is_none() && r.deploy.as_ref().is_some_and(|d| !d.died));
    assert_eq!(s.console.ending(), Some(Ending::Abandoned));
    // Nothing more, whatever else happens.
    assert_eq!(s.run(5_000), None);
    s.console.retry(&mut s.files);
    assert_eq!(s.files.log, ["record"]);
}

#[test]
fn leaving_saves_the_room_then_the_record_before_the_recap() {
    let mut s = Sim::new();
    s.bag();
    s.hunt.leave_now();
    assert_eq!(s.run(3_900), None);
    assert!(s.files.log.is_empty());
    assert_eq!(s.run(200), None);
    assert_eq!(s.files.log, ["room", "record"]);
    assert!(!s.files.rooms[0].1);
    assert_eq!(s.console.recap().map(|r| r.title), Some("Hunt Successful!"));
    assert!(frozen(&s.hunt));
    s.arm();
    // Try again: nothing is written twice.
    assert_eq!(s.press(A), Some(Step::Restart));
    assert_eq!(s.files.log, ["room", "record"]);
    assert!(!s.console.dropped());
}

#[test]
fn a_death_waits_and_keeps_only_the_record() {
    let mut s = Sim::new();
    s.bag();
    s.die();
    assert_eq!(s.run(5_000), None);
    assert!(s.page().is_none() && s.files.log.is_empty());
    assert_eq!(s.run(30_000), None, "no 12 s jump to the menu");
    assert!(matches!(s.page(), Some(Page::Recap { .. })));
    assert_eq!(s.files.log, ["record"]);
    assert!(s.files.records[0].deploy.as_ref().is_some_and(|d| d.died));
    assert!(!frozen(&s.hunt), "the death camera goes on");
    let recap = s.console.recap().expect("shown");
    assert_eq!(recap.title, "You Died!");
    assert!(recap.vitals.is_some());
    // B: exit to menu.
    assert_eq!(s.press(B), Some(Step::Menu));
}

#[test]
fn a_skip_asks_for_the_recap_during_the_death_camera() {
    let mut s = Sim::new();
    // Alive, it asks for nothing.
    s.frame(Input {
        skip: true,
        ..Input::default()
    });
    assert!(!s.hunt.exit_prompt);
    s.die();
    s.run(100);
    s.frame(Input {
        skip: true,
        held: true,
        ..Input::default()
    });
    assert!(matches!(s.page(), Some(Page::Recap { .. })));
    // The press that skipped answers nothing.
    for _ in 0..200 {
        assert_eq!(
            s.frame(Input {
                held: true,
                ..Input::default()
            }),
            None
        );
    }
    assert_eq!(s.press(A), None, "armed only once let go");
    s.arm();
    assert_eq!(s.press(A), Some(Step::Restart));
}

#[test]
fn a_failed_save_holds_try_again_back_until_it_is_written() {
    let mut s = Sim::new();
    s.bag();
    s.files.room_fails = true;
    s.hunt.leave_now();
    assert_eq!(s.run(4_200), None);
    assert!(matches!(s.page(), Some(Page::SaveFailed { .. })));
    assert!(s.console.recap().is_none() && s.files.log.is_empty());
    s.arm();
    // Save again, still failing: shown again.
    assert_eq!(s.press(A), None);
    assert!(matches!(s.page(), Some(Page::SaveFailed { .. })));
    // The save goes through, the record doesn't.
    s.files.room_fails = false;
    s.files.record_fails = true;
    s.arm();
    assert_eq!(s.press(A), None);
    assert_eq!(s.files.log, ["room"]);
    s.files.record_fails = false;
    s.arm();
    assert_eq!(s.press(A), None);
    assert_eq!(s.files.log, ["room", "record"]);
    assert!(matches!(s.page(), Some(Page::Recap { .. })));
}

#[test]
fn a_restart_that_cant_be_saved_asks_twice_before_dropping_it() {
    let mut s = Sim::new();
    s.bag();
    s.files.record_fails = true;
    s.menu();
    for _ in 0..3 {
        s.press(DOWN);
    }
    s.press(A);
    s.arm();
    s.press(DOWN);
    assert_eq!(s.press(A), None);
    assert!(matches!(
        s.page(),
        Some(Page::SaveFailed { restarts: true, .. })
    ));
    assert!(frozen(&s.hunt));
    s.arm();
    // B asks; its safe answer is focused.
    assert_eq!(s.press(B), None);
    s.arm();
    assert_eq!(s.press(A), None);
    assert!(matches!(s.page(), Some(Page::SaveFailed { .. })));
    s.arm();
    s.press(B);
    s.arm();
    s.press(DOWN);
    assert_eq!(s.press(A), Some(Step::Restart));
    assert!(s.console.dropped() && s.files.log.is_empty());
}

#[test]
fn closing_the_app_tries_the_unsaved_hunt_once_more() {
    let mut s = Sim::new();
    s.bag();
    s.files.room_fails = true;
    s.hunt.leave_now();
    s.run(4_200);
    s.files.room_fails = false;
    s.console.retry(&mut s.files);
    assert_eq!(s.files.log, ["room", "record"]);
}

#[test]
fn an_observer_leaves_without_a_recap_and_a_survival_says_so() {
    let mut s = Sim::new();
    s.hunt.opts.observer = true;
    s.hunt.leave_now();
    assert_eq!(s.run(4_200), Some(Step::Menu));
    assert_eq!(s.files.log, ["room"]);

    let mut s = Sim::new();
    s.hunt.start_survival(
        &s.area,
        SurvivalOptions {
            roster: vec![(1, 0)],
            ..Default::default()
        },
    );
    s.hunt.leave_now();
    assert_eq!(s.run(4_200), None);
    assert!(s.files.rooms[0].1);
    let recap = s.console.recap().expect("the recap");
    assert_eq!(recap.title, "Survival Ended");
    // A console that writes a survival's save says so.
    assert_eq!(recap.totals.last().map(String::as_str), Some("SAVED"));
}

#[test]
fn the_next_hunt_starts_clean() {
    let mut s = Sim::new();
    s.die();
    s.run(7_000);
    s.arm();
    assert_eq!(s.press(A), Some(Step::Restart));
    s.console.next_hunt();
    assert!(s.console.screens().dialog().is_none() && s.console.recap().is_none());
    assert_eq!(s.console.screens().rows, 3);
    assert_eq!(s.console.ending(), None);
}

/// Two buttons over a list of 20-high rows.
fn targets() -> Targets {
    Targets {
        buttons: vec![
            (Choice::Resume, [0.0, 100.0, 100.0, 40.0]),
            (Choice::Leave, [0.0, 150.0, 100.0, 40.0]),
        ],
        list: Some([0.0, 0.0, 100.0, 80.0]),
        row: 20.0,
        slop: 6.0,
    }
}

#[test]
fn a_tap_acts_on_release_inside_the_button_it_began_on() {
    use crate::dhc::hunt_end::Nav;
    let t = targets();
    let mut touch = Touch::default();
    assert!(touch.frame(Some((10.0, 160.0)), &t, true).is_empty());
    assert_eq!(
        touch.frame(None, &t, true),
        [Nav::Focus(Choice::Leave), Nav::Press(Choice::Leave)]
    );
    // Slid onto another button.
    touch.frame(Some((10.0, 110.0)), &t, true);
    touch.frame(Some((10.0, 160.0)), &t, true);
    assert!(touch.frame(None, &t, true).is_empty());
    // Begun before the screen was armed.
    touch.frame(Some((10.0, 160.0)), &t, false);
    touch.frame(Some((10.0, 160.0)), &t, true);
    assert!(touch.frame(None, &t, true).is_empty());
    // The screen changed under the finger.
    touch.frame(Some((10.0, 160.0)), &t, true);
    touch.reset();
    touch.frame(Some((10.0, 160.0)), &t, true);
    assert!(touch.frame(None, &t, true).is_empty());
}

#[test]
fn a_drag_scrolls_the_list_by_whole_rows_and_presses_nothing() {
    use crate::dhc::hunt_end::Nav;
    let t = targets();
    let mut touch = Touch::default();
    touch.frame(Some((10.0, 70.0)), &t, true);
    assert!(touch.frame(Some((10.0, 60.0)), &t, true).is_empty());
    assert_eq!(touch.frame(Some((10.0, 25.0)), &t, true), [Nav::Scroll(2)]);
    assert_eq!(touch.frame(Some((10.0, 50.0)), &t, true), [Nav::Scroll(-1)]);
    assert!(touch.frame(None, &t, true).is_empty());
    // A drag off a button is neither a tap nor a scroll.
    touch.frame(Some((10.0, 110.0)), &t, true);
    touch.frame(Some((60.0, 110.0)), &t, true);
    assert!(touch.frame(None, &t, true).is_empty());
}

#[test]
fn touch_answers_a_screen() {
    let mut s = Sim::new();
    s.targets = targets();
    s.menu();
    let down = Input {
        touch: Some((10.0, 160.0)),
        held: true,
        ..Input::default()
    };
    assert_eq!(s.frame(down), None);
    assert_eq!(s.frame(Input::default()), None);
    // Leave: the countdown runs and the menu closes.
    assert_eq!(s.page(), None);
    assert!(s.hunt.evacuation_seconds().is_some());
}
