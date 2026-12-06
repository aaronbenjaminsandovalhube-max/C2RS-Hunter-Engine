//! The phone kit's hunt screen over the PC's game, through the real view,
//! with a small made-up kit (the real one comes from the user's APK): the
//! hidden HUD's menu-only mode, the OPTIONS hexagon, and the touch areas that
//! stay live under a hidden HUD. Draws nothing to a window. Needs
//! `C2_ORIGINAL_DIR`, a GPU and symlinks (not run on Windows).

use super::view_tests::{key, load_view, step, wait, SIZE};
use super::*;
use crate::gpu::{Frame, Target};
use crate::hunt_kit::HuntKit;
use crate::scene::render;

/// A game folder whose `HUNTDAT` is the original's (linked) plus a `MOBILE`
/// kit: sprites on one white atlas, a font of white squares, a compass.
#[cfg(unix)]
fn kit_game(original: &Path, scratch: &Path) -> PathBuf {
    let _ = std::fs::remove_dir_all(scratch);
    let huntdat = scratch.join("HUNTDAT");
    std::fs::create_dir_all(huntdat.join("MOBILE")).expect("scratch folder");
    for e in std::fs::read_dir(original.join("HUNTDAT")).expect("the game") {
        let e = e.expect("an entry");
        std::os::unix::fs::symlink(e.path(), huntdat.join(e.file_name())).expect("a link");
    }
    let mobile = huntdat.join("MOBILE");
    let white = |w: u32, h: u32| crate::png::encode_rgba(w, h, &vec![255u8; (w * h * 4) as usize]);
    let mut cfg = String::new();
    for name in ["game_menu_cell", "game_cell", "game_active_cell"] {
        cfg += &format!(
            "sprite {name} {{\n texture = \"gui\"\n tc_x = 0\n tc_y = 0\n tc_width = 32\n tc_height = 32\n}}\n"
        );
    }
    let mut font = String::from(
        "common lineHeight=8 base=6 scaleW=16 scaleH=16 pages=1\npage id=0 file=\"F.PNG\"\n",
    );
    for id in 32..127 {
        font += &format!("char id={id} x=0 y=0 width=5 height=6 xoffset=0 yoffset=1 xadvance=6\n");
    }
    let put = |name: &str, bytes: &[u8]| std::fs::write(mobile.join(name), bytes).expect("a file");
    put("SPRITES.CFG", cfg.as_bytes());
    put("GUI.PNG", &white(64, 64));
    put("COMPAS.PNG", &white(32, 32));
    put("F.PNG", &white(16, 16));
    for f in ["CCRA14.FNT", "OFS13.FNT"] {
        put(f, font.as_bytes());
    }
    scratch.to_path_buf()
}

/// How many pixels of `rect` differ.
fn differing_in(a: &[u8], b: &[u8], (x, y, w, h): (f32, f32, f32, f32)) -> usize {
    let (x0, y0) = (x.max(0.0) as u32, y.max(0.0) as u32);
    let (x1, y1) = (((x + w) as u32).min(SIZE.0), ((y + h) as u32).min(SIZE.1));
    (y0..y1)
        .flat_map(|py| (x0..x1).map(move |px| ((py * SIZE.0 + px) * 4) as usize))
        .filter(|&i| a[i..i + 4] != b[i..i + 4])
        .count()
}

fn touch_frame() -> Input {
    let mut i = Input::default();
    i.touch_mode = true;
    i
}

/// A finger coming down at `at`.
fn tap(at: (f32, f32)) -> Input {
    let mut i = touch_frame();
    i.fingers.push(crate::input::Finger {
        id: 1,
        at,
        start: at,
        new: true,
    });
    i
}

fn centre((x, y, w, h): (f32, f32, f32, f32)) -> (f32, f32) {
    (x + w / 2.0, y + h / 2.0)
}

#[test]
fn the_menu_hexagons_leave_room_for_each_other_and_the_options_one() {
    let places = HuntKit::menu_places(SIZE, 4);
    assert_eq!(places.len(), 4);
    for (i, a) in places.iter().enumerate() {
        assert!(
            a.0 >= 0.0 && a.0 + a.2 <= SIZE.0 as f32,
            "hexagon {i} on screen"
        );
        for b in &places[i + 1..] {
            let apart =
                a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1;
            // Neighbours' boxes may touch at the slanted sides only a little.
            assert!(apart || (a.0 - b.0).abs() > a.2 * 0.5, "{a:?} {b:?}");
        }
    }
    // The rightmost is OPTIONS; the first three are the existing ones'.
    assert_eq!(places[..3], HuntKit::menu_places(SIZE, 3)[..]);
}

#[cfg(unix)]
#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn the_kit_screen_with_the_hud_hidden_and_the_options_hexagon() {
    let Some(original) = std::env::var_os("C2_ORIGINAL_DIR").map(PathBuf::from) else {
        return;
    };
    let who = std::thread::current()
        .name()
        .unwrap_or("t")
        .replace("::", "-");
    let scratch = std::env::temp_dir().join(format!("c2-{who}-{}", std::process::id()));
    crate::save::isolate(scratch.join("data"));
    std::fs::create_dir_all(crate::save::data_dir()).expect("scratch folder");
    let game = kit_game(&original, &scratch.join("game"));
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
    let still = |hide: i32| {
        let mut v = load_view(&gpu, &game, 0, true);
        assert!(v.kit.is_some(), "the made-up kit loads");
        v.view.capture = Some((1000, false));
        v.setup.pc.hide_hud = hide;
        wait(&mut v, &gpu, 1.0);
        step(&mut v, &gpu, 0.0, touch_frame());
        assert!(v.touch.on, "the touch buttons are up");
        v
    };

    // Shown, then hidden: the same world, the compass gone, the tab kept.
    let (compass, tab) = (HuntKit::compass_rect(SIZE), HuntKit::tab_rect(SIZE));
    let mut shown = still(0);
    let mut hidden = still(1);
    let (a, b) = (pixels(&mut shown), pixels(&mut hidden));
    assert!(differing_in(&a, &b, compass) > 0, "the compass is gone");
    assert_eq!(differing_in(&a, &b, tab), 0, "the menu tab stays as it was");
    let mut plain = still(1);
    plain.touch.on = false;
    plain.kit = None;
    assert!(
        differing_in(&pixels(&mut plain), &b, tab) > 0,
        "the tab is drawn"
    );

    // The hidden HUD's areas still answer: the compass opens the map and
    // the tab the menu.
    step(&mut hidden, &gpu, 0.1, tap(centre(compass)));
    step(&mut hidden, &gpu, 0.1, touch_frame());
    assert!(hidden.hunt.map_mode, "a tap on the compass opens the map");
    let mut hidden = still(1);
    step(&mut hidden, &gpu, 0.1, tap(centre(tab)));
    assert!(hidden.hunt.show_exit(), "a tap on the tab opens the menu");

    // The menu has four hexagons, OPTIONS the last; hidden or not.
    for hide in [0, 1] {
        let mut v = still(hide);
        step(&mut v, &gpu, 0.1, tap(centre(tab)));
        assert!(v.hunt.show_exit() && v.hex_settings());
        let entries = v.hex_entries();
        assert_eq!(entries.len(), 4);
        assert_eq!(entries[3], ("OPTIONS", "4", flow::Answer::Settings));
        let places = HuntKit::menu_places(SIZE, 4);
        assert_eq!(
            v.prompt_answer_at(centre(places[3])),
            Some(flow::Answer::Settings)
        );
        let drawn = pixels(&mut v);
        let mut before = still(hide);
        assert!(
            differing_in(&pixels(&mut before), &drawn, places[3]) > 0,
            "hexagon drawn"
        );
        step(&mut v, &gpu, 0.1, tap(centre(places[3])));
        assert!(v.settings_wanted, "a tap on OPTIONS asks for the settings");
        // They open as the next frame starts.
        step(&mut v, &gpu, 0.1, Input::default());
        assert!(v.settings_open());
    }
    // Without a kit (the plain game) the menu has no OPTIONS hexagon.
    let mut v = load_view(&gpu, &original, 0, true);
    step(&mut v, &gpu, 0.1, key(KeyCode::Escape));
    assert!(v.hunt.show_exit() && !v.hex_settings());
}
