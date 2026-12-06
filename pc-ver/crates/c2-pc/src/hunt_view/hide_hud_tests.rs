//! The hidden HUD (`PcSettings::hide_hud`) through the real view, on the
//! user's own game: with it off the frame is as ever, with it on the HUD's
//! layers are gone and the way to the menu is still there. Draws nothing to
//! a window. Needs `C2_ORIGINAL_DIR` and a GPU.

use super::view_tests::{key, load_view, step, wait, SIZE};
use super::*;
use crate::gpu::{Frame, Target};
use crate::scene::render;
use crate::test_support::{original_game, Scratch};

/// How many pixels differ.
fn differing(a: &[u8], b: &[u8]) -> usize {
    a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count()
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn hiding_the_hud_leaves_the_world_and_the_way_to_the_menu() {
    let Some(game) = original_game("hiding_the_hud") else {
        return;
    };
    let scratch = Scratch::new("hide-hud");
    crate::save::isolate_thread(scratch.path().to_path_buf());
    std::fs::create_dir_all(crate::save::data_dir()).expect("scratch folder");
    let (gpu, target) = Gpu::offscreen(SIZE).expect("a graphics adapter");
    let Target::Offscreen { texture } = &target else {
        panic!("an offscreen target");
    };
    let frame = Frame::new(&gpu, SIZE);
    let picture = texture.create_view(&Default::default());
    let pixels = |v: &mut HuntView| {
        render(&gpu, v, &picture, &frame);
        gpu.read_rgba(texture).expect("pixels")
    };
    // The hint bar and the ammunition are the HUD in the plain look.
    // The seed and the frozen render clock (the water and sky read the wall
    // clock otherwise) make a frame exactly repeatable.
    let still = |dhc: i32| {
        let mut v = load_view(&gpu, &game, dhc, true);
        v.view.capture = Some((1000, false));
        v
    };
    let mut v = still(0);
    v.setup.pc.hints = 1;
    wait(&mut v, &gpu, 1.0);
    let shown = pixels(&mut v);
    assert_eq!(shown, pixels(&mut v), "a frame repeats exactly");
    let mut base = still(0);
    base.setup.pc.hints = 1;
    wait(&mut base, &gpu, 1.0);
    assert_eq!(shown, pixels(&mut base), "a second hunt, the same frame");
    v.setup.pc.hide_hud = 1;
    assert!(v.hud_hidden());
    let hidden = pixels(&mut v);
    assert!(differing(&shown, &hidden) > 0, "the HUD is gone");
    // Only the HUD's own place changed: the world above the bottom bar (the
    // hint bar and the gauges, from row 443 of 540) is the same pixels.
    let world = (SIZE.0 * 420 * 4) as usize;
    assert_eq!(shown[..world], hidden[..world], "the world is untouched");
    assert!(
        differing(&shown[world..], &hidden[world..]) > 1000,
        "the bar is gone"
    );
    // Switched off again, the frame is the baseline's, pixel for pixel.
    v.setup.pc.hide_hud = 0;
    assert_eq!(shown, pixels(&mut v), "off leaves the rendering unchanged");
    // The menu: Escape opens the exit prompt, which still draws.
    v.setup.pc.hide_hud = 1;
    step(&mut v, &gpu, 0.1, key(KeyCode::Escape));
    assert!(v.hunt.show_exit());
    let prompt = pixels(&mut v);
    assert_ne!(prompt, hidden, "the prompt draws over a hidden HUD");

    // DHC OS: its field menu opens too.
    let mut v = still(1);
    v.setup.pc.hide_hud = 1;
    wait(&mut v, &gpu, 1.0);
    let hidden = pixels(&mut v);
    step(&mut v, &gpu, 0.1, key(KeyCode::Escape));
    assert!(v.dialog_open(), "the field menu");
    wait(&mut v, &gpu, 1.0);
    assert_ne!(hidden, pixels(&mut v));
}
