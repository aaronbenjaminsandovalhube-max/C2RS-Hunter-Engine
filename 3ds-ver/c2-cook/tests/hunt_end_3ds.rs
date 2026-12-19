//! The 3DS app's end of a hunt on the host: the original prompt's rules (DHC
//! OS off, `classic_end.rs`) and the DHC OS screens' layout
//! (`debrief/scene.rs`) over the shared screens. With `C2_3DS_SHOTS=DIR`
//! each screen is also written as a PPM picture, both 3DS screens stacked.
#![allow(clippy::expect_used)]

#[path = "../../c2-3ds/src/classic_end.rs"]
mod classic_end;
#[path = "../../c2-3ds/src/debrief/scene.rs"]
mod scene;

use c2_core::area::Area;
use c2_core::dhc::hunt_end::console::Books;
use c2_core::dhc::hunt_end::{countdown, Buttons, Choice, HuntScreens, Page, ARM_MS, BLINK_MS};
use c2_core::dino::Herd;
use c2_core::game::{
    DeathCam, Ending, Hunt, HuntInput, HuntKind, HuntOptions, HuntSummary, SummaryKill, TrophyFate,
    WeaponAnims, Weapons,
};
use c2_core::player::Player;
use c2_core::rng::MsRand;
use c2_formats::bits::Bits;
use c2_formats::sav::{Save, TrophyItem};
use classic_end::End;
use scene::{Ink, Item, Scene};

fn hunt() -> (Area, Hunt) {
    let area = Area::flat(10);
    let player = Player::new(&area, (500, 500));
    let weapons = Weapons::new(Vec::new(), Vec::<WeaponAnims>::new(), Bits::NONE, false);
    let save = Save {
        player_name_raw: [0; 128],
        reg_number: 0,
        score: 0,
        rank: 0,
        last: Default::default(),
        total: Default::default(),
        bodies: [TrophyItem::default(); 24],
        options: Default::default(),
    };
    let hunt = Hunt::new(
        &area,
        player,
        Herd::default(),
        weapons,
        MsRand::new(5),
        HuntOptions::default(),
        save,
    );
    (area, hunt)
}

/// A hunter dead for `ms`, the death camera on.
fn die(hunt: &mut Hunt, ms: i32) {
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

fn run(area: &Area, hunt: &mut Hunt, ms: u32) {
    for _ in 0..ms / 10 {
        hunt.tick(area, &[], &HuntInput::default(), 10, &mut Vec::new());
    }
}

/// What the record calls the hunt.
fn books() -> Books {
    Books {
        map: "AREA1".into(),
        area: "Delta".into(),
        weapons: Vec::new(),
    }
}

/// Nothing earned by a dead hunter is kept: the record's lines are taken
/// once, with the death, and there is no save.
fn dies_once(hunt: &mut Hunt) {
    let kept = classic_end::keep(hunt, End::Died, &books());
    assert!(kept.room.is_none(), "no points or trophies");
    let lines = kept.lines.expect("the record's lines");
    assert!(lines.deploy.is_some_and(|d| d.died), "a death");
    assert!(lines.hunt.is_none(), "not a hunt left alive");
    let again = classic_end::keep(hunt, End::Died, &books());
    assert!(again.lines.is_none(), "once");
}

/// A and B did nothing on the prompt a death raises by itself, and the menu
/// came only 12 s after the death. B, which was "no", now leaves for the
/// main menu at once, as does A, and as START then either did.
#[test]
fn dhc_off_either_answer_leaves_the_death_prompt_for_the_menu() {
    for (confirm, cancel) in [(true, false), (false, true)] {
        // Raised by the death, or with START as well.
        for start in [false, true] {
            // The death camera off raises it at once; paused or not.
            for (ms, anim, paused) in [(6_500, true, false), (100, false, true)] {
                let (area, mut hunt) = hunt();
                hunt.opts.death_anim = anim;
                die(&mut hunt, ms);
                assert!(hunt.show_exit(), "the prompt shows by itself");
                if start {
                    hunt.press_escape();
                }
                hunt.paused = paused;
                classic_end::answer(&mut hunt, confirm, cancel);
                run(&area, &mut hunt, 10);
                assert_eq!(classic_end::end(&hunt, false), Some(End::Died));
                dies_once(&mut hunt);
            }
        }
    }
}

#[test]
fn dhc_off_the_death_keeps_its_timing_and_restart() {
    let (area, mut hunt) = hunt();
    // Before the prompt is due, the buttons (they also look about) do nothing.
    die(&mut hunt, 100);
    classic_end::answer(&mut hunt, true, true);
    run(&area, &mut hunt, 100);
    assert!(!hunt.show_exit());
    assert_eq!(classic_end::end(&hunt, false), None);
    // At the prompt Y or X starts again.
    die(&mut hunt, 6_500);
    assert_eq!(classic_end::end(&hunt, true), Some(End::Restart));
    // Left alone, the hunt returns to the menu 12 s after the death.
    die(&mut hunt, 11_900);
    assert_eq!(classic_end::end(&hunt, false), None);
    die(&mut hunt, 12_001);
    assert_eq!(classic_end::end(&hunt, false), Some(End::Died));
}

/// The bottom screen's way to the main menu over a dead hunter, and nowhere
/// else.
#[test]
fn dhc_off_a_tap_answers_the_death_prompt_only() {
    let [x, y, w, h] = classic_end::MENU_BUTTON;
    assert!(
        x >= 72.0 && x + w <= 248.0 && y >= 0.0 && y + h <= 176.0,
        "on the map"
    );
    assert!(h >= 32.0, "big enough for a finger");
    let on = (x + w / 2.0, y + h / 2.0);
    let (area, mut hunt) = hunt();
    // Alive, the map keeps its taps, asked to leave or not.
    assert!(!classic_end::menu_tap(&hunt, on.0, on.1));
    hunt.press_escape();
    assert!(!classic_end::menu_tap(&hunt, on.0, on.1));
    // Dead, from the prompt's coming up.
    hunt.exit_prompt = false;
    die(&mut hunt, 100);
    assert!(!classic_end::menu_tap(&hunt, on.0, on.1), "no prompt yet");
    die(&mut hunt, 6_500);
    assert!(classic_end::menu_tap(&hunt, on.0, on.1));
    assert!(!classic_end::menu_tap(&hunt, x - 1.0, on.1));
    // The tap answers as B does.
    classic_end::answer(&mut hunt, false, true);
    run(&area, &mut hunt, 10);
    assert_eq!(classic_end::end(&hunt, false), Some(End::Died));
    dies_once(&mut hunt);
}

#[test]
fn dhc_off_the_prompts_name_what_the_buttons_do() {
    let (_, mut hunt) = hunt();
    hunt.press_escape();
    assert_eq!(classic_end::prompt_lines(&hunt)[1], "A = yes   B = no");
    assert_eq!(
        classic_end::status(&hunt),
        Some("Leave? A yes, B no, Y restart")
    );
    die(&mut hunt, 6_500);
    for line in classic_end::prompt_lines(&hunt) {
        assert!(!line.contains("B = no"), "{line}");
        assert!(line.len() <= 50, "{line}");
    }
    assert_eq!(
        classic_end::prompt_lines(&hunt)[1],
        "A = yes   B = main menu"
    );
    let status = classic_end::status(&hunt).expect("under the map");
    // The width under the map: 22 characters.
    assert!(status.contains("menu") && status.len() <= 22, "{status}");
}

/// What the end of a hunt writes, and what the title then says: never
/// "saved" for a save that waits.
#[test]
fn dhc_off_a_hunts_end_is_written_and_truthfully_said() {
    for (end, saved, said) in [
        (End::Left, true, Some("Saved. Score 40")),
        (End::Left, false, Some("Not saved yet. Score 40")),
        (End::Died, true, Some("You died. Nothing was saved.")),
        (End::Died, false, Some("You died. Nothing was saved.")),
        (End::Survival, false, Some("Survived to wave 0, 0 kills")),
        (End::Restart, false, None),
    ] {
        let (_, mut hunt) = hunt();
        hunt.room.score = 40;
        let mut written = None;
        let note = classic_end::keep(&mut hunt, end, &books()).write(|room, lines| {
            written = Some((room.map(|r| r.score), lines.is_some()));
            saved
        });
        assert_eq!(note.as_deref(), said);
        // Only a hunt left alive writes its save.
        let room = (end == End::Left).then_some(40);
        assert_eq!(written, Some((room, true)), "{end:?}");
    }
}

#[test]
fn dhc_off_the_living_prompt_leaves_after_four_seconds() {
    let (area, mut hunt) = hunt();
    assert_eq!(classic_end::end(&hunt, true), None, "no prompt, no restart");
    hunt.press_escape();
    classic_end::answer(&mut hunt, false, true);
    assert!(!hunt.show_exit(), "B resumes");
    hunt.press_escape();
    assert_eq!(classic_end::end(&hunt, true), Some(End::Restart));
    classic_end::answer(&mut hunt, true, false);
    run(&area, &mut hunt, 3_900);
    assert_eq!(classic_end::end(&hunt, false), None);
    run(&area, &mut hunt, 200);
    assert_eq!(classic_end::end(&hunt, false), Some(End::Left));
}

#[test]
fn dhc_off_the_trophy_room_leaves_at_once_and_never_restarts() {
    let (_, mut hunt) = hunt();
    hunt.opts.trophy = true;
    hunt.exit_prompt = true;
    assert_eq!(classic_end::end(&hunt, true), None);
    hunt.press_escape();
    assert_eq!(classic_end::end(&hunt, false), Some(End::Left));
}

// ---- DHC OS --------------------------------------------------------------

/// An item's box: x, y, width, height.
fn boxed(item: &Item) -> [f32; 4] {
    match item {
        Item::Fill(r, _) | Item::Frame(r, ..) => *r,
        Item::Text {
            x, y, scale, text, ..
        } => {
            let k = 8.0 * f32::from(*scale);
            [*x, *y, text.chars().count() as f32 * k, k]
        }
    }
}

fn texts(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect()
}

/// Everything on its screen, and no text over another.
fn fits(name: &str, items: &[Item], screen: [f32; 2]) {
    let mut seen: Vec<([f32; 4], &Item)> = Vec::new();
    for item in items {
        let [x, y, w, h] = boxed(item);
        assert!(
            x >= 0.0 && y >= 0.0 && x + w <= screen[0] && y + h <= screen[1],
            "{name}: off the screen: {item:?}"
        );
        if matches!(item, Item::Text { .. }) {
            for (o, other) in &seen {
                let apart = x + w <= o[0] || o[0] + o[2] <= x || y + h <= o[1] || o[1] + o[3] <= y;
                assert!(apart, "{name}: {item:?} over {other:?}");
            }
            seen.push(([x, y, w, h], item));
        }
    }
}

/// The open screen as the app builds it.
fn open(screens: &HuntScreens, hunt: &Hunt) -> Scene {
    let d = screens.dialog().expect("a screen");
    let buttons = screens.buttons(hunt);
    let recap = match d.page() {
        Page::Recap { summary, .. } => Some(summary.recap()),
        _ => None,
    };
    scene::scene(&scene::View {
        page: d.page(),
        focus: d.focused(&buttons),
        buttons: &buttons,
        text: screens.text(hunt),
        recap: recap.as_ref(),
        first: d.first_row(scene::ROWS),
        bright: d.blink_bright(),
        time: "NIGHT",
    })
}

fn check(name: &str, screens: &HuntScreens, hunt: &Hunt) -> Scene {
    let s = open(screens, hunt);
    fits(name, &s.top, scene::TOP);
    fits(name, &s.bottom, scene::BOTTOM);
    // One target a button, big enough for a finger, none over another.
    let d = screens.dialog().expect("a screen");
    let buttons = screens.buttons(hunt);
    let t = scene::targets(d.page(), &buttons);
    assert_eq!(t.buttons.len(), buttons.len(), "{name}");
    for (i, (choice, [x, y, w, h])) in t.buttons.iter().enumerate() {
        assert_eq!(*choice, buttons[i].choice);
        assert!(*w >= 120.0 && *h >= 44.0, "{name}: {choice:?}");
        assert!(*x >= 0.0 && *y >= 0.0 && x + w <= 320.0 && y + h <= 240.0);
        for (_, o) in &t.buttons[i + 1..] {
            assert!(
                x + w <= o[0] || o[0] + o[2] <= *x || y + h <= o[1] || o[1] + o[3] <= *y,
                "{name}: targets overlap"
            );
        }
        if let Some([_, ly, _, lh]) = t.list {
            assert!(*y >= ly + lh, "{name}: a button over the list");
        }
        let label = buttons[i].label;
        assert!(texts(&s.bottom).contains(&label), "{name}: {label}");
    }
    // The canvas takes 8192 vertices of text a frame, six a letter, the
    // pause's figures (about 300 letters) among them.
    let letters: usize = texts(&s.top)
        .iter()
        .chain(&texts(&s.bottom))
        .map(|t| t.chars().count())
        .sum();
    assert!((letters + 400) * 6 <= 8192, "{name}: {letters} letters");
    shot(name, &s);
    s
}

/// Writes both screens, one over the other, when asked for pictures.
fn shot(name: &str, s: &Scene) {
    let Ok(dir) = std::env::var("C2_3DS_SHOTS") else {
        return;
    };
    let rgb = |ink: Ink| match ink {
        Ink::Back => [1u8, 6, 3],
        Ink::Line => [18, 64, 31],
        Ink::Bright => [147, 255, 190],
        Ink::Mid => [84, 217, 138],
        Ink::Low => [43, 148, 87],
        Ink::Amber => [255, 194, 71],
        Ink::AmberDim => [168, 128, 47],
        Ink::Red => [255, 95, 95],
    };
    let (w, h) = (400usize, 484usize);
    let mut px = vec![[60u8, 60, 60]; w * h];
    let mut fill = |r: [f32; 4], dx: usize, dy: usize, c: [u8; 3]| {
        for y in r[1] as usize..(r[1] + r[3]) as usize {
            for x in r[0] as usize..(r[0] + r[2]) as usize {
                if x + dx < w && y + dy < h {
                    px[(y + dy) * w + x + dx] = c;
                }
            }
        }
    };
    for (items, dx, dy) in [(&s.top, 0, 0), (&s.bottom, 40, 244)] {
        for item in items {
            match item {
                Item::Fill(r, ink) => fill(*r, dx, dy, rgb(*ink)),
                Item::Frame(r, inner, line) => {
                    fill(*r, dx, dy, rgb(*line));
                    let r = [r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0];
                    fill(r, dx, dy, rgb(*inner));
                }
                Item::Text {
                    x,
                    y,
                    scale,
                    ink,
                    text,
                } => {
                    let k = f32::from(*scale);
                    for (i, ch) in text.chars().enumerate() {
                        let code = u32::from(ch) as usize;
                        let Some(glyph) = font8x8::legacy::BASIC_LEGACY.get(code) else {
                            continue;
                        };
                        for (row, bits) in glyph.iter().enumerate() {
                            for col in 0..8 {
                                if bits & (1 << col) != 0 {
                                    let gx = x + (i * 8 + col) as f32 * k;
                                    let gy = y + row as f32 * k;
                                    fill([gx, gy, k, k], dx, dy, rgb(*ink));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    out.extend(px.iter().flatten());
    std::fs::create_dir_all(&dir).expect("shots folder");
    std::fs::write(format!("{dir}/{name}.ppm"), out).expect("shot");
}

#[test]
fn the_field_menu_and_its_questions_fit() {
    let (_, mut hunt) = hunt();
    let mut screens = HuntScreens::default();
    screens.rows = scene::ROWS;
    screens.touch = true;
    hunt.press_escape();
    screens.watch(&mut hunt);
    let s = check("menu", &screens, &hunt);
    assert!(texts(&s.bottom).contains(&"PAUSE"));
    assert!(texts(&s.bottom).contains(&">"), "the focus has a mark");
    assert!(texts(&s.top)
        .iter()
        .any(|t| t.starts_with("LINK LIVE: ANIMALS")));
    screens.step(ARM_MS, false);
    screens.input(
        c2_core::dhc::hunt_end::Nav::Press(Choice::Restart),
        &mut hunt,
    );
    let s = check("confirm", &screens, &hunt);
    assert!(texts(&s.top).contains(&"DISCARD THIS HUNT?"));
    // Paused, with the longest question's words.
    hunt.toggle_pause();
    hunt.opts.observer = false;
    screens.save_failed(
        "Could not write trophy05-averylongpacknamethatgoesonandon.sav: it is there but is not a \
         readable save"
            .into(),
        true,
    );
    let s = check("save-failed", &screens, &hunt);
    assert!(texts(&s.top).contains(&"HUNT NOT SAVED"));
    screens.step(ARM_MS, false);
    screens.input(
        c2_core::dhc::hunt_end::Nav::Press(Choice::DropSave),
        &mut hunt,
    );
    check("confirm-drop", &screens, &hunt);
}

#[test]
fn the_countdown_banner_fits() {
    let (_, mut hunt) = hunt();
    hunt.leave_now();
    let banner = scene::banner(&countdown(&hunt).expect("counting"));
    fits("banner", &banner, scene::TOP);
    assert!(texts(&banner).contains(&"5 seconds left"));
    shot(
        "banner",
        &Scene {
            top: banner,
            bottom: Vec::new(),
        },
    );
}

fn kill(i: usize) -> SummaryKill {
    SummaryKill {
        animal: if i.is_multiple_of(2) {
            "Parasaurolophus".into()
        } else {
            "A Very Long Modded Animal Name Indeed".into()
        },
        skin: if i.is_multiple_of(3) {
            "Swamp".into()
        } else {
            String::new()
        },
        weapon: "Double-barreled shotgun".into(),
        range: 142.0,
        points: 12_345,
        tranq: !i.is_multiple_of(2),
        off_target: !i.is_multiple_of(2),
        trophy: TrophyFate::Replaced(23),
    }
}

fn summary(ending: Ending, kind: HuntKind, kills: usize) -> HuntSummary {
    HuntSummary {
        ending,
        kind,
        area: "The Longest Area Name A Game Could Give".into(),
        kills: (0..kills).map(kill).collect(),
        shots: 999,
        seconds: 5_999,
        wave: 12,
        score: 0,
        best_score: 0,
        death: (ending == Ending::Died).then(|| c2_core::game::Death {
            kind: 0,
            killer: "A Very Long Modded Animal Name Indeed".into(),
        }),
        account: 1_000_000,
        imperial: true,
        mission_unbanked: false,
    }
}

#[test]
fn every_recap_fits() {
    let (_, mut hunt) = hunt();
    for (name, ending, kind, kills) in [
        ("recap-success", Ending::Escaped, HuntKind::Hunt, 3),
        ("recap-success-many", Ending::Escaped, HuntKind::Hunt, 40),
        ("recap-success-none", Ending::Escaped, HuntKind::Hunt, 0),
        ("recap-died", Ending::Died, HuntKind::Hunt, 9),
        ("recap-died-none", Ending::Died, HuntKind::Hunt, 0),
        ("recap-forfeit", Ending::Forfeited, HuntKind::Hunt, 2),
        ("recap-survival", Ending::Escaped, HuntKind::Survival, 8),
        ("recap-survival-died", Ending::Died, HuntKind::Survival, 8),
    ] {
        let mut screens = HuntScreens::default();
        screens.rows = scene::ROWS;
        screens.show_recap(summary(ending, kind, kills), false);
        let s = check(name, &screens, &hunt);
        let again = if ending == Ending::Died {
            "RETRY"
        } else {
            "TRY AGAIN"
        };
        assert!(texts(&s.bottom).contains(&again), "{name}");
        assert!(texts(&s.bottom).contains(&"EXIT TO MENU"), "{name}");
        // The last rows are reached by scrolling.
        if kills > scene::ROWS {
            screens.input(c2_core::dhc::hunt_end::Nav::Scroll(1000), &mut hunt);
            let s = check(name, &screens, &hunt);
            let range = format!("{}-{kills} OF {kills}", kills - scene::ROWS + 1);
            assert!(texts(&s.bottom).contains(&range.as_str()), "{name}");
        }
    }
}

#[test]
fn the_vitals_line_blinks_and_stays_readable() {
    let (_, hunt) = hunt();
    let mut screens = HuntScreens::default();
    screens.rows = scene::ROWS;
    screens.show_recap(summary(Ending::Died, HuntKind::Hunt, 0), false);
    let ink = |screens: &HuntScreens| {
        open(screens, &hunt)
            .top
            .iter()
            .find_map(|i| match i {
                Item::Text { text, ink, .. } if text == "[!] connection failed, vitals offline" => {
                    Some(*ink)
                }
                _ => None,
            })
            .expect("always there")
    };
    assert_eq!(ink(&screens), Ink::Amber);
    screens.step(BLINK_MS, false);
    assert_eq!(ink(&screens), Ink::AmberDim);
    screens.step(BLINK_MS, false);
    assert_eq!(ink(&screens), Ink::Amber);
}

#[test]
fn long_words_are_cut_and_wrapped() {
    assert_eq!(scene::cut("abcdef", 6), "abcdef");
    assert_eq!(scene::cut("abcdefg", 6), "abcd..");
    assert_eq!(
        scene::wrap("aa bb cccccccc d", 5),
        ["aa bb", "ccccc", "ccc d"]
    );
    assert!(scene::wrap("", 5).is_empty());
}

#[test]
fn the_buttons_mean_what_the_screens_take() {
    let keys = scene::Keys {
        a: true,
        start: true,
        select: true,
        y: true,
        ..Default::default()
    };
    assert_eq!(
        scene::buttons(keys, false),
        Buttons {
            activate: true,
            menu: true,
            again: true,
            pause: true,
            ..Default::default()
        }
    );
    // L + SELECT stays the screenshot.
    assert!(!scene::buttons(keys, true).pause);
    // The Circle Pad presses once a push.
    let mut stick = scene::Stick::default();
    let mut push = |x, y| {
        let mut k = scene::Keys::default();
        stick.press(x, y, &mut k);
        (k.left, k.right, k.up, k.down)
    };
    assert_eq!(push(0.0, 1.0), (false, false, true, false));
    assert_eq!(push(0.0, 0.9), (false, false, false, false));
    assert_eq!(push(0.0, 0.0), (false, false, false, false));
    assert_eq!(push(-1.0, -0.7), (true, false, false, true));
}

#[test]
fn the_trophy_room_button_is_under_the_room_text() {
    assert!(scene::leave_room(160.0, 220.0));
    assert!(!scene::leave_room(160.0, 190.0));
    assert!(!scene::leave_room(20.0, 220.0));
}
