//! The classic death and leave flow (DHC OS off), pinned: its prompt, keys,
//! timing, what it saves and where it goes. Synthetic hunts, no window.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use c2_core::area::Area;
use c2_core::dino::Herd;
use c2_core::game::{
    DeathCam, Hunt, HuntInput, HuntOptions, Outcome, WeaponAnims, WeaponInfo, Weapons,
};
use c2_core::player::Player;
use c2_core::record::Record;
use c2_core::rng::MsRand;
use c2_formats::bits::Bits;
use c2_pad::Action as Pad;
use winit::keyboard::KeyCode;

use super::{
    answer, answer_at, bar_entries, exit_targets, hex_entries, no_labels, prompt_keys, Answer,
    Books, Flow, Step,
};
use crate::input::Input;
use crate::save::pending::{lock, Queue};
use crate::save_notice::Retry;
use crate::settings::PcSettings;

pub(in crate::hunt_view) fn hunt() -> (Area, Hunt) {
    let area = Area::flat(10);
    let rifle = WeaponInfo {
        name: "Rifle".into(),
        allow_tranq: true,
        allow_trophy: true,
        file: String::new(),
        pic: String::new(),
        power: 4.0,
        prec: 1.8,
        loud: 1.5,
        rate: 1.0,
        shots: 14,
        reload: 0,
        trace_c: 0,
        optic: false,
        fall: false,
        mee: None,
    };
    let weapons = Weapons::new(
        vec![rifle],
        vec![WeaponAnims::uniform(100)],
        Bits::bit(0),
        false,
    );
    let player = Player::new(&area, (500, 500));
    let mut room = c2_core::profile::new_player("t", 0, 0);
    room.score = 100;
    let hunt = Hunt::new(
        &area,
        player,
        Herd::default(),
        weapons,
        MsRand::new(1),
        HuntOptions::default(),
        room,
    );
    (area, hunt)
}

/// Books in a folder of the test's own.
pub(in crate::hunt_view) struct Dir(pub PathBuf, pub Queue);

impl Dir {
    pub fn new(name: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("c2-flow-{name}-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch folder");
        Dir(dir, Queue::default())
    }

    pub fn books(&self) -> Books {
        Books {
            queue: self.1.clone(),
            sav: self.0.join("trophy00.sav"),
            rec: self.0.join("trophy00.rec"),
            map: "AREA1".into(),
            area: "Delta".into(),
            weapons: vec!["Rifle".into()],
        }
    }

    pub fn saved(&self) -> bool {
        self.0.join("trophy00.sav").is_file()
    }

    pub fn record(&self) -> Record {
        std::fs::read_to_string(self.0.join("trophy00.rec"))
            .map(|t| Record::parse(&t))
            .unwrap_or_default()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Dead for `ms` of the death camera.
pub(in crate::hunt_view) fn die(hunt: &mut Hunt, ms: i32) {
    hunt.health = 0;
    hunt.death = Some(DeathCam {
        body: 0,
        killer: None,
        time: ms,
        pos: [0.0; 3],
        alpha: 0.0,
        beta: 0.0,
        base: 824.0,
        lift: 256.0,
        kind: 0,
    });
}

fn key(k: KeyCode) -> Input {
    let mut i = Input::default();
    i.key(k, true);
    i
}

fn pad(a: Pad) -> Input {
    let mut i = Input::default();
    i.pad.press(a);
    i
}

/// A frame's keys as the classic view reads them.
fn press(hunt: &mut Hunt, input: &Input) -> bool {
    let prompt = hunt.show_exit();
    if input.pressed(KeyCode::Escape) || input.pad.pressed(Pad::Exit) {
        hunt.press_escape();
    }
    prompt_keys(hunt, input, prompt, true)
}

fn run(area: &Area, hunt: &mut Hunt, ms: i32) {
    for _ in 0..ms / 10 {
        hunt.tick(area, &[], &HuntInput::default(), 10, &mut Vec::new());
    }
}

#[test]
fn the_classic_death_prompts_at_6_s_and_goes_to_the_menu_by_itself_at_12() {
    for from_menu in [true, false] {
        let dir = Dir::new(if from_menu { "death" } else { "death-cli" });
        let (_, mut hunt) = hunt();
        let mut flow = Flow::new(dir.books());
        die(&mut hunt, 100);
        assert!(!hunt.show_exit(), "the death camera first");
        assert_eq!(flow.after_ticks(&mut hunt, false, from_menu), None);
        die(&mut hunt, 6_001);
        assert!(hunt.show_exit());
        assert!(flow.screens.dialog().is_none(), "the original prompt only");
        // Escape and Select cannot close it while dead, and nothing happens
        // until the end.
        for i in [key(KeyCode::Escape), pad(Pad::Exit), Input::default()] {
            assert!(!press(&mut hunt, &i));
            assert!(hunt.show_exit());
            assert_eq!(flow.after_ticks(&mut hunt, false, from_menu), None);
        }
        assert!(!hunt.finished() && dir.record() == Record::default());
        die(&mut hunt, 12_001);
        let step = if from_menu { Step::Over } else { Step::Restart };
        assert_eq!(flow.after_ticks(&mut hunt, false, from_menu), Some(step));
        assert_eq!(flow.done, from_menu);
        let r = dir.record();
        assert_eq!((r.deploys_on("AREA1"), r.deaths_on("AREA1")), (1, 1));
        assert!(!dir.saved(), "a death banks nothing");
    }
}

#[test]
fn the_classic_leave_flow_counts_down_saves_and_returns() {
    for yes in [key(KeyCode::KeyY), key(KeyCode::Enter), pad(Pad::Jump)] {
        let dir = Dir::new("leave");
        let (area, mut hunt) = hunt();
        let mut flow = Flow::new(dir.books());
        press(&mut hunt, &key(KeyCode::Escape));
        assert!(hunt.show_exit() && !hunt.paused);
        assert_eq!(flow.after_ticks(&mut hunt, false, true), None);
        assert!(flow.screens.dialog().is_none(), "no field menu");
        press(&mut hunt, &yes);
        assert!(!hunt.show_exit());
        run(&area, &mut hunt, 3_900);
        assert_eq!(flow.after_ticks(&mut hunt, false, true), None);
        assert!(!dir.saved());
        run(&area, &mut hunt, 200);
        assert_eq!(hunt.outcome(), Some(Outcome::Exited));
        assert_eq!(flow.after_ticks(&mut hunt, false, true), Some(Step::Over));
        assert!(flow.done && dir.saved());
        assert_eq!(dir.record().hunts_on("AREA1"), 1);
        // The next frames add nothing.
        assert_eq!(flow.after_ticks(&mut hunt, false, true), None);
        drop(flow);
        assert_eq!(dir.record().deploys_on("AREA1"), 1);
    }
}

#[test]
fn the_classic_prompt_and_pause_keys_are_unchanged() {
    let (_, mut hunt) = hunt();
    // No: N, the pad's B, Escape again.
    for no in [key(KeyCode::KeyN), pad(Pad::FireMode), key(KeyCode::Escape)] {
        press(&mut hunt, &key(KeyCode::Escape));
        assert!(hunt.show_exit());
        press(&mut hunt, &no);
        assert!(!hunt.show_exit());
    }
    // Restart: R or the pad's Y, only with the prompt up.
    for again in [key(KeyCode::KeyR), pad(Pad::NextWeapon)] {
        assert!(!press(&mut hunt, &again));
        press(&mut hunt, &key(KeyCode::Escape));
        assert!(press(&mut hunt, &again));
        hunt.resume();
    }
    // The pad's A answers only the prompt.
    press(&mut hunt, &pad(Pad::Jump));
    assert!(hunt.evacuation_seconds().is_none());
    // Pause: Start, Pause, P; Escape and Select only unpause.
    for pause in [pad(Pad::Pause), key(KeyCode::Pause), key(KeyCode::KeyP)] {
        press(&mut hunt, &pause);
        assert!(hunt.paused);
        press(&mut hunt, &pause);
        assert!(!hunt.paused);
    }
    for unpause in [key(KeyCode::Escape), pad(Pad::Exit)] {
        press(&mut hunt, &key(KeyCode::Pause));
        press(&mut hunt, &unpause);
        assert!(!hunt.paused && !hunt.show_exit());
    }
}

#[test]
fn a_classic_restart_records_the_hunt_given_up_and_saves_nothing() {
    for dead in [false, true] {
        let dir = Dir::new(if dead { "restart-dead" } else { "restart" });
        let (_, mut hunt) = hunt();
        let mut flow = Flow::new(dir.books());
        let shot = hunt.tally.fire(0);
        hunt.tally.hit(0, shot);
        if dead {
            die(&mut hunt, 6_500);
        }
        assert_eq!(flow.restart(&mut hunt), Step::Restart);
        let r = dir.record();
        assert_eq!(
            (r.deploys_on("AREA1"), r.deaths_on("AREA1")),
            (1, usize::from(dead))
        );
        assert_eq!(r.shots_with("rifle"), (1, 1));
        assert_eq!(r.hunts_on("AREA1"), 0);
        assert!(!dir.saved(), "no points or trophies");
        // Asking again before the new hunt is made adds nothing.
        flow.restart(&mut hunt);
        assert_eq!(dir.record().deploys_on("AREA1"), 1);
    }
}

#[test]
fn a_save_that_failed_is_kept_past_the_hunt_and_written_once_when_it_can_be() {
    let dir = Dir::new("failed");
    let (area, mut hunt) = hunt();
    let mut flow = Flow::new(dir.books());
    // The save's place is taken: the classic flow leaves at once, as ever,
    // with the notice up.
    std::fs::create_dir(dir.0.join("trophy00.sav")).expect("in the way");
    hunt.leave_now();
    run(&area, &mut hunt, 4_100);
    assert_eq!(
        flow.after_ticks(&mut hunt, false, true),
        Some(Step::Over),
        "play goes on"
    );
    assert!(flow.screens.dialog().is_none());
    assert!(lock(&dir.1).failing());
    assert!(!dir.saved() && dir.record() == Record::default());
    // The hunt closes, still unable to write: nothing is dropped.
    drop(flow);
    assert!(lock(&dir.1).failing());
    assert_eq!(lock(&dir.1).rooms_in(&dir.0).len(), 1);
    // The retries come every few seconds.
    let mut retry = Retry::default();
    std::fs::remove_dir(dir.0.join("trophy00.sav")).expect("cleared");
    retry.tick(4.0, &dir.1);
    assert!(!dir.saved(), "not yet");
    retry.tick(1.5, &dir.1);
    assert!(dir.saved() && !lock(&dir.1).failing());
    retry.tick(60.0, &dir.1);
    assert_eq!(dir.record().deploys_on("AREA1"), 1);
    assert_eq!(dir.record().hunts_on("AREA1"), 1);
}

/// The classic flow is the one a player has unless DHC OS is turned on.
#[test]
fn the_terminal_screens_are_off_by_default() {
    assert!(!crate::menu::terminal_look(&PcSettings::default()));
}

/// A game without the phone's buttons had no way to answer the original
/// prompt by touch: its hint bar's entries answer taps.
#[test]
fn the_classic_prompt_answers_taps_on_its_hints() {
    let targets = exit_targets(1280.0, 440.0, 1.0, &[60.0, 80.0, 70.0]);
    let at = |i: usize| {
        let (x, y, w, h) = targets[i];
        (x + w / 2.0, y + h / 2.0)
    };
    assert!(targets.windows(2).all(|t| t[0].0 + t[0].2 <= t[1].0 + 0.01));
    let order = |e: Vec<(&str, &str, Answer)>| e.into_iter().map(|e| e.2).collect::<Vec<_>>();
    let bar = order(bar_entries(false, false, true));
    let hexes = order(hex_entries(false, false, true));
    assert_eq!(answer_at(&targets, &bar, (5.0, 5.0)), None);
    for (i, a) in [Answer::Leave, Answer::Restart, Answer::Resume]
        .into_iter()
        .enumerate()
    {
        assert_eq!(answer_at(&targets, &bar, at(i)), Some(a));
    }
    // The phone's hexagons are restart, resume, escape.
    assert_eq!(answer_at(&targets, &hexes, at(1)), Some(Answer::Resume));
    // Alive, the answers are the keys' ones.
    let (area, mut hunt) = hunt();
    hunt.press_escape();
    assert!(!answer(&mut hunt, Answer::Resume));
    assert!(!hunt.show_exit(), "resumed");
    hunt.press_escape();
    assert!(answer(&mut hunt, Answer::Restart));
    assert!(!answer(&mut hunt, Answer::Leave));
    run(&area, &mut hunt, 4_100);
    assert_eq!(hunt.outcome(), Some(Outcome::Exited));
}

/// What was Resume does nothing for a dead hunter, whom it left on the
/// prompt: it now ends the hunt at once, for the main menu (a new hunt
/// without one), recording the death once and banking nothing.
#[test]
fn no_on_the_death_prompt_leaves_for_the_menu() {
    let ways: [fn(&mut Hunt); 3] = [
        |h| {
            press(h, &key(KeyCode::KeyN));
        },
        |h| {
            press(h, &pad(Pad::FireMode));
        },
        // A tap or a click on the entry.
        |h| assert!(!answer(h, Answer::Resume)),
    ];
    for (way, from_menu) in ways.iter().flat_map(|w| [(w, true), (w, false)]) {
        let dir = Dir::new("no-dead");
        let (area, mut hunt) = hunt();
        let mut flow = Flow::new(dir.books());
        // Before the prompt is due, it does nothing.
        die(&mut hunt, 100);
        way(&mut hunt);
        run(&area, &mut hunt, 100);
        assert_eq!(flow.after_ticks(&mut hunt, false, from_menu), None);
        die(&mut hunt, 6_001);
        way(&mut hunt);
        run(&area, &mut hunt, 10);
        let step = if from_menu { Step::Over } else { Step::Restart };
        assert_eq!(flow.after_ticks(&mut hunt, false, from_menu), Some(step));
        // Nothing more on the frames after (without a menu the view has
        // made a new hunt by then), or on closing.
        if from_menu {
            assert_eq!(flow.after_ticks(&mut hunt, false, from_menu), None);
        }
        drop(flow);
        let r = dir.record();
        assert_eq!((r.deploys_on("AREA1"), r.deaths_on("AREA1")), (1, 1));
        assert!(!dir.saved(), "no points or trophies");
    }
}

#[test]
fn only_a_dead_hunters_no_is_renamed() {
    for from_menu in [true, false] {
        assert_eq!(no_labels(false, from_menu), ("Resume", "RESUME"));
    }
    assert_eq!(no_labels(true, true), ("Main menu", "MENU"));
    assert_eq!(no_labels(true, false), ("New hunt", "AGAIN"));
}

/// Every label on the prompt says what its answer does. In a hunt started
/// without a menu a death can only start a new one, where one entry still
/// read Leave: one "New hunt" entry names every key that gives it.
#[test]
fn a_death_without_a_menu_offers_only_a_new_hunt() {
    for (with_pad, keys) in [(false, "Y / R / N"), (true, "A / Y / B")] {
        assert_eq!(
            bar_entries(with_pad, true, false),
            [(keys, "New hunt", Answer::Resume)]
        );
        assert_eq!(
            hex_entries(with_pad, true, false),
            [("AGAIN", keys, Answer::Resume)]
        );
    }
    // Each key named does give a new hunt, and records the death once.
    let named = [
        key(KeyCode::KeyY),
        key(KeyCode::KeyR),
        key(KeyCode::KeyN),
        key(KeyCode::Enter),
        pad(Pad::Jump),
        pad(Pad::NextWeapon),
        pad(Pad::FireMode),
    ];
    for input in named {
        let dir = Dir::new("again");
        let (area, mut hunt) = hunt();
        let mut flow = Flow::new(dir.books());
        die(&mut hunt, 6_001);
        let step = if press(&mut hunt, &input) {
            flow.restart(&mut hunt)
        } else {
            run(&area, &mut hunt, 10);
            flow.after_ticks(&mut hunt, false, false).expect("an end")
        };
        assert_eq!(step, Step::Restart);
        drop(flow);
        assert_eq!(dir.record().deaths_on("AREA1"), 1);
        assert!(!dir.saved(), "no points or trophies");
    }
    // The tap on the entry too.
    let (area, mut hunt) = hunt();
    die(&mut hunt, 6_001);
    let targets = exit_targets(1280.0, 440.0, 1.0, &[120.0]);
    let (x, y, w, h) = targets[0];
    assert!((x + w / 2.0 - 640.0).abs() < 1.0, "centred");
    let tapped = answer_at(&targets, &[Answer::Resume], (x + w / 2.0, y + h / 2.0));
    assert!(!answer(&mut hunt, tapped.expect("on it")));
    run(&area, &mut hunt, 10);
    assert_eq!(hunt.outcome(), Some(Outcome::Died));
}

/// Alive, and over a death with a menu to go to, the three entries are as
/// they were.
#[test]
fn the_other_prompts_keep_their_three_entries() {
    use Answer::{Leave, Restart, Resume};
    for from_menu in [true, false] {
        assert_eq!(
            bar_entries(false, false, from_menu),
            [
                ("Y", "Leave", Leave),
                ("R", "Restart", Restart),
                ("N", "Resume", Resume)
            ]
        );
        assert_eq!(
            bar_entries(true, false, from_menu),
            [
                ("A", "Leave", Leave),
                ("Y", "Restart", Restart),
                ("B", "Resume", Resume)
            ]
        );
        assert_eq!(
            hex_entries(false, false, from_menu),
            [
                ("RESTART", "R", Restart),
                ("RESUME", "N", Resume),
                ("ESCAPE!", "Y", Leave)
            ]
        );
    }
    assert_eq!(
        bar_entries(false, true, true),
        [
            ("Y", "Leave", Leave),
            ("R", "Restart", Restart),
            ("N", "Main menu", Resume)
        ]
    );
    assert_eq!(
        hex_entries(true, true, true),
        [
            ("RESTART", "Y", Restart),
            ("MENU", "B", Resume),
            ("ESCAPE!", "A", Leave)
        ]
    );
}

/// What the pause hint claims: Escape and Select only resume a paused hunt,
/// and leave the trophy room.
#[test]
fn escape_from_a_pause_resumes_a_hunt_and_leaves_the_trophy_room() {
    for escape in [key(KeyCode::Escape), pad(Pad::Exit)] {
        for trophy in [false, true] {
            let (_, mut hunt) = hunt();
            hunt.opts.trophy = trophy;
            press(&mut hunt, &key(KeyCode::Pause));
            assert!(hunt.paused);
            press(&mut hunt, &escape);
            assert!(!hunt.show_exit());
            assert_eq!(hunt.outcome(), trophy.then_some(Outcome::Exited));
            assert_eq!(hunt.paused, trophy);
        }
    }
}

/// The settings over a hunt change the hunt's save in memory (the hunter's
/// options as the screen left them); the hunt's own end writes it, so the
/// changes survive in the completed hunt's file.
#[test]
fn a_mid_hunt_settings_change_survives_the_completed_hunts_save() {
    for dhc in [false, true] {
        let dir = Dir::new("settings-kept");
        let (area, mut hunt) = hunt();
        let mut flow = Flow::new(dir.books());
        let before = hunt.room.options;
        // What `HuntView::apply_settings` does with the screen's copy.
        hunt.room.options.sys = 1 - before.sys;
        hunt.room.options.brightness = before.brightness - 40;
        hunt.room.options.keys.fire = before.keys.jump;
        let changed = hunt.room.options;
        assert_ne!(changed, before);
        hunt.leave_now();
        run(&area, &mut hunt, 4_100);
        assert_eq!(hunt.outcome(), Some(Outcome::Exited));
        // The original ending is over at once; DHC OS shows its recap.
        assert_eq!(flow.after_ticks(&mut hunt, dhc, true).is_some(), !dhc);
        assert!(dir.saved());
        let saved = c2_formats::sav::parse(&std::fs::read(dir.0.join("trophy00.sav")).unwrap())
            .expect("a save");
        assert_eq!(saved.options, changed, "dhc {dhc}");
    }
}

/// OPTIONS belongs to the view (it opens the screen, the hunt does not
/// change) and the original prompt's own entries are as they were.
#[test]
fn the_settings_answer_changes_nothing_in_the_hunt() {
    let (_, mut hunt) = hunt();
    hunt.press_escape();
    assert!(hunt.show_exit());
    assert!(!answer(&mut hunt, Answer::Settings));
    assert!(hunt.show_exit() && hunt.outcome().is_none());
    assert_eq!(hex_entries(false, false, true).len(), 3);
    assert_eq!(bar_entries(false, false, true).len(), 3);
}

/// The DHC OS menu here offers SETTINGS, last, and a new hunt keeps it.
#[test]
fn the_field_menu_offers_settings_on_the_pc() {
    use c2_core::dhc::hunt_end::{Choice, HuntScreens};
    let dir = Dir::new("settings-button");
    let (_, mut hunt) = hunt();
    let mut flow = Flow::new(dir.books());
    hunt.press_escape();
    assert_eq!(flow.after_ticks(&mut hunt, true, true), None);
    let buttons = |f: &Flow, h: &Hunt| -> Vec<Choice> {
        f.screens.buttons(h).iter().map(|b| b.choice).collect()
    };
    assert_eq!(buttons(&flow, &hunt).last(), Some(&Choice::Settings));
    flow.next_hunt();
    assert!(flow.screens.dialog().is_none());
    flow.after_ticks(&mut hunt, true, true);
    assert!(buttons(&flow, &hunt).contains(&Choice::Settings));
    // Without the flag, as the consoles run it, it is not there.
    flow.screens = HuntScreens::default();
    flow.after_ticks(&mut hunt, true, true);
    assert!(!buttons(&flow, &hunt).contains(&Choice::Settings));
}

/// The phone's menu has a fourth place, furthest right, on every screen
/// shape, for the OPTIONS hexagon; the first three do not move.
#[test]
fn the_options_hexagon_sits_furthest_right() {
    use crate::hunt_kit::HuntKit;
    for screen in [(1280, 720), (2400, 1080), (800, 480)] {
        let three = HuntKit::menu_places(screen, 3);
        let four = HuntKit::menu_places(screen, 4);
        assert_eq!(four[..3], three[..]);
        let right = four[3];
        assert!(four[..3].iter().all(|p| p.0 + p.2 <= right.0), "{screen:?}");
        assert!(
            right.0 + right.2 <= screen.0 as f32,
            "{screen:?}: on screen"
        );
    }
}

/// Online, a hunt left alive is saved first (`bank`) and its end held back
/// for the results; once the player leaves them the view must close, as it
/// does in the original look.
#[cfg(feature = "multiplayer")]
#[test]
fn a_session_hunt_already_saved_for_the_results_still_closes_in_both_looks() {
    for observer in [false, true] {
        for dhc in [false, true] {
            let dir = Dir::new("session-leave");
            let (area, mut hunt) = hunt();
            hunt.opts.session = true;
            hunt.opts.observer = observer;
            let mut flow = Flow::new(dir.books());
            hunt.leave_now();
            run(&area, &mut hunt, 4_100);
            assert_eq!(hunt.outcome(), Some(Outcome::Exited));
            // What `check_outcome` does while it holds for the results.
            flow.bank(&mut hunt);
            assert!(hunt.finished() && dir.saved() && !flow.done);
            // Enter: the hold is over.
            assert_eq!(
                flow.after_ticks(&mut hunt, dhc, true),
                Some(Step::Over),
                "observer {observer}, DHC OS {dhc}"
            );
            assert!(flow.done);
        }
    }
}
