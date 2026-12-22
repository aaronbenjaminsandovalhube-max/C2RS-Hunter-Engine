//! The phone kit's touch HUD through the real view: the buttons' backs,
//! the compass, the touch layout and its options. Uses the made-up kit of
//! `kit_tests` over the user's own game. Draws nothing to a window. Needs
//! `C2_ORIGINAL_DIR`, a GPU and symlinks (not run on Windows).
#![cfg(unix)]

use super::kit_tests::{differing_in, kit_game, lettering_in, touch_frame};
use super::view_tests::{load_view, step, wait, SIZE};
use super::*;
use crate::gpu::{Frame, Target};
use crate::scene::render;
use crate::test_support::{original_game, Scratch};
use crate::touch_geom::Edge;

/// A GPU, the made-up kit's game and a way to draw a hunt of it.
pub(super) struct Rig {
    pub gpu: Gpu,
    target: Target,
    frame: Frame,
    pub game: PathBuf,
    /// The user's own game, without the kit.
    pub original: PathBuf,
    _scratch: Scratch,
}

impl Rig {
    /// `None` without `C2_ORIGINAL_DIR`.
    pub(super) fn new(test: &str) -> Option<Self> {
        let original = original_game(test)?;
        let scratch = Scratch::new("touch-hud");
        crate::save::isolate_thread(scratch.path().join("data"));
        std::fs::create_dir_all(crate::save::data_dir()).expect("scratch folder");
        let game = kit_game(&original, &scratch.path().join("game"));
        let (gpu, target) = Gpu::offscreen(SIZE).expect("a graphics adapter");
        let frame = Frame::new(&gpu, SIZE);
        Some(Self {
            gpu,
            target,
            frame,
            game,
            original,
            _scratch: scratch,
        })
    }

    pub(super) fn pixels(&self, v: &mut HuntView) -> Vec<u8> {
        let Target::Offscreen { texture } = &self.target else {
            panic!("an offscreen target");
        };
        let picture = texture.create_view(&Default::default());
        render(&self.gpu, v, &picture, &self.frame);
        self.gpu.read_rgba(texture).expect("pixels")
    }

    /// A hunt with the kit, the touch buttons up, the frame still;
    /// `settings` adjusts the PC settings first.
    pub(super) fn view(&self, settings: impl FnOnce(&mut crate::settings::PcSettings)) -> HuntView {
        let mut v = load_view(&self.gpu, &self.game, 0, true);
        assert!(v.kit.is_some(), "the made-up kit loads");
        v.view.capture = Some((1000, false));
        settings(&mut v.setup.pc);
        wait(&mut v, &self.gpu, 1.0);
        step(&mut v, &self.gpu, 0.0, touch_frame());
        assert!(v.touch.on, "the touch buttons are up");
        v
    }
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn the_buttons_backs_are_drawn_at_both_edges_and_only_with_the_hud() {
    let Some(rig) = Rig::new("the_buttons_backs") else {
        return;
    };
    let g = Geom::new(SIZE, false);
    let (left, right) = (g.back(Edge::Left), g.back(Edge::Right));
    // With and without the picture: the same hunt.
    let mut with = rig.view(|_| {});
    let mut without = rig.view(|_| {});
    without
        .touch_art
        .as_mut()
        .expect("art")
        .drop_art(c2_formats::touch_theme::Ctl::Back);
    let (a, b) = (rig.pixels(&mut with), rig.pixels(&mut without));
    assert!(differing_in(&a, &b, left) > 100, "the left back is drawn");
    assert!(differing_in(&a, &b, right) > 100, "the right back is drawn");
    let middle = (g.sw / 2.0 - 100.0, g.sh * 0.3, 200.0, g.sh * 0.3);
    assert_eq!(differing_in(&a, &b, middle), 0, "only at the edges");
    // The hidden HUD has no backs (the way to the menu stays).
    let mut hidden = rig.view(|p| p.hide_hud = 1);
    let mut hidden_without = rig.view(|p| p.hide_hud = 1);
    hidden_without
        .touch_art
        .as_mut()
        .expect("art")
        .drop_art(c2_formats::touch_theme::Ctl::Back);
    let (a, b) = (rig.pixels(&mut hidden), rig.pixels(&mut hidden_without));
    assert_eq!(a, b, "a hidden HUD draws no backs");
    // Not over the map either: its panel is the only one.
    let mut map = rig.view(|_| {});
    map.hunt.map_mode = true;
    let mut map_without = rig.view(|_| {});
    map_without.hunt.map_mode = true;
    map_without
        .touch_art
        .as_mut()
        .expect("art")
        .drop_art(c2_formats::touch_theme::Ctl::Back);
    step(&mut map, &rig.gpu, 0.0, touch_frame());
    step(&mut map_without, &rig.gpu, 0.0, touch_frame());
    let (a, b) = (rig.pixels(&mut map), rig.pixels(&mut map_without));
    assert_eq!(a, b, "the map has no backs");
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn the_compass_is_drawn_where_a_tap_opens_the_map_with_its_label() {
    let Some(rig) = Rig::new("the_compass_place") else {
        return;
    };
    let g = Geom::new(SIZE, false);
    let art = g.compass();
    let (lx, ly) = g.compass_label();
    let label = (lx - 60.0, ly - 10.0, 120.0, 20.0);
    let (mut shown, mut hidden) = (rig.view(|_| {}), rig.view(|p| p.hide_hud = 1));
    let (a, b) = (rig.pixels(&mut shown), rig.pixels(&mut hidden));
    // The art's whole rectangle is the compass's: it differs from the
    // hidden HUD's frame inside it, and not just beside it.
    assert!(differing_in(&a, &b, art) > 100, "the compass face is drawn");
    assert!(
        lettering_in(&a, label) > lettering_in(&b, label) + 20,
        "AREA MAP is lettered over it"
    );
    // A tap anywhere on the art, or its corners, opens the map.
    for p in [
        (art.0 + 2.0, art.1 + 2.0),
        (art.0 + art.2 - 2.0, art.1 + art.3 - 2.0),
        (art.0 + art.2 / 2.0, art.1 + art.3 / 2.0),
    ] {
        let mut v = rig.view(|_| {});
        step(&mut v, &rig.gpu, 0.1, super::kit_tests::tap(p));
        step(&mut v, &rig.gpu, 0.1, touch_frame());
        assert!(v.hunt.map_mode, "a tap at {p:?} opens the map");
    }
}

/// A touch at the corner of each hexagon's box reaches its control through
/// the real view, not only through the layout.
#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn the_boxes_answer_through_the_view() {
    let Some(rig) = Rig::new("the_boxes_answer") else {
        return;
    };
    let g = Geom::new(SIZE, false);
    let inset = |(x, y, w, h): (f32, f32, f32, f32)| (x + 3.0, y + h - 3.0, w, h);
    let corner = |r| {
        let (x, y, _, _) = inset(r);
        (x, y)
    };
    // The call box's corner: a hold on the call button.
    let mut v = rig.view(|_| {});
    step(
        &mut v,
        &rig.gpu,
        0.0,
        super::kit_tests::tap(corner(g.upper_box(g.call_edge()))),
    );
    assert!(matches!(v.touch.hold, Some((_, Pick::Call, _))), "call");
    // The weapon box's.
    let mut v = rig.view(|_| {});
    step(
        &mut v,
        &rig.gpu,
        0.0,
        super::kit_tests::tap(corner(g.lower_box(g.call_edge()))),
    );
    assert!(matches!(v.touch.hold, Some((_, Pick::Weapon, _))), "weapon");
    // The left box's, unarmed: the binoculars.
    let mut v = rig.view(|_| {});
    assert!(!v.hunt.bin_mode);
    step(
        &mut v,
        &rig.gpu,
        0.1,
        super::kit_tests::tap(corner(g.lower_box(g.compass_edge()))),
    );
    step(&mut v, &rig.gpu, 0.1, touch_frame());
    assert!(v.hunt.bin_mode, "the binoculars");
    // A look finger starts away from them all.
    let mut v = rig.view(|_| {});
    step(
        &mut v,
        &rig.gpu,
        0.0,
        super::kit_tests::tap((g.sw / 2.0, g.sh / 2.0)),
    );
    assert!(v.touch.look.is_some());
}

/// A hunter with the weapon out.
fn armed(v: &mut HuntView, gpu: &Gpu) {
    v.pending.toggle_weapon = true;
    wait(v, gpu, 2.0);
    step(v, gpu, 0.0, touch_frame());
    assert!(v.hunt.weapons.pose().is_some(), "the weapon is out");
}

/// The box (x0, y0, x1, y1) of the pixels that differ, if any.
fn diff_box(a: &[u8], b: &[u8]) -> Option<(u32, u32, u32, u32)> {
    let mut out: Option<(u32, u32, u32, u32)> = None;
    for (i, (x, y)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        if x != y {
            let (px, py) = (i as u32 % SIZE.0, i as u32 / SIZE.0);
            out = Some(match out {
                None => (px, py, px, py),
                Some((x0, y0, x1, y1)) => (x0.min(px), y0.min(py), x1.max(px), y1.max(py)),
            });
        }
    }
    out
}

/// The crosshair dot in the original's look, the DHC OS terminal's and the
/// phone kit's: exactly at the middle, small, hidden with the HUD and in the
/// binoculars and the map, and the frame without the setting unchanged.
#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn the_crosshair_dot_is_at_the_exact_middle_in_every_look() {
    let Some(rig) = Rig::new("the_crosshair_dot") else {
        return;
    };
    let looks: [(&str, &Path, i32); 3] = [
        ("original", &rig.original, 0),
        ("dhc", &rig.original, 1),
        ("kit", &rig.game, 0),
    ];
    for (name, game, dhc) in looks {
        let view = |dot: i32, hide: i32| {
            let mut v = load_view(&rig.gpu, game, dhc, true);
            v.view.capture = Some((1000, false));
            v.setup.pc.crosshair_dot = dot;
            v.setup.pc.hide_hud = hide;
            wait(&mut v, &rig.gpu, 1.0);
            v
        };
        // Off, the dot is not shown and nothing else marks the middle: the
        // frame with the weapon out differs from the one with the dot on
        // only by the dot's few pixels (no ring or other sight of ours).
        let (mut off, mut on) = (view(0, 0), view(1, 0));
        assert!(!off.dot_shown(), "{name}: off, no dot");
        for v in [&mut off, &mut on] {
            armed(v, &rig.gpu);
        }
        let (a, b) = (rig.pixels(&mut off), rig.pixels(&mut on));
        let (x0, y0, x1, y1) = diff_box(&a, &b).unwrap_or_else(|| panic!("{name}: no dot armed"));
        assert!(x1 - x0 < 9 && y1 - y0 < 9, "{name}: only the dot, armed");
        assert_eq!(x0 + x1 + 1, SIZE.0, "{name}: armed, centred");
        assert_eq!(y0 + y1 + 1, SIZE.1, "{name}: armed, centred");
        let (mut off, mut on) = (view(0, 0), view(1, 0));
        let (a, b) = (rig.pixels(&mut off), rig.pixels(&mut on));
        let (x0, y0, x1, y1) = diff_box(&a, &b).unwrap_or_else(|| panic!("{name}: no dot"));
        // Centred exactly: as many pixels left of the middle as right.
        assert_eq!(x0 + x1 + 1, SIZE.0, "{name}: horizontally centred");
        assert_eq!(y0 + y1 + 1, SIZE.1, "{name}: vertically centred");
        let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
        assert!(
            (3..=9).contains(&w) && (3..=9).contains(&h),
            "{name}: small"
        );
        // Light inside and a dark rim round it, so it reads on any ground.
        let px = |x: u32, y: u32| {
            let i = ((y * SIZE.0 + x) * 4) as usize;
            u32::from(b[i]) + u32::from(b[i + 1]) + u32::from(b[i + 2])
        };
        assert!(px(SIZE.0 / 2, SIZE.1 / 2) >= 735, "{name}: white centre");
        assert!(px(x0, y0) < 300, "{name}: dark rim");
        // Hidden with the HUD: nothing at the middle.
        let (mut hide_off, mut hide_on) = (view(0, 1), view(1, 1));
        let (c, d) = (rig.pixels(&mut hide_off), rig.pixels(&mut hide_on));
        assert_eq!(diff_box(&c, &d), None, "{name}: hidden with the HUD");
        // No dot in the binoculars (their own cross-hairs) or the map.
        for mode in ["bino", "map"] {
            let (mut off, mut on) = (view(0, 0), view(1, 0));
            for v in [&mut off, &mut on] {
                match mode {
                    "bino" => v.hunt.bin_mode = true,
                    _ => v.hunt.map_mode = true,
                }
            }
            let (e, f) = (rig.pixels(&mut off), rig.pixels(&mut on));
            assert_eq!(diff_box(&e, &f), None, "{name}: no dot in {mode}");
        }
    }
}

/// A hunt of the user's own game (no phone kit) with the drawn buttons.
fn kitless(rig: &Rig) -> HuntView {
    crate::touch_theme::force_kitless(true);
    let mut v = load_view(&rig.gpu, &rig.original, 0, true);
    v.view.capture = Some((1000, false));
    wait(&mut v, &rig.gpu, 1.0);
    step(&mut v, &rig.gpu, 0.0, touch_frame());
    v
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn a_game_without_the_kit_gets_drawn_buttons_at_the_shared_places() {
    let Some(rig) = Rig::new("kitless_buttons") else {
        return;
    };
    let mut v = kitless(&rig);
    assert!(v.kit.is_none(), "no phone art");
    assert!(v.touch.on, "the touch hunt is up");
    assert_eq!(
        v.touch_art.as_ref().map(|t| t.source),
        Some(crate::touch_theme::Source::Drawn)
    );
    let a = rig.pixels(&mut v);
    // The same hunt on the plain game (no touch hunt) differs inside every
    // control's hit box.
    crate::touch_theme::force_kitless(false);
    let mut plain = load_view(&rig.gpu, &rig.original, 0, true);
    plain.view.capture = Some((1000, false));
    wait(&mut plain, &rig.gpu, 1.0);
    step(&mut plain, &rig.gpu, 0.0, touch_frame());
    assert!(!plain.touch.on);
    let b = rig.pixels(&mut plain);
    let lay = v.touch_layout();
    let boxed = |(x, y, d): (f32, f32, f32)| (x - d / 2.0, y - d / 2.0, d, d);
    for (name, c) in [
        ("stick", lay.stick),
        ("left", lay.left),
        ("call", lay.call),
        ("weapon", lay.weapon),
    ] {
        assert!(differing_in(&a, &b, boxed(c)) > 100, "{name} is drawn");
    }
    // The compass's place is the map button, and a tap there opens the map.
    let art = lay.compass;
    assert!(differing_in(&a, &b, art) > 100, "the map button is drawn");
    crate::touch_theme::force_kitless(true);
    step(
        &mut v,
        &rig.gpu,
        0.1,
        super::kit_tests::tap(super::kit_tests::centre(art)),
    );
    step(&mut v, &rig.gpu, 0.1, touch_frame());
    assert!(v.hunt.map_mode, "a tap on the map button opens the map");
    crate::touch_theme::force_kitless(false);
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn the_drawn_menu_tab_stays_when_observing_and_in_the_trophy_room() {
    let Some(rig) = Rig::new("kitless_menu_tab") else {
        return;
    };
    for (mode, observer, trophy) in [("observer", true, false), ("trophy room", false, true)] {
        let mut v = kitless(&rig);
        v.hunt.opts.observer = observer;
        v.hunt.opts.trophy = trophy;
        assert!(!v.touch_full() && v.touch.on, "{mode}");
        let tab = v.touch_layout().tab;
        let a = rig.pixels(&mut v);
        // The same frame without the touch buttons.
        v.touch.on = false;
        let b = rig.pixels(&mut v);
        assert!(differing_in(&a, &b, tab) > 100, "{mode}: the menu tab");
    }
    crate::touch_theme::force_kitless(false);
}

#[test]
#[ignore = "needs a graphics adapter and C2_ORIGINAL_DIR"]
fn the_drawn_pickers_answer_where_their_hexagons_are() {
    let Some(rig) = Rig::new("kitless_picker") else {
        return;
    };
    let mut v = kitless(&rig);
    v.hunt.weapons.target = 0;
    v.open_pick(Pick::Weapon, false);
    step(&mut v, &rig.gpu, 0.1, touch_frame());
    assert!(v.picker.is_some(), "the picker is open");
    assert!(v.touch.hexes, "drawn hexagons, not the list");
    let n = v.pick_list(Pick::Weapon).len();
    let places = HuntKit::hex_places(v.screen, n);
    let before = rig.pixels(&mut v);
    let mut closed = kitless(&rig);
    let after = rig.pixels(&mut closed);
    assert!(
        differing_in(&before, &after, places[0]) > 100,
        "a hexagon is drawn"
    );
    crate::touch_theme::force_kitless(false);
}
