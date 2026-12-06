//! A hunt's end through the real view, on the user's own game: the headless
//! tests cover the flow and the screens; this covers how the view joins them.
//! Draws nothing to a window. Needs `C2_ORIGINAL_DIR` and a GPU.

use super::*;
use crate::gpu::{Frame, Target};
use crate::save_notice::SaveNotice;
use crate::scene::{render, render_with, Scene};
use c2_pad::Action as Pad;

pub(super) const SIZE: (u32, u32) = (960, 540);

/// One frame as the app runs it, then drawn.
pub(super) fn step(v: &mut HuntView, gpu: &Gpu, dt: f32, mut input: Input) {
    v.before_update(&mut input);
    v.update(gpu, dt, &input);
}

pub(super) fn wait(v: &mut HuntView, gpu: &Gpu, seconds: f32) {
    for _ in 0..(seconds * 10.0) as usize {
        step(v, gpu, 0.1, Input::default());
    }
}

pub(super) fn key(k: KeyCode) -> Input {
    let mut i = Input::default();
    i.key(k, true);
    i
}

/// Kills the first huntable animal that is still alive.
pub(super) fn bag(v: &mut HuntView) {
    let k = v
        .hunt
        .herd
        .chars
        .iter()
        .position(|c| c.ai >= 10 && c.health > 0)
        .expect("a huntable animal");
    v.hunt.debug_bag(v.view.area(), k, &mut Vec::new());
}

/// A point of the original prompt that gives `answer`.
fn point_on(v: &HuntView, answer: flow::Answer) -> Option<(f32, f32)> {
    (0..SIZE.1)
        .step_by(2)
        .flat_map(|y| (0..SIZE.0).step_by(2).map(move |x| (x as f32, y as f32)))
        .find(|&at| v.prompt_answer_at(at) == Some(answer))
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

/// A hunt on the game's first area with the DHC OS screens `dhc` (1: on),
/// for hunter 0, drawn at [`SIZE`].
pub(super) fn load_view(gpu: &Gpu, game: &Path, dhc: i32, from_menu: bool) -> HuntView {
    let setup = HuntSetup {
        map: game.join("HUNTDAT/AREAS/AREA1.MAP"),
        game_dir: game.to_path_buf(),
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
        survival_budget: 0,
        hardcore: false,
        reg: 0,
        from_menu,
        pc: crate::settings::PcSettings {
            dhc_terminal: dhc,
            ..Default::default()
        },
    };
    let mut v = HuntView::load(gpu, setup).expect("the hunt loads");
    v.audio = Audio::silent();
    v.screen = SIZE;
    v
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
    let load_as = |dhc: i32, from_menu: bool| load_view(&gpu, &game, dhc, from_menu);
    let load = |dhc: i32| load_as(dhc, true);

    // The original: no screen; the menu comes by itself after a death.
    let mut v = load(0);
    die(&mut v);
    assert!(!v.free_cursor(), "the death camera has no prompt yet");
    wait(&mut v, &gpu, 8.0);
    assert!(v.hunt.show_exit() && !v.dialog_open() && !v.flow.done);
    assert!(v.free_cursor(), "its prompt can be clicked");
    render(&gpu, &mut v, &picture, &frame);
    wait(&mut v, &gpu, 6.0);
    assert!(v.flow.done && v.next().is_some(), "back to the menu");
    // What was Resume leaves at once: N, or a click on it.
    for click in [false, true] {
        let mut v = load(0);
        die(&mut v);
        wait(&mut v, &gpu, 8.0);
        render(&gpu, &mut v, &picture, &frame);
        let input = if click {
            let mut i = Input::default();
            i.cursor = point_on(&v, flow::Answer::Resume);
            i.clicked = true;
            i
        } else {
            key(KeyCode::KeyN)
        };
        step(&mut v, &gpu, 0.1, input);
        assert!(v.flow.done && v.next().is_some(), "click {click}");
    }
    // Without a menu it starts a new hunt.
    let mut v = load_as(0, false);
    die(&mut v);
    wait(&mut v, &gpu, 8.0);
    render(&gpu, &mut v, &picture, &frame);
    // One entry, a new hunt: nothing reads Leave.
    assert!(point_on(&v, flow::Answer::Resume).is_some());
    for gone in [flow::Answer::Leave, flow::Answer::Restart] {
        assert_eq!(point_on(&v, gone), None);
    }
    let seed = v.seed;
    step(&mut v, &gpu, 0.1, key(KeyCode::KeyN));
    assert!(v.seed != seed && v.hunt.death.is_none() && !v.flow.done);
    assert!(!v.free_cursor());
    // Its prompt's R restarts, keeping the view as it was.
    let mut v = load(0);
    v.run = true;
    step(&mut v, &gpu, 0.1, key(KeyCode::Escape));
    assert!(v.hunt.show_exit() && !v.dialog_open() && !v.free_cursor());
    // Alive, a click on the prompt does nothing, as before.
    let mut i = Input::default();
    i.cursor = point_on(&v, flow::Answer::Resume);
    i.clicked = true;
    step(&mut v, &gpu, 0.1, i);
    assert!(v.hunt.show_exit(), "alive");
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
    // Four classic deaths and this one, each once.
    let record = crate::save::load_record(0);
    assert_eq!(record.hunts_on("AREA1"), 1);
    assert_eq!(record.deaths_on("AREA1"), 5);
    // Exit to menu.
    die(&mut v);
    wait(&mut v, &gpu, 8.0);
    step(&mut v, &gpu, 0.1, key(KeyCode::Escape));
    assert!(v.flow.done && v.next().is_some());
    // A save that fails in the original look: the hunt closes to the menu,
    // which shows the notice and the hunter with what he earned; the retry
    // writes it once and the notice goes.
    let sav = crate::save::slot_path(0);
    std::fs::remove_file(&sav).expect("the save");
    std::fs::create_dir(&sav).expect("in the way");
    let mut v = load(0);
    bag(&mut v);
    let score = v.hunt.room.score;
    step(&mut v, &gpu, 0.1, key(KeyCode::Escape));
    step(&mut v, &gpu, 0.1, key(KeyCode::KeyY));
    wait(&mut v, &gpu, 6.0);
    assert!(v.flow.done);
    let mut menu = v.next().expect("the menu")(&gpu).expect("it loads");
    drop(v);
    assert_eq!(crate::save::load(&game, 0).score, score);
    menu.update(&gpu, 0.0, &Input::default());
    let mut notice = SaveNotice::new(&gpu);
    let corner = |menu: &mut dyn Scene, notice: &mut SaveNotice| {
        render_with(&gpu, menu, &picture, &frame, &mut |gpu, pass, size| {
            notice.draw(gpu, pass, size);
        });
        let rgba = gpu.read_rgba(texture).expect("pixels");
        // The bottom left corner.
        let (w, h) = (SIZE.0 as usize, SIZE.1 as usize);
        (h - 24..h)
            .flat_map(|y| rgba[y * w * 4..(y * w + 240) * 4].to_vec())
            .collect::<Vec<u8>>()
    };
    let shown = corner(menu.as_mut(), &mut notice);
    std::fs::remove_dir(&sav).expect("cleared");
    notice.tick(10.0);
    let gone = corner(menu.as_mut(), &mut notice);
    assert_ne!(shown, gone, "the notice shows until the save is written");
    assert!(sav.is_file());
    assert_eq!(crate::save::load(&game, 0).score, score);
    std::fs::remove_dir_all(data).expect("cleanup");
}
