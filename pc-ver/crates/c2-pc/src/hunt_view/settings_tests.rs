//! The settings over a hunt through the real view, on the user's own game:
//! the menu's options screen opens from the DHC OS pause menu, the hunt
//! stands still under it, changes apply live and survive into the hunt's
//! save. Draws nothing to a window. Needs `C2_ORIGINAL_DIR` and a GPU.

use c2_formats::sav::Options;

use super::view_tests::{bag, key, load_view, step, wait, SIZE};
use super::*;
use crate::gpu::{Frame, Target};
use crate::scene::{render, Scene};
use crate::settings::PcSettings;
use crate::test_support::{original_game, Scratch};

/// A scratch data folder of this test's own (empty, so what an earlier
/// test saved is not in it).
/// It is removed when the returned guard is dropped.
fn isolated() -> Scratch {
    let scratch = Scratch::new("settings");
    crate::save::isolate_thread(scratch.path().to_path_buf());
    scratch
}

/// Writes the frame to `NAME.png` in the folder `C2_MENU_SHOTS` names
/// (nothing without it), for looking at layouts.
fn shot(gpu: &Gpu, texture: &wgpu::Texture, name: &str) {
    let Some(dir) = std::env::var_os("C2_MENU_SHOTS") else {
        return;
    };
    let rgba = gpu.read_rgba(texture).expect("pixels");
    let png = crate::png::encode_rgba(SIZE.0, SIZE.1, &rgba);
    std::fs::create_dir_all(&dir).expect("shots folder");
    std::fs::write(Path::new(&dir).join(format!("{name}.png")), png).expect("a png");
}

/// Opens the DHC OS pause menu and its SETTINGS (last button).
fn open_from_the_field_menu(
    v: &mut HuntView,
    gpu: &Gpu,
    (picture, frame, texture): (&wgpu::TextureView, &Frame, &wgpu::Texture),
) {
    step(v, gpu, 0.1, key(KeyCode::Escape));
    assert!(v.dialog_open() && v.free_cursor(), "the field menu");
    wait(v, gpu, 1.0);
    let buttons = v.flow.screens.buttons(&v.hunt);
    let last = buttons.last().expect("buttons").choice;
    assert_eq!(last, c2_core::dhc::hunt_end::Choice::Settings);
    render(gpu, v, picture, frame);
    shot(gpu, texture, "hunt-field-menu");
    for _ in 1..buttons.len() {
        step(v, gpu, 0.1, key(KeyCode::ArrowDown));
    }
    step(v, gpu, 0.1, key(KeyCode::Enter));
    // They open as the next frame starts.
    step(v, gpu, 0.1, Input::default());
    assert!(v.settings_open() && v.free_cursor());
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn the_settings_open_from_the_dhc_os_menu_apply_live_and_are_saved_with_the_hunt() {
    let Some(game) = original_game("the_settings_open_from_the_dhc_os_menu") else {
        return;
    };
    let _scratch = isolated();
    let (gpu, target) = Gpu::offscreen(SIZE).expect("a graphics adapter");
    let Target::Offscreen { .. } = &target else {
        panic!("an offscreen target");
    };
    let frame = Frame::new(&gpu, SIZE);
    let Target::Offscreen { texture } = &target else {
        unreachable!()
    };
    let picture = texture.create_view(&Default::default());
    let mut v = load_view(&gpu, &game, 1, true);
    open_from_the_field_menu(&mut v, &gpu, (&picture, &frame, texture));
    render(&gpu, &mut v, &picture, &frame);
    shot(&gpu, texture, "hunt-settings-dhc");
    // The hunt stands still under them.
    let t = v.hunt.real_time;
    wait(&mut v, &gpu, 1.0);
    assert_eq!(v.hunt.real_time, t);
    // Game tab: Measurement and Blood, two rows down from Sensitivity.
    let (sys, radius) = (v.hunt.room.options.sys, v.view.radius);
    assert!(v.hunt.opts.blood);
    for _ in 0..2 {
        step(&mut v, &gpu, 0.1, key(KeyCode::ArrowDown));
        step(&mut v, &gpu, 0.1, key(KeyCode::Enter));
    }
    assert_eq!(v.hunt.room.options.sys, 1 - sys, "units follow at once");
    assert!(!v.hunt.opts.blood && v.setup.pc.blood == 0);
    // Video tab: the render distance, lengthened (it starts at the original's).
    step(&mut v, &gpu, 0.1, key(KeyCode::Digit2));
    step(&mut v, &gpu, 0.1, key(KeyCode::ArrowDown));
    for _ in 0..6 {
        step(&mut v, &gpu, 0.1, key(KeyCode::ArrowRight));
    }
    assert!(v.view.radius > radius, "{} > {radius}", v.view.radius);
    render(&gpu, &mut v, &picture, &frame);
    // Escape closes the settings first; the menu is still there, and only
    // the next Escape resumes.
    step(&mut v, &gpu, 0.1, key(KeyCode::Escape));
    assert!(!v.settings_open());
    assert!(v.dialog_open() && v.hunt.exit_prompt, "the menu is back");
    render(&gpu, &mut v, &picture, &frame);
    step(&mut v, &gpu, 0.1, key(KeyCode::Escape));
    assert!(!v.dialog_open() && !v.hunt.exit_prompt, "now it resumes");
    // The settings are the hunt's: bagged and left alive, its save has them.
    bag(&mut v);
    step(&mut v, &gpu, 0.1, key(KeyCode::Escape));
    wait(&mut v, &gpu, 1.0);
    step(&mut v, &gpu, 0.1, key(KeyCode::KeyY));
    wait(&mut v, &gpu, 6.0);
    let recap = v.flow.screens.dialog().map(|d| d.page().clone());
    assert!(matches!(
        recap,
        Some(c2_core::dhc::hunt_end::Page::Recap { .. })
    ));
    assert_eq!(crate::save::load(&game, 0).options.sys, 1 - sys);
    assert_eq!(PcSettings::load().blood, 0, "the PC settings were stored");
}

/// Each group of live settings reaches what draws or plays with it, and a
/// new hunt on the view keeps them.
#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn each_group_of_live_settings_reaches_the_hunt() {
    let Some(game) = original_game("each_group_of_live_settings") else {
        return;
    };
    let _scratch = isolated();
    let (gpu, _target) = Gpu::offscreen(SIZE).expect("a graphics adapter");
    let mut v = load_view(&gpu, &game, 0, true);
    let base: Options = v.hunt.room.options;
    let pc0 = v.setup.pc;
    let radius = v.view.radius;
    let mut o = base;
    let mut pc = pc0;
    // Controls, units, brightness and the view range.
    o.keys.fire = base.keys.jump;
    o.mouse_sens = base.mouse_sens / 2;
    o.reverse_mouse = 1 - base.reverse_mouse;
    o.sys = 1 - base.sys;
    o.brightness = base.brightness - 60;
    o.view_r = (base.view_r - 64).max(0);
    // HUD, map and sound-of-play toggles.
    pc.hints = 1 - pc0.hints;
    pc.map_heading = 1 - pc0.map_heading;
    pc.map_mobile = 1 - pc0.map_mobile;
    pc.teleport = 1 - pc0.teleport;
    pc.map_holsters = 1 - pc0.map_holsters;
    pc.secret_radar = 1 - pc0.secret_radar;
    pc.blood = 1 - pc0.blood;
    pc.death_anim = 1 - pc0.death_anim;
    // The modern looks, high-end view, ranges and the resolution.
    pc.modern_waves = 1;
    pc.modern_sky_glow = 1;
    pc.modern_reflections = 1;
    pc.modern_fog_glow = 1;
    pc.desaturated_night = 1;
    pc.original_underwater_fog = 1;
    pc.high_end_view = 1;
    pc.render = 40;
    pc.model_distance = 60;
    pc.render_scale = 0;
    v.apply_settings(&o, pc);

    assert_eq!(v.hunt.room.options, o);
    assert_eq!(v.view.brightness, (o.brightness + 128) as f32 / 256.0);
    assert_eq!(v.hunt.opts.view_r, 42 + o.view_r / 8 * 2);
    assert_eq!(v.setup.pc.hints, pc.hints);
    assert_eq!(v.map_heading, pc.map_heading != 0);
    assert_eq!(v.map_mobile, pc.map_mobile != 0 || v.kit.is_some());
    let h = &v.hunt.opts;
    assert_eq!(h.teleport, pc.teleport != 0);
    assert_eq!(h.map_holsters, pc.map_holsters != 0);
    assert_eq!(h.secret_radar, pc.secret_radar != 0);
    assert_eq!(h.blood, pc.blood != 0);
    assert_eq!(h.death_anim, pc.death_anim != 0);
    let view = &v.view;
    assert!(view.modern_waves && view.modern_sky_glow && view.modern_reflections);
    assert!(view.modern_fog_glow && view.desaturated_night && view.original_underwater_fog);
    assert!(view.high_end);
    assert_ne!(view.radius, radius, "the drawn range follows");
    assert_eq!(view.radius, h.render_r.max(h.view_r) as u32);
    assert_eq!(view.sprite_cells, pc.model_cells(view.radius as i32));
    assert_eq!(crate::settings::resolution_scale(), 0.5);
    // A hidden row's value stays as the hunt took it, whatever the copy says:
    // the screen cannot change them, but the hunt reads them from its setup.
    assert_eq!(v.setup.pc.multi_ammo, pc0.multi_ammo);
    // Back to the first values: nothing is left behind (the fog start too).
    v.apply_settings(&base, pc0);
    assert_eq!(v.hunt.room.options, base);
    assert_eq!(v.view.radius, radius);
    assert_eq!(v.view.fog_start, AreaView::FOG_START);
    assert_eq!(crate::settings::resolution_scale(), pc0.resolution_scale());
    // A new hunt reloads the save from disk: it keeps the settings.
    v.apply_settings(&o, pc);
    v.restart_hunt();
    assert_eq!(v.hunt.room.options, o);
    assert_eq!(v.hunt.opts.view_r, 42 + o.view_r / 8 * 2);
    v.apply_settings(&base, pc0);
}

/// Overhauled graphics without a day cycle draws the plain picture; with one,
/// its look, the water's only with Pretty water.
#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn the_overhauled_look_waits_for_the_day_cycle() {
    let Some(game) = original_game("the_overhauled_look_waits") else {
        return;
    };
    let _scratch = isolated();
    let (gpu, target) = Gpu::offscreen(SIZE).expect("a graphics adapter");
    let Target::Offscreen { texture } = &target else {
        panic!("an offscreen target");
    };
    let frame = Frame::new(&gpu, SIZE);
    let picture = texture.create_view(&Default::default());
    let mut v = load_view(&gpu, &game, 0, true);
    v.view.area.cycle = None;
    // The water and clouds move with the clock: hold it.
    v.view.capture = Some((1000, false));
    let options = v.hunt.room.options;
    let mut pc = v.setup.pc;
    // The glows Overhauled graphics turns on by itself (docs/DECISIONS.md,
    // Overhauled graphics 3) are on in both pictures.
    pc.modern_sky_glow = 1;
    pc.modern_fog_glow = 1;
    pc.modern_reflections = 1;
    let mut draw = |v: &mut HuntView, rt_mode, pretty_water| {
        pc.rt_mode = rt_mode;
        pc.modern_reflections = pretty_water;
        v.apply_settings(&options, pc);
        render(&gpu, v, &picture, &frame);
        gpu.read_rgba(texture).expect("pixels")
    };
    let plain = draw(&mut v, 0, 1);
    let still = draw(&mut v, 1, 1);
    assert_eq!(v.view.look(), crate::rt::Look::default());
    assert!(plain == still, "the look shows without a day cycle");

    v.view.area.cycle = Some(c2_core::day_cycle::DayCycle::new(v.setup.time));
    draw(&mut v, 0, 1);
    assert_eq!(v.view.look(), crate::rt::Look::default());
    draw(&mut v, 1, 0);
    assert!(v.view.look().on && !v.view.look().water);
    draw(&mut v, 1, 1);
    assert!(v.view.look().on && v.view.look().water);
}
