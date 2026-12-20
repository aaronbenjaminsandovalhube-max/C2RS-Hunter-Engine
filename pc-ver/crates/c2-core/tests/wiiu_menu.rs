#![cfg(feature = "portable-load")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
#![allow(dead_code)] // included console sources: some items are read only by the console build
#![allow(clippy::chunks_exact_to_as_chunks)]
//! The Wii U menu, drawn on the host. With C2_ORIGINAL_HUNTDAT set it reads
//! the original menu pictures and texts; with C2_MENU_SHOTS=DIR it also
//! writes every page as PNGs at the TV's and the GamePad's sizes, with
//! C2_MENU_FONT=FILE.ttf standing in for the console's system font.
extern crate alloc;
#[allow(dead_code)]
// The Wii U sources keep their own workspace's style.
#[rustfmt::skip]
#[allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::unwrap_used,
    clippy::large_enum_variant,
    clippy::chunks_exact_to_as_chunks
)]
#[path = "../../../../wiiu-ver/perf-probe/src/pick_mask.rs"]
mod pick_mask;
#[path = "../../../../wiiu-ver/perf-probe/src/hunt_setup.rs"]
mod hunt_setup;
#[allow(dead_code)]
// The Wii U sources keep their own workspace's style.
#[rustfmt::skip]
#[allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::unwrap_used,
    clippy::large_enum_variant,
    clippy::chunks_exact_to_as_chunks
)]
#[path = "../../../../wiiu-ver/perf-probe/src/ui.rs"]
mod ui;
#[allow(dead_code)]
#[path = "../../../../wiiu-ver/perf-probe/src/dhc_look.rs"]
mod dhc_look;
#[allow(dead_code)]
// The Wii U sources keep their own workspace's style.
#[rustfmt::skip]
#[allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::unwrap_used,
    clippy::large_enum_variant,
    clippy::chunks_exact_to_as_chunks
)]
#[path = "../../../../wiiu-ver/perf-probe/src/menu.rs"]
mod menu;
#[allow(dead_code)]
// The Wii U sources keep their own workspace's style.
#[rustfmt::skip]
#[allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::unwrap_used,
    clippy::large_enum_variant,
    clippy::chunks_exact_to_as_chunks
)]
#[path = "../../../../wiiu-ver/perf-probe/src/overlay.rs"]
mod overlay;
#[allow(dead_code)]
#[rustfmt::skip]
#[allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::unwrap_used,
    clippy::large_enum_variant,
    clippy::chunks_exact_to_as_chunks
)]
#[path = "../../../../wiiu-ver/perf-probe/src/install.rs"]
mod install;
mod wiiu_common;
mod wiiu_menu_hidden;
mod wiiu_menu_missions;
use menu::{button::*, Action, Id, Menu, Page, Surface};

fn font() -> ui::Font {
    let bytes = std::env::var("C2_MENU_FONT")
        .ok()
        .and_then(|p| std::fs::read(p).ok());
    ui::Font::new(bytes.map(|b| &*Box::leak(b.into_boxed_slice())))
}

/// The menu with the original game (C2_ORIGINAL_HUNTDAT), in the original
/// look (hexagons); `None` without.
fn menu_with_files() -> Option<Menu> {
    let mut m = terminal_menu()?;
    m.load_settings("dhc_terminal=0\n");
    Some(m)
}

/// The same menu in the DHC OS look (lists); `None` without the game.
fn terminal_menu() -> Option<Menu> {
    let (_, inst) = wiiu_common::original()?;
    let mut m = Menu::new(font());
    m.set_install(inst);
    Some(m)
}

/// Every animal of each cooked install (C2_WIIU_INSTALLS, folders separated
/// by `:`) has a menu picture: roaming add-ons have none of their own, so
/// theirs are drawn from their models.
#[test]
fn every_animal_has_a_picture() {
    let Ok(dirs) = std::env::var("C2_WIIU_INSTALLS") else {
        eprintln!("C2_WIIU_INSTALLS not set: skipped");
        return;
    };
    for dir in dirs.split(':').filter(|d| !d.is_empty()) {
        let root = std::path::Path::new(dir);
        let mut vfs = c2_vfs::Vfs::new();
        vfs.push("install", Box::new(wiiu_common::Folder::new(root)));
        let info = install::Info::parse(
            &std::fs::read_to_string(root.join("INFO.TXT")).expect("INFO.TXT"),
        );
        let inst = install::Install::open(vfs, info).expect("rules");
        let names: Vec<String> = inst.animals.iter().map(|a| a.name.clone()).collect();
        let mut m = Menu::new(font());
        m.set_install(inst);
        for (i, name) in names.iter().enumerate() {
            assert!(
                m.animal_picture(i).is_some(),
                "{dir}: {name} has no picture"
            );
        }
        m.page = Page::Animals;
        shot(
            &m,
            &format!("animals-{}", root.file_name().unwrap().to_string_lossy()),
        );
    }
}

fn shot(m: &Menu, name: &str) {
    for (w, h, tag, surface) in [
        (1920usize, 1080usize, "tv", Surface::Tv),
        (854, 480, "gamepad", Surface::GamePad),
    ] {
        // The GamePad texture's rows are padded, as GX2 pads them.
        let pitch = w.next_multiple_of(32);
        let mut px = vec![0u8; pitch * h * 4];
        m.draw(&mut ui::Canvas::new(&mut px, pitch, w, h), surface);
        let Ok(dir) = std::env::var("C2_MENU_SHOTS") else {
            continue;
        };
        let mut rows = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            rows.extend_from_slice(&px[y * pitch * 4..(y * pitch + w) * 4]);
        }
        let file =
            std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}-{tag}.png")))
                .unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.write_header().unwrap().write_image_data(&rows).unwrap();
    }
}

#[test]
fn every_page_draws_and_the_setup_reaches_a_hunt() {
    let Some(mut m) = menu_with_files() else {
        return;
    };
    shot(&m, "1-title");
    m.input(A);
    assert_eq!(m.page, Page::Area);
    m.input(RIGHT);
    m.input(A);
    m.input(DOWN);
    m.input(DOWN);
    m.input(RIGHT);
    m.input(A);
    assert_eq!(m.choice.area, 1);
    assert!(matches!(m.focus, Id::Time(_)));
    shot(&m, "2-area");
    m.input(R);
    assert_eq!(m.page, Page::Animals);
    m.input(RIGHT);
    m.input(A);
    m.input(DOWN);
    m.input(A);
    // Right steps to the next (half a row lower) column; Down lands on the
    // hexagon directly below.
    assert_eq!(m.choice.animals, pick_mask::PickMask::from_u64(0b100_0011));
    shot(&m, "3-animals");
    m.input(R);
    assert_eq!(m.page, Page::Gear);
    m.input(DOWN);
    m.input(DOWN);
    m.input(A);
    shot(&m, "4-gear");
    m.choice.observer = 1;
    m.focus = Id::Observer;
    shot(&m, "5-observer");
    m.choice.observer = 0;
    m.choice.animals = pick_mask::PickMask::from_u64(0);
    m.input(PLUS);
    assert_eq!(m.action, Action::None);
    assert_eq!(m.page, Page::Animals);
    shot(&m, "6-warning");
    m.choice.animals = pick_mask::PickMask::from_u64(1);
    m.input(PLUS);
    assert_eq!(m.action, Action::Hunt);
    assert!(m.loading);
    shot(&m, "7-loading");
    m.open_title();
    while m.focus != Id::Settings {
        m.input(DOWN);
    }
    m.input(A);
    assert_eq!(m.page, Page::Settings);
    m.input(LEFT);
    m.input(LEFT);
    assert_eq!(m.choice.run_pct, 80);
    shot(&m, "8-settings");
    m.input(B);
    assert_eq!((m.page, m.focus), (Page::Title, Id::Settings));
    m.open_death(12, 3);
    m.input(B);
    assert_eq!(
        (m.page, m.action),
        (Page::Death, Action::MainMenu),
        "B leaves"
    );
    m.open_death(12, 3);
    assert_eq!(m.action, Action::None);
    shot(&m, "9-death");
    m.input(DOWN);
    m.input(A);
    assert_eq!(m.action, Action::MainMenu);

    // Survival picks its own roster; this page only chooses Classic/Modded.
    // (The game offers it only when the launcher's switch is on.)
    m.install.as_mut().unwrap().inst.survival = true;
    m.open_title();
    m.input(DOWN);
    m.input(A);
    assert_eq!(
        (m.page, m.choice.mode),
        (Page::Animals, hunt_setup::MODE_SURVIVAL)
    );
    m.input(R);
    assert_eq!(m.page, Page::Animals);
    assert!(!m
        .items()
        .iter()
        .any(|(id, _)| matches!(id, Id::Animal(_) | Id::Next | Id::Weapon(_))));
    assert!(m.items().iter().any(|(id, _)| *id == Id::SurvivalKind(0)));
    assert!(m.items().iter().any(|(id, _)| *id == Id::SurvivalKind(1)));
    m.choice.animals = pick_mask::PickMask::from_u64(0);
    m.focus = Id::SurvivalKind(1);
    m.input(A);
    assert_eq!(m.choice.survival, 1);
    assert_eq!(m.choice.weapons.count(), 1);
    assert_eq!(
        m.weapon_name((0..).find(|&i| m.choice.weapons.has(i)).unwrap()),
        "Shotgun"
    );
    assert_eq!(m.choice.observer, 0);
    assert_eq!(m.action, Action::Hunt);

    // The trophy room starts at once; the record shows the save.
    m.open_title();
    m.focus = Id::Trophies;
    m.input(A);
    assert_eq!(
        (m.action, m.choice.mode),
        (Action::Hunt, hunt_setup::MODE_TROPHY)
    );
    m.open_title();
    m.room.score = 345;
    m.record.kills.push(c2_core::record::Kill {
        animal: "Allosaurus".into(),
        score: 120,
        range: 42.0,
        weapon: "Rifle".into(),
        ..Default::default()
    });
    m.focus = Id::Record;
    m.input(A);
    assert_eq!(m.page, Page::Record);
    shot(&m, "11-record");
    m.input(B);
    assert_eq!((m.page, m.focus), (Page::Title, Id::Record));
    let saved = m.profile_bytes(menu::PROFILE_SAVE);
    let record = m.profile_bytes(menu::PROFILE_RECORD);
    let mut other = Menu::new(font());
    other.load_profile(menu::PROFILE_SAVE, &saved);
    other.load_profile(menu::PROFILE_RECORD, &record);
    assert_eq!((other.room.score, other.record.kills.len()), (345, 1));
}

#[test]
fn touches_pick_hexagons_and_settings_survive_a_save() {
    let Some(mut m) = menu_with_files() else {
        return;
    };
    m.input(A);
    let area = m
        .items()
        .into_iter()
        .find(|(id, _)| *id == Id::Area(4))
        .unwrap()
        .1;
    // A corner of the hexagon's box is outside the hexagon.
    assert!(!m.touch(area.x + 2.0, area.y + 2.0) || m.choice.area != 4);
    let (cx, cy) = area.center();
    assert!(m.touch(cx, cy));
    assert_eq!(m.choice.area, 4);
    m.choice = hunt_setup::HuntChoice {
        time: 2,
        animals: pick_mask::PickMask::from_u64(0x1ff),
        weapons: pick_mask::PickMask::from_u64(0b110),
        camo: 1,
        run_pct: 70,
        units_us: 1,
        ambient: 0,
        map_mobile: 0,
        teleport: 1,
        hints: 1,
        ..m.choice
    };
    let text = m.settings_text();
    let mut n = menu_with_files().unwrap();
    n.load_settings(&text);
    assert_eq!(n.choice, m.choice);
    n.load_settings("run_pct=7\ntime=9\nanimals=4294967295\ncamo=5\njunk\nblood=x\n");
    assert_eq!(
        (
            n.choice.run_pct,
            n.choice.time,
            n.choice.animals,
            n.choice.camo
        ),
        (50, 2, pick_mask::PickMask::from_u64(0x1ff), 1)
    );
}

#[test]
fn descriptions_are_reflowed() {
    let s = menu::reflow("Weapon : Pistol\r\n\r\nThis weapon has fast \r\nshooting rate.\r\n\r\nName   : Rex\r\nPoints : 25\r\n Extremely dangerous! \r\n");
    assert_eq!(s, "Weapon : Pistol\n\nThis weapon has fast shooting rate.\n\nName   : Rex\nPoints : 25\nExtremely dangerous!");
}

#[test]
#[ignore]
fn draw_time() {
    let Some(mut m) = menu_with_files() else {
        return;
    };
    m.input(A);
    m.input(R);
    let pitch = 1920;
    let mut px = vec![0u8; pitch * 1080 * 4];
    m.draw(
        &mut ui::Canvas::new(&mut px, pitch, 1920, 1080),
        Surface::Tv,
    );
    let t = std::time::Instant::now();
    for _ in 0..20 {
        m.draw(
            &mut ui::Canvas::new(&mut px, pitch, 1920, 1080),
            Surface::Tv,
        );
    }
    eprintln!(
        "TV draw: {:.1} ms",
        t.elapsed().as_secs_f64() * 1000.0 / 20.0
    );
}

#[test]
#[ignore]
fn part_times() {
    let font = font();
    let pitch = 1920;
    let mut px = vec![0u8; pitch * 1080 * 4];
    let mut c = ui::Canvas::new(&mut px, pitch, 1920, 1080);
    let t = std::time::Instant::now();
    for _ in 0..20 {
        for i in 0..9 {
            c.hex(
                ui::rect(
                    40.0 + (i % 3) as f32 * 212.0,
                    98.0 + (i / 3) as f32 * 176.0,
                    196.0,
                    166.0,
                ),
                None,
                5.0,
                [255; 4],
            );
        }
    }
    eprintln!("9 hex outlines: {:.2} ms", t.elapsed().as_secs_f64() * 50.0);
    let t = std::time::Instant::now();
    for _ in 0..20 {
        for i in 0..30 {
            c.text(
                &font,
                40.0,
                i as f32 * 22.0,
                21.0,
                [255; 4],
                "This weapon has fast shooting rate, but",
            );
        }
    }
    eprintln!(
        "30 lines of text: {:.2} ms",
        t.elapsed().as_secs_f64() * 50.0
    );
    let t = std::time::Instant::now();
    for _ in 0..20 {
        c.fill(ui::rect(0.0, 0.0, 1280.0, 720.0), [16, 22, 16, 255]);
    }
    eprintln!("full fill: {:.2} ms", t.elapsed().as_secs_f64() * 50.0);
}

// Redrawing only what changed gives the same pixels as drawing everything,
// at both sizes, through a walk over every page.
#[test]
fn partial_redraws_match_full_draws() {
    partial_redraws(menu_with_files);
}

// The same in the DHC OS look, whose lists scroll.
#[test]
fn terminal_partial_redraws_match_full_draws() {
    partial_redraws(terminal_menu);
}

fn partial_redraws(make: fn() -> Option<Menu>) {
    let Some(mut m) = make() else {
        return;
    };
    let sizes = [(1920usize, 1080usize), (854, 480)];
    let mut kept: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&(w, h)| vec![0u8; w.next_multiple_of(32) * h * 4])
        .collect();
    let steps = [
        A, RIGHT, DOWN, A, RIGHT, RIGHT, UP, LEFT, A, R, RIGHT, A, DOWN, DOWN, A, LEFT, R, DOWN, A,
        DOWN, RIGHT, A, DOWN, DOWN, A, UP, UP, LEFT, L, B, B, DOWN, A, LEFT, RIGHT, DOWN, A, B,
    ];
    for (step, &b) in [0].iter().chain(steps.iter()).enumerate() {
        if b != 0 {
            m.input(b);
        }
        for (k, &(w, h)) in sizes.iter().enumerate() {
            let pitch = w.next_multiple_of(32);
            let surface = if k == 0 {
                Surface::Tv
            } else {
                Surface::GamePad
            };
            m.draw(&mut ui::Canvas::new(&mut kept[k], pitch, w, h), surface);
            let mut full = vec![0u8; pitch * h * 4];
            let mut fresh = make().unwrap();
            fresh.page = m.page;
            fresh.focus = m.focus;
            fresh.choice = m.choice;
            fresh.scroll = m.scroll;
            fresh.loading = m.loading;
            fresh.draw(&mut ui::Canvas::new(&mut full, pitch, w, h), surface);
            let differ = (0..h)
                .flat_map(|y| (0..w).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let i = (y * pitch + x) * 4;
                    kept[k][i..i + 4] != full[i..i + 4]
                })
                .count();
            assert_eq!(
                differ, 0,
                "step {step} ({:?} focus {:?}) at {w}x{h}: {differ} pixels differ",
                m.page, m.focus
            );
        }
        m.drawn();
    }
}

// The hunt overlay after a kill: the plaque (a trophy) or the notice (a
// tranquilized animal), drawn into its texture and composited over grey as
// the GPU blends it; a second draw changes nothing.
#[test]
fn hunt_overlay_shows_the_kill() {
    let Some(m) = menu_with_files() else {
        return;
    };
    // (tranq, shot, R map, mobile look, hints, quads).
    let cases = [
        (0, "12-overlay-trophy", false, false, false, 3),
        (1, "13-overlay-notice", false, false, false, 3),
        (0, "14-overlay-map", true, false, true, 1),
        (0, "15-overlay-map-mobile", true, true, true, 1),
        (0, "16-overlay-hints", false, false, true, 1),
    ];
    for (tranq, name, map, map_mobile, hints, want) in cases {
        let kill = name.ends_with("trophy") || name.ends_with("notice");
        let inst = m.install.as_ref().unwrap();
        let choice = hunt_setup::HuntChoice {
            animals: wiiu_common::slots(inst, 0b1000),
            weapons: pick_mask::PickMask::from_u64(0b10000),
            tranq,
            radar: 1,
            ..Default::default()
        };
        let l = hunt_setup::load(Some(inst), &choice, &hunt_setup::new_save(), 1).unwrap();
        let (area, mut hunt) = (l.area, l.hunt);
        let i = hunt.herd.chars.iter().position(|c| c.ai >= 10).unwrap();
        let mut events = Vec::new();
        if kill {
            hunt.debug_bag(&area, i, &mut events);
        }
        if let Some(slot) = hunt.trophy_body {
            hunt.room.bodies[slot].weapon = 4;
            hunt.room.bodies[slot].date = (2026 << 20) + (10 << 10) + 30;
        }
        let mut notice = overlay::Notice::default();
        if kill {
            notice.kill(
                hunt.herd.species[hunt.herd.chars[i].ctype]
                    .info
                    .name
                    .clone(),
                41,
                63.5,
                tranq != 0,
            );
            notice.message("Trophy!".into(), 2000);
            hunt.exit_prompt = true;
        }
        hunt.player.alpha = 0.7;
        let view = overlay::View {
            menu: &m,
            hunt: &hunt,
            area: &area,
            map,
            map_mobile,
            hints,
            notice: &notice,
            ask: None,
            units_us: false,
            night: false,
            cross: None,
            masked: false,
        };
        let (w, h) = (overlay::TEX_W, overlay::TEX_H);
        let mut tex = vec![0u8; w * h * 4];
        let mut o = overlay::Overlay::default();
        let n = overlay::MAX_QUADS * overlay::QUAD_FLOATS;
        let (mut pos, mut uv) = (vec![0f32; n], vec![0f32; n]);
        let (quads, changed) = o.draw(
            &m,
            &view,
            &mut overlay::canvas(&mut tex, w),
            &mut pos,
            &mut uv,
        );
        assert!(changed);
        assert_eq!(
            quads, want,
            "{name}: plaque or notice, message, prompt; or the map; or the hints"
        );
        let (again, changed) = o.draw(
            &m,
            &view,
            &mut overlay::canvas(&mut tex, w),
            &mut pos,
            &mut uv,
        );
        assert!(again == quads && !changed);
        // Composite the quads over grey at the TV's size.
        let (sw, sh) = (1920usize, 1080usize);
        let mut screen: Vec<u8> = [90u8, 110, 80, 255].repeat(sw * sh);
        for q in 0..quads {
            let (p, t) = (&pos[q * 24..], &uv[q * 24..]);
            let x0 = ((p[0] + 1.0) / 2.0 * sw as f32) as usize;
            let x1 = ((p[4] + 1.0) / 2.0 * sw as f32) as usize;
            let y0 = ((1.0 - p[1]) / 2.0 * sh as f32) as usize;
            let y1 = ((1.0 - p[9]) / 2.0 * sh as f32) as usize;
            for y in y0..y1.min(sh) {
                for x in x0..x1.min(sw) {
                    let u = t[0] + (t[4] - t[0]) * (x - x0) as f32 / (x1 - x0) as f32;
                    let v = t[1] + (t[9] - t[1]) * (y - y0) as f32 / (y1 - y0) as f32;
                    let (tx, ty) = (
                        ((u * w as f32) as usize).min(w - 1),
                        ((v * h as f32) as usize).min(h - 1),
                    );
                    let src = &tex[(ty * w + tx) * 4..(ty * w + tx) * 4 + 4];
                    let a = src[3] as u32;
                    for k in 0..3 {
                        let d = &mut screen[(y * sw + x) * 4 + k];
                        *d = ((src[k] as u32 * a + *d as u32 * (255 - a)) / 255) as u8;
                    }
                }
            }
        }
        let Ok(dir) = std::env::var("C2_MENU_SHOTS") else {
            continue;
        };
        let file = std::fs::File::create(std::path::Path::new(&dir).join(format!("{name}-tv.png")))
            .unwrap();
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), sw as u32, sh as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.write_header()
            .unwrap()
            .write_image_data(&screen)
            .unwrap();
    }
}

#[test]
fn experimental_clock_is_saved_and_fits_settings_page() {
    let mut m = Menu::new(font());
    assert_eq!(m.choice.dynamic_time, 0);
    m.page = Page::Settings;
    let rect = m
        .items()
        .into_iter()
        .find(|(id, _)| *id == Id::DynamicTime)
        .unwrap()
        .1;
    assert!(rect.y + rect.h <= 586.0, "must not overlap help or Back");
    let (x, y) = rect.center();
    m.touch(x, y);
    assert_eq!(m.choice.dynamic_time, 1);
    let mut restored = Menu::new(font());
    restored.load_settings(&m.settings_text());
    assert_eq!(restored.choice.dynamic_time, 1);
}

/// An install locking blood and the death animation: both are fixed whatever
/// the settings file says, their rows are hidden, and the file keeps the
/// player's own.
#[test]
fn locked_blood_and_death_camera_are_fixed_hidden_and_keep_the_players_own() {
    for (lock, own) in [(0u32, 1u32), (1, 0)] {
        let mut mem = c2_vfs::MemBackend::new();
        mem.insert(
            "HUNTDAT/_RES.TXT",
            b"weapons {\n}\ncharacters {\n}\n".to_vec(),
        );
        mem.insert(
            "HUNTDAT/_RULES.TXT",
            format!("lock blood {lock}\nlock death_animation {lock}\n").into_bytes(),
        );
        let mut vfs = c2_vfs::Vfs::new();
        vfs.push("game", Box::new(mem));
        let inst = install::Install::open(vfs, install::Info::default()).expect("rules");
        let saved = format!("blood={own}\ndeath_anim={own}\n");
        // The console's order: the install, then the settings file.
        let mut m = Menu::new(font());
        m.set_install(inst);
        m.load_settings(&saved);
        assert_eq!((m.choice.blood, m.choice.death_anim), (lock, lock));
        m.page = Page::Settings;
        let rows = m.items();
        assert!(!rows
            .iter()
            .any(|(id, _)| matches!(id, Id::Blood | Id::DeathCam)));
        assert!(rows.iter().any(|(id, _)| *id == Id::Ambient));
        let text = m.settings_text();
        assert!(text.contains(&format!("\nblood={own}\n")), "{text}");
        assert!(text.contains(&format!("\ndeath_anim={own}\n")), "{text}");
        // Another game on the card, unlocked: the player's own again.
        let mut free = Menu::new(font());
        free.load_settings(&text);
        assert_eq!((free.choice.blood, free.choice.death_anim), (own, own));
    }
}

/// Survival and the trophy room take only the locks that hold in every mode.
#[test]
fn content_locks_apply_outside_a_hunt() {
    let r =
        c2_formats::rules::Rules::parse(b"lock blood 0\nlock death_animation 0\nlock teleport 1\n");
    for mode in [
        hunt_setup::MODE_HUNT,
        hunt_setup::MODE_SURVIVAL,
        hunt_setup::MODE_TROPHY,
    ] {
        let mut c = hunt_setup::HuntChoice {
            mode,
            ..Default::default()
        };
        hunt_setup::apply_content_locks(&mut c, &r);
        assert_eq!((c.blood, c.death_anim, c.teleport), (0, 0, 0));
        let own = hunt_setup::HuntChoice {
            mode,
            ..Default::default()
        };
        let stored = hunt_setup::unlock(&c, &own, &r);
        assert_eq!((stored.blood, stored.death_anim), (1, 1));
    }
}

#[test]
fn night_equipment_is_only_offered_for_dynamic_time() {
    let mut m = Menu::new(font());
    m.page = Page::Gear;
    assert!(!m
        .items()
        .iter()
        .any(|(id, _)| matches!(id, Id::Equip(4 | 5))));
    m.choice.dynamic_time = 1;
    for id in [Id::Equip(4), Id::Equip(5)] {
        let r = m.items().into_iter().find(|(i, _)| *i == id).unwrap().1;
        assert!(r.y + r.h < 632.0);
        let (x, y) = r.center();
        m.touch(x, y);
    }
    assert_eq!((m.choice.night_vision, m.choice.flashlight), (1, 1));
    let mut restored = Menu::new(font());
    restored.load_settings(&m.settings_text());
    assert_eq!(
        (restored.choice.night_vision, restored.choice.flashlight),
        (1, 1)
    );
}

/// A saved weapon pick past the game's menu (its `_RES.TXT` defines a third
/// weapon the menu does not list) is dropped, and the menu names only its own.
#[test]
fn saved_picks_never_reach_a_weapon_the_menu_does_not_list() {
    let weapon = |n: &str| format!("{{\n name = '{n}'\n}}\n");
    let mut mem = c2_vfs::MemBackend::new();
    mem.insert(
        "HUNTDAT/_RES.TXT",
        format!(
            "weapons {{\n{}{}{}}}\ncharacters {{\n}}\n",
            weapon("Pistol"),
            weapon("Tac Rifle"),
            weapon("Shotgun")
        )
        .into_bytes(),
    );
    mem.insert(
        "HUNTDAT/_MENU.TXT",
        format!(
            "weapons {{\n{}{}}}\ncharacters {{\n}}\n",
            weapon("Pistol"),
            weapon("Tactical Rifle")
        )
        .into_bytes(),
    );
    let mut vfs = c2_vfs::Vfs::new();
    vfs.push("game", Box::new(mem));
    let inst = install::Install::open(vfs, install::Info::default()).expect("rules");
    let mut m = Menu::new(font());
    m.set_install(inst);
    assert_eq!(m.weapon_name(1), "Tactical Rifle");
    assert_eq!(m.weapon_name(2), "");
    // Only the unlisted one saved: the first weapon instead.
    m.load_settings("weapons=4\n");
    assert_eq!(m.choice.weapons, pick_mask::PickMask::from_u64(1));
    m.load_settings("weapons=7\n");
    assert_eq!(m.choice.weapons, pick_mask::PickMask::from_u64(3));
}

/// Picks that need more models than the actor atlas holds are refused on the
/// menu, which says so and stays on the animals page; a pick that fits starts.
#[test]
fn a_pick_too_big_for_a_hunt_is_refused_on_the_menu() {
    use c2_formats::car::{self, Car};
    let model = car::write(&Car {
        name_raw: [0; 32],
        mesh: Default::default(),
        animations: vec![],
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    });
    // The menu's second class is more animals than there are slots.
    let animal = |name: usize, slot: u32| {
        format!("{{\n name = 'a{name}'\n file = 'animal.car'\n ai = 15\n callNo = {slot}\n}}\n")
    };
    let herd: String = std::iter::once(animal(0, 0))
        .chain((1..=hunt_setup::MODEL_SLOTS).map(|n| animal(n, 1)))
        .collect();
    let res = format!(
        "weapons {{\n{{\n name = 'Pistol'\n}}\n}}\ncharacters {{\n{herd}}}\nspawntable {{\n}}\n"
    );
    let menu = "weapons {\n{\n name = 'Pistol'\n}\n}\ncharacters {\n{\n name = 'Few'\n ai = 15\n}\n{\n name = 'Many'\n ai = 15\n}\n}\n";
    let mut mem = c2_vfs::MemBackend::new();
    mem.insert("HUNTDAT/_RES.TXT", res.into_bytes());
    mem.insert("HUNTDAT/_MENU.TXT", menu.as_bytes().to_vec());
    mem.insert("HUNTDAT/animal.car", model);
    let mut vfs = c2_vfs::Vfs::new();
    vfs.push("game", Box::new(mem));
    let info = install::Info {
        areas: vec!["AREA1".into()],
        ..Default::default()
    };
    let inst = install::Install::open(vfs, info).expect("rules");
    let bit = |name: &str| {
        pick_mask::PickMask::bit(
            inst.animals
                .iter()
                .position(|a| a.name == name)
                .expect("class"),
        )
    };
    let (few, many) = (bit("Few"), bit("Many"));
    let mut m = Menu::new(font());
    m.set_install(inst);
    m.input(A);
    assert_eq!(m.page, Page::Area);
    m.choice.weapons = pick_mask::PickMask::from_u64(1);
    m.choice.animals = pick_mask::PickMask(core::array::from_fn(|w| few.0[w] | many.0[w]));
    m.input(PLUS);
    assert_eq!(m.action, Action::None);
    assert_eq!(m.page, Page::Animals);
    assert!(!m.loading);
    m.choice.animals = few;
    m.input(PLUS);
    assert_eq!(m.action, Action::Hunt);
    assert!(m.loading);
}

/// Field names of the C `HuntChoice` in declaration order, with each one's
/// byte offset computed from its C type (u32 / u64, naturally aligned).
fn c_hunt_choice_layout() -> (Vec<(String, usize)>, usize) {
    let header = include_str!("../../../../wiiu-ver/perf-probe/hunt_choice.h");
    let body = header
        .split_once("typedef struct {")
        .and_then(|(_, r)| r.split_once("} HuntChoice;"))
        .expect("HuntChoice typedef")
        .0;
    let (mut fields, mut off) = (Vec::new(), 0usize);
    for decl in body.split(';').filter(|d| !d.trim().is_empty()) {
        let decl = decl.trim();
        let (size, names) = if let Some(n) = decl.strip_prefix("uint64_t") {
            (8, n)
        } else {
            (4, decl.strip_prefix("uint32_t").expect("u32 or u64 field"))
        };
        for name in names.split(',') {
            // `name[N]` is an array of N elements.
            let (name, count) = match name.trim().split_once('[') {
                Some((n, c)) => (n, c.trim_end_matches(']').parse().expect("array length")),
                None => (name.trim(), 1),
            };
            off = off.next_multiple_of(size);
            fields.push((name.to_string(), off));
            off += size * count;
        }
    }
    (fields, off.next_multiple_of(8))
}

/// The Rust `HuntChoice` and the C header the console reads it through must
/// agree on every field's name, order, offset and the total size, so a field
/// added to one side alone fails here (and in the C test and const asserts).
#[test]
fn hunt_choice_matches_the_c_header_layout() {
    use hunt_setup::HuntChoice as H;
    use std::mem::offset_of;
    let (c, size) = c_hunt_choice_layout();
    assert_eq!(size, std::mem::size_of::<H>(), "C size vs Rust size");
    macro_rules! rust_fields {
        ($($f:ident),*) => { vec![$((stringify!($f), offset_of!(H, $f))),*] };
    }
    let rust = rust_fields!(
        area,
        time,
        animals,
        weapons,
        radar,
        camo,
        scent,
        double_ammo,
        tranq,
        observer,
        run_pct,
        blood,
        death_anim,
        ambient,
        units_us,
        mode,
        survival,
        map_mobile,
        teleport,
        hints,
        all_huntable,
        secret_radar,
        dynamic_time,
        night_vision,
        flashlight,
        multi_ammo,
        half_tranq,
        free_observer,
        bounded_flee
    );
    let c: Vec<(&str, usize)> = c.iter().map(|(n, o)| (n.as_str(), *o)).collect();
    assert_eq!(c, rust);
    // Every settings flag this struct carries is addressable by the menu.
    let _ = (H::default().secret_radar, H::default().dynamic_time);
}

#[test]
fn survival_modes_use_menu_prices_without_an_animal_selection_or_apk() {
    let Some((_, mut inst)) = wiiu_common::original() else {
        return;
    };
    for kind in 0..2 {
        // A pack override reaches the shared options and survives a restart.
        inst.rules.menu.survival_budget = if kind == 0 { 0 } else { 200 };
        let choice = hunt_setup::HuntChoice {
            mode: hunt_setup::MODE_SURVIVAL,
            survival: kind,
            animals: pick_mask::PickMask::from_u64(0),
            weapons: pick_mask::PickMask::from_u64(1),
            ..Default::default()
        };
        let mut loaded = hunt_setup::load(Some(&inst), &choice, &hunt_setup::new_save(), 9)
            .expect("survival without animal selections");
        assert_eq!(loaded.hunt.area_no, 5, "selection cannot change the arena");
        assert!((loaded.hunt.player.x - 89330.13).abs() <= 128.0);
        assert!((loaded.hunt.player.z - 65388.617).abs() <= 128.0);
        assert!(loaded.hunt.player.alpha < 0.0);
        assert_eq!(loaded.weapon_ids.len(), 1, "shotgun only");
        let opts = &loaded.hunt.survival.as_ref().unwrap().opts;
        assert_eq!(opts.initial_budget(), if kind == 0 { 60 } else { 200 });
        assert!(opts.budget_ready());
        assert!(
            loaded.hunt.herd.chars.is_empty(),
            "ordinary wildlife removed"
        );
        loaded.hunt.survival.as_mut().unwrap().rest_ms = 0;
        let cars: Vec<_> = loaded.cars.iter().map(Option::as_ref).collect();
        loaded.hunt.tick(
            &loaded.area,
            &cars,
            &c2_core::game::HuntInput::default(),
            10,
            &mut Vec::new(),
        );
        assert_eq!(loaded.hunt.wave(), 1);
        assert!(!loaded.hunt.herd.chars.is_empty());
        assert!(loaded
            .hunt
            .herd
            .chars
            .iter()
            .all(|c| (c.pos[0] - 84069.125).abs() <= 3000.0
                && (c.pos[2] - 45230.77).abs() <= 2000.0
                && c.pos[2] < loaded.hunt.player.z));
        let cost: i32 = loaded
            .hunt
            .herd
            .chars
            .iter()
            .map(|c| loaded.hunt.herd.species[c.ctype].hunt_price.unwrap())
            .sum();
        assert!(cost <= if kind == 0 { 60 } else { 200 });
        // Follow the actual terrain, not just a successful spawn: the wave
        // must come down the ravine toward the hunter.
        let mut closest = f32::MAX;
        for _ in 0..9000 {
            loaded.hunt.tick(
                &loaded.area,
                &cars,
                &c2_core::game::HuntInput::default(),
                10,
                &mut Vec::new(),
            );
            for c in &loaded.hunt.herd.chars {
                let dx = c.pos[0] - loaded.hunt.player.x;
                let dz = c.pos[2] - loaded.hunt.player.z;
                closest = closest.min((dx * dx + dz * dz).sqrt());
            }
            if closest < 1024.0 || loaded.hunt.death.is_some() {
                break;
            }
        }
        assert!(
            closest < 1024.0 || loaded.hunt.death.is_some(),
            "wave stuck before reaching the hunter: {closest}"
        );
        let restarted = hunt_setup::restart(
            &loaded.area,
            &loaded.hunt,
            &choice,
            loaded.tables.as_ref(),
            loaded.targets,
            &loaded.roamers,
            &hunt_setup::new_save(),
            10,
        )
        .expect("survival restart");
        assert_eq!(
            restarted.survival.as_ref().unwrap().opts.initial_budget(),
            if kind == 0 { 60 } else { 200 }
        );
    }
}

#[test]
fn multi_ammo_asks_half_or_full_and_both_settings_are_saved() {
    let mut m = Menu::new(font());
    m.choice.multi_ammo = 1;
    m.choice.free_observer = 1;
    m.choice.half_tranq = 0;
    m.page = Page::Gear;
    let at = |m: &Menu, id: Id| {
        m.items()
            .into_iter()
            .find(|(i, _)| *i == id)
            .unwrap()
            .1
            .center()
    };
    let (x, y) = at(&m, Id::Tranq);
    m.touch(x, y);
    assert_eq!(m.choice.tranq, 1);
    // Now the Tranquilizer row reads Half tranq: take it.
    m.touch(x, y);
    assert_eq!((m.choice.half_tranq, m.choice.observer), (1, 0));
    assert!(m.choice.half_tranq());
    let mut restored = Menu::new(font());
    restored.load_settings(&m.settings_text());
    let c = restored.choice;
    assert_eq!((c.multi_ammo, c.half_tranq, c.free_observer), (1, 1, 1));
    // Both settings rows fit above the help line and Back.
    restored.page = Page::Settings;
    for id in [Id::MultiAmmo, Id::FreeObserver] {
        let r = restored
            .items()
            .into_iter()
            .find(|(i, _)| *i == id)
            .unwrap()
            .1;
        assert!(r.y + r.h <= 586.0);
    }
}

// The DHC OS look lists areas, animals and weapons as rows that scroll, with
// the picture and text of the focused row in the info panel.
#[test]
fn terminal_lists_scroll_and_pick() {
    let Some(mut m) = terminal_menu() else {
        return;
    };
    // The title: the 3DS terminal's order, the profile last.
    let ids: Vec<Id> = m.items().into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids.first(), Some(&Id::Play));
    assert_eq!(ids.last(), Some(&Id::Record));
    shot(&m, "t1-title");
    m.input(A);
    assert_eq!(m.page, Page::Area);
    let rows = |m: &Menu, f: fn(&Id) -> bool| m.items().iter().filter(|(id, _)| f(id)).count();
    let areas = |id: &Id| matches!(id, Id::Area(_));
    assert!(rows(&m, areas) > 1, "no area rows");
    // Rows are stacked, one per line, with room for the picture panel.
    let r: Vec<_> = m.items().into_iter().filter(|(id, _)| areas(id)).collect();
    assert!(r[1].1.y > r[0].1.y && (r[1].1.x - r[0].1.x).abs() < 1.0);
    assert!(
        r.iter().all(|(_, b)| b.x + b.w <= 800.0),
        "rows run under the info panel"
    );
    // Down walks the rows; the focused row stays on screen as the list scrolls.
    for _ in 0..40 {
        m.input(DOWN);
        if let Id::Area(i) = m.focus {
            assert!(
                m.items().iter().any(|(id, _)| *id == Id::Area(i)),
                "focus {i} scrolled off"
            );
        }
    }
    shot(&m, "t2-area");
    m.input(R);
    assert_eq!(m.page, Page::Animals);
    let count = m
        .items()
        .iter()
        .filter(|(id, _)| matches!(id, Id::Animal(_)))
        .count();
    assert!(count > 1);
    let (first, start) = (m.focus, m.choice.animals);
    m.input(A);
    m.input(DOWN);
    m.input(A);
    assert_eq!(
        pick_mask::PickMask(core::array::from_fn(|w| m.choice.animals.0[w] ^ start.0[w])),
        pick_mask::PickMask::from_u64(0b11),
        "two rows toggled (focus began on {first:?})"
    );
    for _ in 0..60 {
        m.input(DOWN);
        if let Id::Animal(i) = m.focus {
            assert!(
                m.items().iter().any(|(id, _)| *id == Id::Animal(i)),
                "animal {i} scrolled off"
            );
        }
    }
    shot(&m, "t3-animals");
    // A tap on a row focuses and toggles it.
    let (id, row) = m
        .items()
        .into_iter()
        .find(|(id, _)| matches!(id, Id::Animal(_)))
        .unwrap();
    let before = m.choice.animals;
    let (cx, cy) = row.center();
    assert!(m.touch(cx, cy));
    assert_eq!(m.focus, id);
    assert_ne!(m.choice.animals, before);
    // The scroll strip pages the list.
    let top = m.scroll[1];
    // The strip's lower half pages down, the upper half back up.
    let strip_x = 40.0 + 740.0 - 12.0;
    assert!(m.touch(strip_x, 96.0 + 500.0));
    assert!(m.scroll[1] >= top);
    assert!(m.touch(strip_x, 96.0 + 5.0));
    assert!(m.scroll[1] <= top.max(1));
    m.input(R);
    assert_eq!(m.page, Page::Gear);
    shot(&m, "t4-gear");
    m.input(B);
    m.input(B);
    m.input(B);
    assert_eq!(m.page, Page::Title);
}

/// The DHC OS setup pages split the screens: the GamePad keeps the lists and
/// their taps, the TV shows the file large beside a read-only echo of the
/// picks that follows the focus, so either screen alone can play the setup.
#[test]
fn terminal_setup_pages_split_the_screens() {
    use menu::setup_tv::{TV_INFO, TV_PICKS};
    let Some(mut m) = terminal_menu() else {
        return;
    };
    m.input(A);
    let draw = |m: &Menu, s: Surface| {
        let pitch = 1280;
        let mut px = vec![0u8; pitch * 720 * 4];
        m.draw(&mut ui::Canvas::new(&mut px, pitch, 1280, 720), s);
        px
    };
    for page in [Page::Area, Page::Animals, Page::Gear] {
        assert_eq!(m.page, page);
        assert_ne!(
            draw(&m, Surface::Tv),
            draw(&m, Surface::GamePad),
            "{page:?}"
        );
        // GamePad: touch-sized rows clear of the info panel, inside the canvas.
        for (id, r) in m.items() {
            assert!(
                r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 1280.0 && r.y + r.h <= 720.0,
                "{id:?} {r:?}"
            );
            if matches!(id, Id::Area(_) | Id::Animal(_) | Id::Weapon(_)) {
                assert!(r.h >= 40.0 && r.x + r.w <= 800.0, "{id:?} {r:?}");
            }
        }
        // TV: the focus is always echoed while it is on a list, whatever
        // the list's own scroll; the echo stays in its panel, no overlaps.
        let mut seen = 0;
        for step in 0..70 {
            let tv = m.tv_rows();
            assert!(!tv.is_empty(), "{page:?} step {step}");
            for (k, (id, r)) in tv.iter().enumerate() {
                assert!(
                    r.x >= TV_PICKS.x && r.x + r.w <= TV_PICKS.x + TV_PICKS.w,
                    "{id:?} {r:?}"
                );
                assert!(
                    r.y >= TV_PICKS.y && r.y + r.h <= TV_PICKS.y + TV_PICKS.h,
                    "{id:?} {r:?}"
                );
                assert!(r.x >= TV_INFO.x + TV_INFO.w, "{id:?} under the file panel");
                if let Some((_, next)) = tv.get(k + 1) {
                    assert!(r.y + r.h <= next.y, "{id:?} overlaps the next row");
                }
            }
            if !matches!(m.focus, Id::Back | Id::Next) {
                seen += 1;
                assert!(
                    tv.iter().any(|(id, _)| *id == m.focus),
                    "{page:?} step {step}: focus {:?} not echoed",
                    m.focus
                );
            }
            m.input(DOWN);
        }
        assert!(seen > 0);
        shot(&m, "setup-split");
        m.input(R);
    }
    // Toggling a pick changes the TV without any touch: the buttons do it all.
    m.input(L);
    m.input(L);
    assert_eq!(m.page, Page::Area);
    let tv0 = draw(&m, Surface::Tv);
    m.input(DOWN);
    m.input(A);
    assert_ne!(tv0, draw(&m, Surface::Tv));
}

/// The Field Guide (DHC OS title only): the GamePad lists the animals and
/// areas, the TV shows the focused file; the filters narrow the list, B
/// steps back to the list and then to the title.
#[test]
fn field_guide_lists_on_the_gamepad_and_files_on_the_tv() {
    let Some(classic) = menu_with_files() else {
        return;
    };
    assert!(!classic.items().iter().any(|(id, _)| *id == Id::FieldGuide));
    let Some(mut m) = terminal_menu() else {
        return;
    };
    let title = m.items();
    let (_, guide) = *title.iter().find(|(id, _)| *id == Id::FieldGuide).unwrap();
    // Every title button ends above the footer's text (y 660).
    assert!(title.iter().all(|(_, r)| r.y + r.h <= 660.0), "{title:?}");
    // A tap on FIELD GUIDE opens it.
    let (x, y) = guide.center();
    m.touch(x, y);
    assert_eq!(m.page, Page::Guide);
    shot(&m, "guide-1-list");
    // The two screens differ: the lists and the file.
    let draw = |m: &Menu, s: Surface| {
        let pitch = 864;
        let mut px = vec![0u8; pitch * 480 * 4];
        m.draw(&mut ui::Canvas::new(&mut px, pitch, 854, 480), s);
        px
    };
    assert_ne!(draw(&m, Surface::Tv), draw(&m, Surface::GamePad));
    m.input(DOWN);
    m.input(A);
    shot(&m, "guide-2-file");
    m.input(DOWN);
    m.input(B);
    assert_eq!(m.page, Page::Guide, "B leaves the file first");
    m.input(X);
    shot(&m, "guide-3-kind-filter");
    m.input(X);
    m.input(X);
    m.input(X);
    m.input(R);
    m.input(A);
    shot(&m, "guide-4-area");
    m.input(B);
    m.input(B);
    assert_eq!(m.page, Page::Title);
    assert_eq!(m.focus, Id::FieldGuide);
}

/// A whole run-length TGA of one colour: under 400 KB for 4097 x 4096.
fn rle_tga(w: u16, h: u16) -> Vec<u8> {
    let mut d = vec![0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    d.extend_from_slice(&w.to_le_bytes());
    d.extend_from_slice(&h.to_le_bytes());
    d.extend_from_slice(&[16, 0x20]);
    for _ in 0..(usize::from(w) * usize::from(h)).div_ceil(128) {
        d.extend_from_slice(&[0xff, 0x1f, 0x7c]);
    }
    d
}

/// The Wii U's pictures are at most 4096 x 4096, half the PC's each side.
#[test]
fn a_picture_past_the_consoles_ceiling_is_not_shown() {
    assert!(ui::Image::from_tga(&rle_tga(4096, 4096)).is_some());
    assert!(ui::Image::from_tga(&rle_tga(4097, 4096)).is_none());
}

#[test]
fn x_twice_on_the_title_leaves_for_the_pc() {
    let mut m = Menu::new(font());
    m.input(X);
    assert_eq!(m.action, Action::None, "it asks first");
    // Anything else takes the question back.
    m.input(DOWN);
    m.input(X);
    assert_eq!(m.action, Action::None);
    m.input(X);
    assert_eq!(m.action, Action::FromPc);
    // Only the title page offers it.
    let mut m = Menu::new(font());
    m.page = Page::Settings;
    m.input(X);
    m.input(X);
    assert_eq!(m.action, Action::None);
}

#[test]
fn the_question_redraws_its_own_line() {
    let (w, h) = (854usize, 480usize);
    let pitch = w.next_multiple_of(32);
    let draw = |m: &Menu, pixels: &mut Vec<u8>| {
        m.draw(&mut ui::Canvas::new(pixels, pitch, w, h), Surface::GamePad);
    };
    let mut m = Menu::new(font());
    let mut kept = vec![0u8; pitch * h * 4];
    draw(&m, &mut kept);
    m.drawn();
    let before = kept.clone();
    m.input(X);
    draw(&m, &mut kept);
    let mut fresh = Menu::new(font());
    fresh.input(X);
    let mut full = vec![0u8; pitch * h * 4];
    draw(&fresh, &mut full);
    assert_ne!(kept, before);
    assert!(kept == full, "a partial redraw differs from a full one");
}

#[test]
fn logging_is_off_until_confirmed_and_is_saved() {
    let mut m = Menu::new(font());
    assert!(!m.logging());
    m.page = Page::Settings;
    m.focus = Id::Logging;
    let row = m.items().into_iter().find(|(id, _)| *id == Id::Logging);
    let rect = row.unwrap().1;
    assert!(rect.y + rect.h <= 586.0, "must not overlap help or Back");

    // Turning it on asks first, with Cancel picked and nothing else to pick.
    m.input(A);
    assert!(!m.logging());
    assert_eq!(m.focus, Id::LoggingNo);
    assert_eq!(m.items().len(), 2);
    m.input(A);
    assert!(!m.logging());
    assert_eq!(m.focus, Id::Logging);
    // B cancels too, and stays on the settings.
    m.input(A);
    m.input(B);
    assert!(!m.logging());
    assert_eq!((m.page, m.focus), (Page::Settings, Id::Logging));

    m.input(A);
    m.input(RIGHT);
    assert_eq!(m.focus, Id::LoggingYes);
    m.input(A);
    assert!(m.logging());
    let mut restored = Menu::new(font());
    restored.load_settings(&m.settings_text());
    assert!(restored.logging());

    // Turning it off needs no question.
    m.input(A);
    assert!(!m.logging());
    assert_eq!(m.focus, Id::Logging);
}
