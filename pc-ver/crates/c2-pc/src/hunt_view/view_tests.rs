//! A hunt's end through the real view, on the user's own game: the headless
//! tests cover the flow and the screens; this covers how the view joins them.
//! Draws nothing to a window. Needs `C2_ORIGINAL_DIR` and a GPU.

use super::*;
use crate::gpu::{Frame, Target};
use crate::scene::{render, Scene};
use c2_pad::Action as Pad;

const SIZE: (u32, u32) = (960, 540);

/// One frame as the app runs it, then drawn.
fn step(v: &mut HuntView, gpu: &Gpu, dt: f32, mut input: Input) {
    v.before_update(&mut input);
    v.update(gpu, dt, &input);
}

fn wait(v: &mut HuntView, gpu: &Gpu, seconds: f32) {
    for _ in 0..(seconds * 10.0) as usize {
        step(v, gpu, 0.1, Input::default());
    }
}

fn key(k: KeyCode) -> Input {
    let mut i = Input::default();
    i.key(k, true);
    i
}

/// Kills the first huntable animal that is still alive.
fn bag(v: &mut HuntView) {
    let k = v
        .hunt
        .herd
        .chars
        .iter()
        .position(|c| c.ai >= 10 && c.health > 0)
        .expect("a huntable animal");
    v.hunt.debug_bag(v.view.area(), k, &mut Vec::new());
}

/// Dead, the death camera already circling.
fn die(v: &mut HuntView) {
    v.hunt.health = 0;
    v.hunt.herd.demo_index = Some(0);
    v.hunt.death = Some(c2_core::game::DeathCam {
        body: 0,
        killer: None,
        time: 2,
        pos: v.hunt.camera().0,
        alpha: 0.0,
        beta: 0.0,
        base: 824.0,
        lift: 256.0,
        kind: 0,
    });
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR; set up as data/hunt-end"]
fn a_hunts_end_in_both_looks() {
    let Some(game) = std::env::var_os("C2_ORIGINAL_DIR").map(PathBuf::from) else {
        return;
    };
    let data = std::env::temp_dir().join(format!("c2-hunt-end-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    crate::save::isolate(data.clone());
    let (gpu, target) = Gpu::offscreen(SIZE).expect("a graphics adapter");
    let Target::Offscreen { texture } = &target else {
        panic!("an offscreen target");
    };
    let frame = Frame::new(&gpu, SIZE);
    let picture = texture.create_view(&Default::default());
    let load = |dhc: i32| {
        let setup = HuntSetup {
            map: game.join("HUNTDAT/AREAS/AREA1.MAP"),
            game_dir: game.clone(),
            time: TimeOfDay::Day,
            seed: Some(1),
            targets: c2_formats::bits::Bits::from(0x3fc00u128),
            weapons: 1,
            double_ammo: false,
            night_vision: false,
            flashlight: false,
            advanced_binoculars: false,
            scuba: false,
            observer: false,
            survival: None,
            hardcore: false,
            reg: 0,
            from_menu: true,
            pc: crate::settings::PcSettings {
                dhc_terminal: dhc,
                ..Default::default()
            },
        };
        let mut v = HuntView::load(&gpu, setup).expect("the hunt loads");
        v.audio = Audio::silent();
        v.screen = SIZE;
        v
    };

    // The original: no screen; the menu comes by itself after a death.
    let mut v = load(0);
    die(&mut v);
    wait(&mut v, &gpu, 8.0);
    assert!(v.hunt.show_exit() && !v.dialog_open() && !v.flow.done);
    assert!(!v.free_cursor());
    render(&gpu, &mut v, &picture, &frame);
    wait(&mut v, &gpu, 6.0);
    assert!(v.flow.done && v.next().is_some(), "back to the menu");
    // Its prompt's R restarts, keeping the view as it was.
    let mut v = load(0);
    v.run = true;
    step(&mut v, &gpu, 0.1, key(KeyCode::Escape));
    assert!(v.hunt.show_exit() && !v.dialog_open());
    let seed = v.seed;
    step(&mut v, &gpu, 0.1, key(KeyCode::KeyR));
    assert!(v.seed != seed && v.run && !v.hunt.show_exit());

    // DHC OS: a hunt left alive is saved, then Try again keeps it.
    let mut v = load(1);
    bag(&mut v);
    let score = v.hunt.room.score;
    assert!(score > 0);
    step(&mut v, &gpu, 0.1, key(KeyCode::Escape));
    assert!(v.dialog_open() && v.free_cursor(), "the field menu");
    wait(&mut v, &gpu, 1.0);
    render(&gpu, &mut v, &picture, &frame);
    step(&mut v, &gpu, 0.1, key(KeyCode::KeyY));
    wait(&mut v, &gpu, 6.0);
    assert!(v.dialog_open() && !v.flow.done, "the recap");
    assert_eq!(crate::save::load(&game, 0).score, score);
    render(&gpu, &mut v, &picture, &frame);
    v.run = true;
    v.message = Some(("old".into(), 5.0));
    let mut y = Input::default();
    y.pad.press(Pad::NextWeapon);
    step(&mut v, &gpu, 0.1, y);
    assert!(!v.dialog_open() && !v.hunt.finished(), "a new hunt");
    assert_eq!(v.hunt.room.score, score);
    assert!(!v.run && v.message.is_none() && v.kill.is_none());
    // A death waits; Retry is a new hunt without the lost points.
    bag(&mut v);
    die(&mut v);
    wait(&mut v, &gpu, 20.0);
    assert!(v.dialog_open() && !v.flow.done, "the recap stays");
    render(&gpu, &mut v, &picture, &frame);
    step(&mut v, &gpu, 0.1, key(KeyCode::Enter));
    assert!(!v.dialog_open() && v.hunt.death.is_none());
    assert_eq!(v.hunt.room.score, score);
    let record = crate::save::load_record(0);
    assert_eq!(record.hunts_on("AREA1"), 1);
    assert_eq!(record.deaths_on("AREA1"), 2);
    // Exit to menu.
    die(&mut v);
    wait(&mut v, &gpu, 8.0);
    step(&mut v, &gpu, 0.1, key(KeyCode::Escape));
    assert!(v.flow.done && v.next().is_some());
    std::fs::remove_dir_all(data).expect("cleanup");
}
