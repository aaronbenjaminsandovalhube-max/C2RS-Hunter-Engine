//! The DHC OS screens over a hunt (`dhc::hunt_end`).

use super::support::setup;
use crate::dhc::hunt_end::{
    countdown, Choice, Command, Due, HuntScreens, Nav, Page, Question, ARM_MS, BLINK_MS,
    VITALS_OFFLINE,
};
use crate::game::{Hunt, HuntEnd, HuntInput, HuntSummary, SurvivalOptions};
#[cfg(not(feature = "std"))]
use alloc::{string::String, string::ToString, vec, vec::Vec};
use c2_formats::car::Car;

fn weapon(_: usize) -> String {
    "Rifle".into()
}

/// Screens with room for three rows of a recap's list.
fn screens() -> HuntScreens {
    let mut s = HuntScreens::default();
    s.rows = 3;
    s
}

struct Sim {
    area: crate::area::Area,
    hunt: Hunt,
    car: Car,
    screens: HuntScreens,
}

impl Sim {
    fn new() -> Self {
        let (area, hunt, car) = setup(false);
        Sim {
            area,
            hunt,
            car,
            screens: screens(),
        }
    }

    /// `ms` of hunt and screen, as a platform's frames.
    fn run(&mut self, ms: u32) -> Option<Due> {
        let cars = [None, Some(&self.car)];
        let mut due = None;
        for _ in 0..ms / 10 {
            self.hunt.tick(
                &self.area,
                &cars,
                &HuntInput::default(),
                10,
                &mut Vec::new(),
            );
            self.screens.step(10, false);
            due = due.or(self.screens.watch(&mut self.hunt));
        }
        due
    }

    fn watch(&mut self) -> Option<Due> {
        self.screens.watch(&mut self.hunt)
    }

    fn arm(&mut self) {
        self.screens.step(ARM_MS, false);
    }

    fn nav(&mut self, nav: Nav) -> Option<Command> {
        self.screens.input(nav, &mut self.hunt)
    }

    fn choices(&self) -> Vec<Choice> {
        self.screens
            .buttons(&self.hunt)
            .iter()
            .map(|b| b.choice)
            .collect()
    }

    fn focused(&self) -> Choice {
        let b = self.screens.buttons(&self.hunt);
        b[self.screens.dialog().expect("open").focused(&b)].choice
    }

    fn page(&self) -> &Page {
        self.screens.dialog().expect("a dialog").page()
    }

    fn open_menu(&mut self) {
        self.hunt.press_escape();
        assert_eq!(self.watch(), None);
        self.arm();
    }

    fn die(&mut self) {
        self.hunt
            .kill_hunter(&self.area, Some(0), 0, false, &mut Vec::new());
    }

    fn finish(&mut self, completed: bool) -> HuntSummary {
        let end = HuntEnd {
            completed,
            map: "AREA1",
            area: "Delta",
            weapon: &weapon,
            best_score: 0,
        };
        let summary = self.hunt.finish(&end).expect("once").summary;
        self.screens.show_recap(summary.clone(), false);
        self.arm();
        summary
    }
}

#[test]
fn the_field_menu_runs_live_or_paused_with_resume_focused() {
    let mut s = Sim::new();
    assert_eq!(s.watch(), None);
    assert!(s.screens.dialog().is_none());
    s.open_menu();
    assert_eq!(*s.page(), Page::Menu);
    assert_eq!(
        s.choices(),
        [Choice::Resume, Choice::Leave, Choice::Restart]
    );
    assert_eq!(s.focused(), Choice::Resume);
    assert!(s.screens.text(&s.hunt).status.starts_with("LINK LIVE"));
    let t = s.hunt.real_time;
    s.run(100);
    assert!(s.hunt.real_time > t, "the hunt runs under the live menu");
    // The pause key freezes the same menu; back resumes.
    s.hunt.toggle_pause();
    s.watch();
    assert_eq!(s.screens.text(&s.hunt).status, "PAUSED");
    let t = s.hunt.real_time;
    s.run(100);
    assert_eq!(s.hunt.real_time, t);
    assert_eq!(s.nav(Nav::Back), None);
    assert!(!s.hunt.paused && !s.hunt.exit_prompt && s.screens.dialog().is_none());
}

#[test]
fn settings_are_offered_only_where_the_platform_has_them_and_last() {
    // Absent by default: the consoles' menu is unchanged.
    let mut s = Sim::new();
    s.open_menu();
    assert!(!s.choices().contains(&Choice::Settings));
    // Flagged: at the bottom, after RESTART.
    let mut s = Sim::new();
    s.screens.settings = true;
    s.open_menu();
    assert_eq!(
        s.choices(),
        [
            Choice::Resume,
            Choice::Leave,
            Choice::Restart,
            Choice::Settings
        ]
    );
    // It asks the platform and the menu stays open.
    assert_eq!(s.nav(Nav::Press(Choice::Settings)), Some(Command::Settings));
    assert_eq!(*s.page(), Page::Menu);
    assert!(s.hunt.exit_prompt);
    // The questions and the recap have none.
    s.nav(Nav::Press(Choice::Restart));
    assert!(!s.choices().contains(&Choice::Settings));
}

#[test]
fn a_dialog_waits_to_be_armed_and_for_every_button_to_be_up() {
    let mut s = Sim::new();
    s.hunt.press_escape();
    s.watch();
    // Too soon.
    s.screens.step(ARM_MS - 10, false);
    s.nav(Nav::Activate);
    s.nav(Nav::Back);
    s.nav(Nav::Press(Choice::Leave));
    assert_eq!(*s.page(), Page::Menu);
    assert!(s.hunt.exit_prompt);
    // Moving the focus is free.
    s.nav(Nav::Down);
    assert_eq!(s.focused(), Choice::Leave);
    // Long enough, but something is still held.
    let mut held = Sim::new();
    held.hunt.press_escape();
    held.watch();
    held.screens.step(5_000, true);
    held.nav(Nav::Activate);
    assert!(held.screens.dialog().is_some() && !held.screens.dialog().expect("open").armed());
    held.screens.step(10, false);
    held.nav(Nav::Activate);
    assert!(held.screens.dialog().is_none(), "resumed");
}

#[test]
fn leaving_needs_no_question_and_restart_asks_with_the_safe_answer_focused() {
    let mut s = Sim::new();
    s.open_menu();
    assert_eq!(s.nav(Nav::Press(Choice::Leave)), None);
    assert!(s.screens.dialog().is_none());
    assert_eq!(s.hunt.evacuation_seconds(), Some(5));
    assert_eq!(
        countdown(&s.hunt).expect("counting").title,
        "PREPARING FOR EVACUATION"
    );

    let mut s = Sim::new();
    s.open_menu();
    s.nav(Nav::Up);
    assert_eq!(s.focused(), Choice::Restart);
    assert_eq!(s.nav(Nav::Activate), None);
    assert_eq!(*s.page(), Page::Confirm(Question::Restart));
    assert_eq!(s.focused(), Choice::KeepHunting);
    // The question arms anew.
    assert_eq!(s.nav(Nav::Press(Choice::ConfirmRestart)), None);
    s.arm();
    s.nav(Nav::Back);
    assert_eq!(*s.page(), Page::Menu);
    s.arm();
    s.nav(Nav::Again);
    s.arm();
    s.nav(Nav::Right);
    assert_eq!(s.nav(Nav::Activate), Some(Command::Restart));
}

#[test]
fn the_menu_fits_the_hunt() {
    // Touch: Pause is a row of the live menu.
    let mut s = Sim::new();
    s.screens.touch = true;
    s.open_menu();
    assert_eq!(s.choices()[1], Choice::Pause);
    s.nav(Nav::Press(Choice::Pause));
    assert!(s.hunt.paused);
    assert_eq!(s.watch(), None);
    assert_eq!(
        s.choices(),
        [Choice::Resume, Choice::Leave, Choice::Restart]
    );
    // Paused while counting down: only Resume.
    let mut s = Sim::new();
    s.hunt.leave_now();
    s.hunt.toggle_pause();
    s.watch();
    assert_eq!(s.choices(), [Choice::Resume]);
    // Survival and observer.
    let mut s = Sim::new();
    s.hunt.start_survival(
        &s.area,
        SurvivalOptions {
            roster: vec![(1, 0)],
            ..Default::default()
        },
    );
    s.open_menu();
    assert_eq!(s.screens.buttons(&s.hunt)[1].label, "END SURVIVAL");
    let mut s = Sim::new();
    s.hunt.opts.observer = true;
    s.open_menu();
    assert_eq!(s.screens.buttons(&s.hunt)[1].label, "LEAVE");
    // The trophy room: leaving is at once.
    let mut s = Sim::new();
    s.hunt.opts.trophy = true;
    s.hunt.toggle_pause();
    s.watch();
    s.arm();
    assert_eq!(s.choices(), [Choice::Resume, Choice::Leave]);
    s.nav(Nav::Press(Choice::Leave));
    assert_eq!(s.watch(), Some(Due::Leave));
}

#[test]
fn a_hardcore_forfeit_asks_first() {
    let mut s = Sim::new();
    let mut rules = crate::game::hardcore::test_rules::all();
    rules.knife = false;
    s.hunt.start_hardcore(&s.area, &rules);
    assert!(s.hunt.exit_forfeits() && s.hunt.deploying().is_some());
    s.open_menu();
    // Picking the zones: resume or forfeit.
    assert_eq!(s.choices(), [Choice::Resume, Choice::Forfeit]);
    s.nav(Nav::Leave);
    assert_eq!(*s.page(), Page::Confirm(Question::Forfeit));
    assert_eq!(s.focused(), Choice::KeepHunting);
    s.arm();
    s.nav(Nav::Press(Choice::ConfirmForfeit));
    assert_eq!(
        countdown(&s.hunt).expect("counting").title,
        "FORFEITING THE HUNT"
    );
    assert_eq!(s.run(5_000), Some(Due::Recap));
    let summary = s.finish(false);
    assert_eq!(summary.title(), "Hunt Forfeited");
    assert_eq!(s.choices(), [Choice::TryAgain, Choice::Exit]);
}

#[test]
fn a_death_closes_the_menu_and_its_recap_waits_for_the_player() {
    let mut s = Sim::new();
    s.open_menu();
    s.die();
    assert_eq!(s.watch(), None);
    assert!(s.screens.dialog().is_none() && !s.hunt.exit_prompt);
    assert_eq!(s.run(5_000), None, "not before the prompt is due");
    assert_eq!(s.run(2_000), Some(Due::Recap));
    let summary = s.finish(false);
    assert_eq!(summary.title(), "You Died!");
    assert_eq!(s.choices(), [Choice::Retry, Choice::Exit]);
    assert_eq!(s.focused(), Choice::Retry);
    // Long past the original's 12 s the recap is still there.
    assert_eq!(s.run(20_000), None);
    assert!(matches!(s.page(), Page::Recap { .. }));
    assert_eq!(s.nav(Nav::Back), Some(Command::Exit));
}

#[test]
fn escape_during_the_death_camera_asks_for_the_recap_early() {
    let mut s = Sim::new();
    s.die();
    s.run(500);
    s.hunt.press_escape();
    assert_eq!(s.watch(), Some(Due::Recap));
    // With the death animation off it is due at once.
    let mut s = Sim::new();
    s.hunt.opts.death_anim = false;
    s.die();
    assert_eq!(s.watch(), Some(Due::Recap));
}

#[test]
fn the_death_recap_says_vitals_offline_and_blinks_once_a_second() {
    let mut s = Sim::new();
    s.die();
    s.run(100);
    let summary = s.finish(false);
    let text = summary.recap();
    assert_eq!(text.vitals, Some("connection failed, vitals offline"));
    assert_eq!(VITALS_OFFLINE, "connection failed, vitals offline");
    assert_eq!(text.death.as_deref(), Some("You were eaten by t."));
    assert_eq!(text.empty, Some("No kills recorded this hunt."));
    assert!(text.totals.contains(&"NOTHING BANKED.".to_string()));
    s.screens.show_recap(summary, false);
    let bright = |s: &Sim| s.screens.dialog().expect("open").blink_bright();
    assert!(bright(&s));
    s.screens.step(BLINK_MS, false);
    assert!(!bright(&s));
    s.screens.step(BLINK_MS, false);
    assert!(bright(&s));
}

#[test]
fn the_success_recap_lists_the_kills_and_the_account() {
    let mut s = Sim::new();
    s.hunt.herd.species[1].info.base_score = 40.0;
    s.hunt.room.score = 104;
    s.hunt.debug_bag(&s.area, 0, &mut Vec::new());
    s.hunt.leave_now();
    assert_eq!(s.run(4_100), Some(Due::Recap));
    let summary = s.finish(true);
    let text = summary.recap();
    assert_eq!(text.title, "Hunt Successful!");
    assert_eq!((text.vitals, text.death, text.heading), (None, None, None));
    assert!(text.trophies && text.points);
    let row = &text.rows[0];
    assert_eq!(row.tags, ["NOT TARGET"]);
    assert_eq!(
        (row.trophy.as_str(), row.points.as_str()),
        ("stand 1", "+20")
    );
    assert_eq!(
        text.totals,
        ["TOTAL 1 kill   +20 PTS", "ACCOUNT 104 -> 124   SAVED"]
    );
    assert_eq!(s.choices(), [Choice::TryAgain, Choice::Exit]);
    assert_eq!(s.nav(Nav::Activate), Some(Command::Restart));
    // With nothing bagged the title stays and the list says so.
    let mut s = Sim::new();
    s.hunt.leave_now();
    s.run(4_100);
    let text = s.finish(true).recap();
    assert_eq!(text.title, "Hunt Successful!");
    assert_eq!(text.empty, Some("No kills recorded this hunt."));
}

#[test]
fn survival_recaps_show_the_wave_and_no_points() {
    let mut s = Sim::new();
    s.hunt.start_survival(
        &s.area,
        SurvivalOptions {
            roster: vec![(1, 0)],
            ..Default::default()
        },
    );
    s.hunt.leave_now();
    s.run(4_100);
    let text = s.finish(true).recap();
    assert_eq!(text.title, "Survival Ended");
    assert!(!text.points && !text.trophies);
    assert!(text.totals[0].starts_with("WAVE "));
}

#[test]
fn the_recap_scrolls_only_as_far_as_its_list() {
    let mut s = Sim::new();
    for _ in 0..5 {
        let mut c = s.hunt.herd.chars[0].clone();
        c.health = 1;
        s.hunt.herd.chars.push(c);
        let i = s.hunt.herd.chars.len() - 1;
        s.hunt.debug_bag(&s.area, i, &mut Vec::new());
    }
    s.hunt.leave_now();
    s.run(4_100);
    s.finish(true);
    let first = |s: &Sim| s.screens.dialog().expect("open").first_row(3);
    for _ in 0..9 {
        s.nav(Nav::Down);
    }
    assert_eq!(first(&s), 2);
    s.nav(Nav::Up);
    assert_eq!(first(&s), 1);
    s.nav(Nav::Scroll(-5));
    assert_eq!(first(&s), 0);
    // Left and right pick the buttons, apart from the list.
    s.nav(Nav::Right);
    assert_eq!(s.focused(), Choice::Exit);
    s.nav(Nav::Left);
    assert_eq!(s.focused(), Choice::TryAgain);
}

#[test]
fn a_failed_save_offers_to_save_again_and_asks_before_dropping() {
    for restarts in [false, true] {
        let mut s = Sim::new();
        s.screens.save_failed("disk full".into(), restarts);
        s.arm();
        assert_eq!(s.choices(), [Choice::SaveAgain, Choice::DropSave]);
        assert_eq!(s.focused(), Choice::SaveAgain);
        assert_eq!(s.screens.text(&s.hunt).title, "HUNT NOT SAVED");
        // No new hunt from here: the retry key does nothing.
        assert_eq!(s.nav(Nav::Again), None);
        assert_eq!(s.nav(Nav::Activate), Some(Command::SaveAgain));
        assert_eq!(s.nav(Nav::Back), None);
        assert!(matches!(s.page(), Page::ConfirmDrop { .. }));
        assert_eq!(s.focused(), Choice::KeepTrying);
        s.arm();
        s.nav(Nav::Activate);
        assert!(matches!(s.page(), Page::SaveFailed { .. }));
        s.arm();
        s.nav(Nav::Press(Choice::DropSave));
        s.arm();
        assert_eq!(
            s.nav(Nav::Press(Choice::ConfirmDrop)),
            Some(Command::DropSave)
        );
    }
}

#[test]
fn an_observer_and_the_trophy_room_leave_without_a_recap() {
    for observer in [true, false] {
        let mut s = Sim::new();
        s.hunt.opts.observer = observer;
        s.hunt.opts.trophy = !observer;
        s.hunt.leave_now();
        assert_eq!(s.run(4_100).or_else(|| s.watch()), Some(Due::Leave));
    }
}
