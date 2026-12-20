use super::*;

/// One synthetic button: a plate of `h` rows at (200, 300), `w` wide.
struct Spec {
    w: usize,
    h: usize,
    medallion: bool,
    /// Wording left edge and width (`None`: no wording at all).
    text: Option<(usize, usize)>,
    dark_on_light: bool,
    /// Cut the plate's corners off (a non-rectangular region).
    round: bool,
}

const X0: usize = 200;
const Y0: usize = 300;

impl Spec {
    fn new() -> Self {
        Self {
            w: 240,
            h: 60,
            medallion: false,
            text: Some((250, 90)),
            dark_on_light: false,
            round: false,
        }
    }

    fn bg(&self, x: usize, y: usize) -> [u8; 4] {
        // Vertical shading and a horizontal grain, so mirroring is visible.
        let base = if self.dark_on_light { 200 } else { 30 };
        let v = base + ((y - Y0) / 2) as u8 + (x % 7) as u8 * 2;
        let edge = x < X0 + 3 || y < Y0 + 3 || x >= X0 + self.w - 3 || y >= Y0 + self.h - 3;
        let v = if edge { v / 2 } else { v };
        [v, v, v, 255]
    }

    fn lit(&self, x: usize, y: usize) -> bool {
        let Some((tx, tw)) = self.text else {
            return false;
        };
        let (top, bot) = (Y0 + self.h / 2 - self.h / 6, Y0 + self.h / 2 + self.h / 6);
        let letter = (x >= tx && x < tx + tw && (x - tx) % 16 < 10) && y >= top && y < bot;
        let medal = self.medallion
            && x >= X0 + 8
            && x < X0 + 8 + self.h - 16
            && y >= Y0 + 8
            && y < Y0 + self.h - 8;
        letter || medal
    }

    /// (idle, hover, stats, hit map).
    fn art(&self) -> (Art, Vec<u8>) {
        let (idle_c, hov_c) = if self.dark_on_light {
            ([40, 20, 10], [120, 60, 30])
        } else {
            ([180, 100, 40], [255, 220, 140])
        };
        let mut idle = vec![0u8; W * H * 4];
        let mut hover = idle.clone();
        let mut stats = idle.clone();
        let mut hit = vec![0u8; W / 2 * (H / 2)];
        for y in 0..H {
            for x in 0..W {
                let inside = x >= X0 && x < X0 + self.w && y >= Y0 && y < Y0 + self.h;
                let mut p = if inside {
                    self.bg(x, y)
                } else {
                    [5, 5, 5, 255]
                };
                let (mut i, mut hv) = (p, p);
                if inside && self.lit(x, y) {
                    i[..3].copy_from_slice(&idle_c);
                    hv[..3].copy_from_slice(&hov_c);
                }
                p[0] = p[0].saturating_add(3);
                let o = (y * W + x) * 4;
                idle[o..o + 4].copy_from_slice(&i);
                hover[o..o + 4].copy_from_slice(&hv);
                // The statistics picture: the same button, a different page.
                stats[o..o + 4].copy_from_slice(&if inside && !self.lit(x, y) { p } else { i });
            }
        }
        for y in (Y0..Y0 + self.h).step_by(2) {
            for x in (X0..X0 + self.w).step_by(2) {
                let corner = self.round
                    && (x < X0 + 20 || x >= X0 + self.w - 20)
                    && (y < Y0 + 20 || y >= Y0 + self.h - 20);
                if !corner {
                    hit[(y / 2) * (W / 2) + x / 2] = REGION;
                }
            }
        }
        (Art { idle, hover, stats }, hit)
    }
}

fn plan_of(spec: &Spec) -> Option<Plan> {
    let (art, hit) = spec.art();
    plan(&art.idle, &art.hover, &hit, REGION)
}

fn changed(a: &[u8], b: &[u8], x: usize, y: usize) -> bool {
    px(a, x, y) != px(b, x, y)
}

/// Every pixel outside the button is as it was, in all three pictures.
fn outside_untouched(before: &Art, after: &Art, spec: &Spec) {
    for y in 0..H {
        for x in 0..W {
            if x >= X0 && x < X0 + spec.w && y >= Y0 && y < Y0 + spec.h {
                continue;
            }
            assert!(!changed(&before.idle, &after.idle, x, y));
            assert!(!changed(&before.hover, &after.hover, x, y));
            assert!(!changed(&before.stats, &after.stats, x, y));
        }
    }
}

#[test]
fn erase_leaves_no_old_text_and_copies_the_margin() {
    let spec = Spec::new();
    let (art, hit) = spec.art();
    let p = plan(&art.idle, &art.hover, &hit, REGION).expect("plan");
    // The right margin is clean and wide: it is the one mirrored.
    let Strip::Right(sx, sw) = p.strip else {
        panic!("expected the right margin, got {:?}", p.strip);
    };
    let mut img = art.idle.clone();
    erase(&mut img, p.erase, p.strip);
    for y in p.erase.y0..=p.erase.y1 {
        for x in p.erase.x0..=p.erase.x1 {
            // The old wording was (180, 100, 40); the plate stays under 120.
            assert!(px(&img, x, y)[0] < 120, "bright pixel left at {x},{y}");
        }
    }
    // Inside the feather the pixel is the mirrored strip, on the same row.
    let (y, x) = ((p.erase.y0 + p.erase.y1) / 2, p.erase.x1 - 6);
    assert_eq!(px(&img, x, y), px(&art.idle, sx + pingpong(6, sw), y));
    // Beside the box nothing moved.
    assert_eq!(
        px(&img, p.erase.x0 - 1, y),
        px(&art.idle, p.erase.x0 - 1, y)
    );
}

/// A camouflage-like strip (bright blobs on dark, column spread well over
/// [`TEXTURED`]) is repeated, not mirrored: no paired blobs, no fold.
#[test]
fn textured_strip_is_repeated_not_mirrored() {
    let e = Bx {
        x0: 100,
        y0: 100,
        x1: 219,
        y1: 130,
    };
    // Strip right of the box: columns 220..=283, brightness a one-way ramp
    // 20, 24, ... 272 that never repeats a value (so a mirror would).
    let strip = Strip::Right(220, 64);
    let mut img = vec![0u8; W * H * 4];
    for y in 90..140 {
        for x in 220..284 {
            let v = (20 + (x - 220) * 4) as u8;
            set(&mut img, x, y, [v, v, v]);
        }
    }
    assert!(texture(&img, e, strip) >= TEXTURED);
    let src = img.clone();
    erase(&mut img, e, strip);
    let y = 115;
    let at = |d: usize| px(&img, e.x1 - d, y)[0];
    let want = |j: usize| px(&src, 220 + j, y)[0];
    let period = 64 - CROSSFADE;
    // The first repeat reads the strip outward, as a mirror would...
    assert_eq!(at(10), want(10));
    // ...and the second does not fold back: it reads outward again.
    assert_eq!(at(period + CROSSFADE + 5), want(CROSSFADE + 5));
    assert_ne!(
        at(period + CROSSFADE + 5),
        want(pingpong(period + CROSSFADE + 5, 64))
    );
    // The repeat seam fades: a step smaller than the strip's own full drop.
    let seam = (at(period - 1) as i32 - at(period) as i32).abs();
    assert!(seam < 64, "hard seam of {seam}");
}

/// The strip's far end can reach the plate's bright inner frame line; it is
/// trimmed, so no column inside the erased box is a copy of the frame line
/// (the vertical seams on the Apocalypse plates).
#[test]
fn strip_stops_short_of_the_plate_border() {
    let e = Bx {
        x0: 100,
        y0: 100,
        x1: 244,
        y1: 130,
    };
    let mut img = vec![0u8; W * H * 4];
    for y in 90..140 {
        for x in 90..310 {
            // A flat plate of 50, a frame line of 86 at 297 (glow at 298).
            let v = match x {
                297 => 86,
                298 => 60,
                _ => 50,
            };
            set(&mut img, x, y, [v, v, v]);
        }
    }
    let strip = Strip::Right(245, 54);
    let Strip::Right(_, w) = trim_border(&img, e, strip) else {
        panic!("a right strip stays a right strip");
    };
    assert!(
        (40..=52).contains(&w),
        "frame line left in the strip: {w} wide"
    );
    let trimmed = trim_border(&img, e, strip);
    erase(&mut img, e, trimmed);
    for x in e.x0..=e.x1 {
        let v = column_mean(&img, e, x);
        assert!((v - 50.0).abs() < 4.0, "seam at column {x}: {v}");
    }
    // A clean strip is left whole.
    assert_eq!(
        trim_border(&img, e, Strip::Right(245, 40)),
        Strip::Right(245, 40)
    );
}

#[test]
fn flat_plates_keep_the_mirror_and_the_strip_measure_is_low() {
    let (art, _) = Spec::new().art();
    let e = Bx {
        x0: 250,
        y0: 310,
        x1: 340,
        y1: 340,
    };
    assert!(texture(&art.idle, e, Strip::Right(341, 30)) < TEXTURED);
}

#[test]
fn medallion_button_keeps_its_medallion_and_text_is_left_aligned() {
    let spec = Spec {
        medallion: true,
        text: Some((260, 90)),
        ..Spec::new()
    };
    let p = plan_of(&spec).expect("plan");
    assert!(p.medallion);
    assert!(p.text.x0 >= 260);
    let (mut art, hit) = spec.art();
    let before = Art {
        idle: art.idle.clone(),
        hover: art.hover.clone(),
        stats: art.stats.clone(),
    };
    assert!(replace_options(&mut art, &hit).is_some());
    outside_untouched(&before, &art, &spec);
    // The medallion's pixels are the old ones, in idle and hover.
    for (x, y) in [(X0 + 20, Y0 + 20), (X0 + 30, Y0 + 40)] {
        assert!(!changed(&before.idle, &art.idle, x, y));
        assert!(!changed(&before.hover, &art.hover, x, y));
    }
    // MORE is there: the idle picture has pixels near the idle colour, the
    // hover one near the hover colour, and the statistics picture matches idle.
    let near = |img: &[u8], c: [u8; 3]| {
        (Y0..Y0 + spec.h)
            .flat_map(|y| (p.erase.x0..=p.erase.x1).map(move |x| (x, y)))
            .filter(|&(x, y)| (0..3).all(|k| px(img, x, y)[k].abs_diff(c[k]) < 30))
            .count()
    };
    assert!(near(&art.idle, [180, 100, 40]) > 30);
    assert!(near(&art.hover, [255, 220, 140]) > 30);
    assert!(near(&art.stats, [180, 100, 40]) > 30);
    assert_ne!(art.idle, art.hover);
}

/// A medallion set close to its wording (CREDITS, QUIT on the Apocalypse
/// board) is a medallion all the same: the erase stops short of the ring and
/// every ring pixel survives the lettering.
#[test]
fn medallion_close_to_its_wording_is_not_erased() {
    let spec = Spec {
        medallion: true,
        text: Some((257, 90)),
        ..Spec::new()
    };
    let ring_right = X0 + 8 + spec.h - 16 - 1;
    let p = plan_of(&spec).expect("plan");
    assert!(p.medallion, "{p:?}");
    assert!(p.erase.x0 > ring_right, "{:?} reaches the ring", p.erase);
    let (mut art, hit) = spec.art();
    let before = art.clone();
    assert!(replace_options(&mut art, &hit).is_some());
    for y in Y0 + 8..Y0 + spec.h - 8 {
        for x in X0 + 8..=ring_right {
            assert!(!changed(&before.idle, &art.idle, x, y), "idle {x},{y}");
            assert!(!changed(&before.hover, &art.hover, x, y), "hover {x},{y}");
        }
    }
}

#[test]
fn centred_button_without_medallion_is_centred() {
    let spec = Spec {
        text: Some((280, 110)),
        ..Spec::new()
    };
    let p = plan_of(&spec).expect("plan");
    assert!(!p.medallion);
    let (mut art, hit) = spec.art();
    assert!(replace_options(&mut art, &hit).is_some());
    // The new lettering sits about where the old centre was.
    let (mut lo, mut hi) = (usize::MAX, 0);
    for y in Y0..Y0 + spec.h {
        for x in X0 + 4..X0 + spec.w - 4 {
            if px(&art.idle, x, y)[0] > 150 {
                (lo, hi) = (lo.min(x), hi.max(x));
            }
        }
    }
    assert!(hi > lo);
    let (centre, old) = ((lo + hi) / 2, 280 + 110 / 2);
    assert!(centre.abs_diff(old) <= 8, "centre {centre} vs {old}");
}

#[test]
fn dark_on_light_button_gets_dark_lettering() {
    let spec = Spec {
        dark_on_light: true,
        ..Spec::new()
    };
    let p = plan_of(&spec).expect("plan");
    assert!(p.idle_fg.iter().all(|&c| c < 80), "{:?}", p.idle_fg);
    assert!(p.hover_fg[0] > p.idle_fg[0]);
    let (mut art, hit) = spec.art();
    assert!(replace_options(&mut art, &hit).is_some());
    let dark = (Y0..Y0 + spec.h)
        .flat_map(|y| (X0 + 4..X0 + spec.w - 4).map(move |x| (x, y)))
        .filter(|&(x, y)| px(&art.idle, x, y)[0] < 90)
        .count();
    assert!(dark > 30);
}

#[test]
fn short_button_of_48_px_is_read() {
    let spec = Spec {
        h: 48,
        ..Spec::new()
    };
    let p = plan_of(&spec).expect("plan");
    assert_eq!(p.button.h(), 48);
    let (mut art, hit) = spec.art();
    let before = art.idle.clone();
    assert!(replace_options(&mut art, &hit).is_some());
    assert_ne!(before, art.idle);
}

#[test]
fn wide_text_falls_back_to_the_rows_above_and_below() {
    // Wording nearly edge to edge: no margin left, but clean rows remain.
    let spec = Spec {
        text: Some((210, 224)),
        ..Spec::new()
    };
    let p = plan_of(&spec).expect("plan");
    assert_eq!(p.strip, Strip::Vertical);
    let (art, _) = spec.art();
    let mut img = art.idle.clone();
    erase(&mut img, p.erase, p.strip);
    for y in p.erase.y0..=p.erase.y1 {
        for x in p.erase.x0..=p.erase.x1 {
            assert!(px(&img, x, y)[0] < 120);
        }
    }
}

#[test]
fn low_confidence_leaves_the_art_alone() {
    // No wording: the hover differs from idle nowhere.
    assert!(plan_of(&Spec {
        text: None,
        ..Spec::new()
    })
    .is_none());
    // A region with its corners cut off is not a plate to mirror over.
    assert!(plan_of(&Spec {
        round: true,
        w: 60,
        h: 60,
        text: Some((220, 30)),
        ..Spec::new()
    })
    .is_none());
    // Wording that fills the plate and leaves no clean rows either.
    assert!(plan_of(&Spec {
        h: 12,
        text: Some((205, 232)),
        ..Spec::new()
    })
    .is_none());
    // And replace_options changes nothing then.
    let spec = Spec {
        text: None,
        ..Spec::new()
    };
    let (mut art, hit) = spec.art();
    let before = art.idle.clone();
    assert!(replace_options(&mut art, &hit).is_none());
    assert_eq!(before, art.idle);
    // No options region at all, or a hit map of the wrong size.
    assert!(button_box(&vec![0u8; W / 2 * (H / 2)], REGION).is_none());
    assert!(button_box(&[1, 2, 3], REGION).is_none());
}

#[test]
fn pingpong_bounces_over_the_strip() {
    let v: Vec<_> = (0..8).map(|j| pingpong(j, 3)).collect();
    assert_eq!(v, [0, 1, 2, 2, 1, 0, 0, 1]);
}

/// The game's own art, when a local copy is named (`C2_ORIGINAL_HUNTDAT`)
/// or sits in `source/`: the patch must be taken, leave other pixels alone,
/// and write nothing. Skipped without it (never a committed asset).
#[test]
fn real_board_is_patched_in_memory_when_the_game_is_here() {
    let root = std::env::var_os("C2_ORIGINAL_HUNTDAT")
        .map(PathBuf::from)
        .or_else(|| {
            let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../source/c2-original");
            here.exists().then_some(here)
        });
    let Some(menu) = root
        .and_then(|r| find_file(&r, "HUNTDAT").or(Some(r)))
        .and_then(|h| find_file(&h, "MENU"))
    else {
        eprintln!("skipped: no local game art");
        return;
    };
    let Some(Patch {
        main: Prepared::Patched(art),
        page,
        plain,
    }) = prepare(&menu, false)
    else {
        panic!("the original board should be patched");
    };
    // Nothing to offer behind MORE: the menu draws the vanilla art, so the
    // plain board is only ever made for the INCOMPATIBLE wording.
    assert!(
        plain.is_none(),
        "no relabelled plain board without a reason"
    );
    assert_eq!(page.labels.len() + page.badges.len(), 5);
    assert!(page.badges.is_empty(), "{:?}", page.badges);
    assert_eq!(art.idle.len(), W * H * 4);
    // The five main-board buttons are lettered; nothing outside them moved.
    let vanilla = board::read_tga(&menu, "MENUM.TGA").expect("tga");
    let vanilla = c2_core::color::image_to_rgba8(&vanilla.pixels, false);
    let hit = std::fs::read(find_file(&menu, "MAIN_MAP.RAW").expect("map")).expect("map");
    assert_all_buttons_lettered(&art.idle, &vanilla, &hit);
    if let Some(dir) = std::env::var_os("C2_MORE_DUMP") {
        let dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let orig = |n: &str| {
            let t = board::read_tga(&menu, n).expect("tga");
            c2_core::color::image_to_rgba8(&t.pixels, false)
        };
        let (oi, oh) = (orig("MENUM.TGA"), orig("MENUM_ON.TGA"));
        for (name, img) in [
            ("orig_idle", &oi),
            ("orig_hover", &oh),
            ("idle", &art.idle),
            ("hover", &art.hover),
            ("stats", &art.stats),
            ("page_idle", &page.idle),
            ("page_hover", &page.hover),
        ] {
            let png = crate::png::encode_rgba(W as u32, H as u32, img);
            let _ = std::fs::write(dir.join(format!("more_{name}.png")), png);
        }
    }
}

/// Fallen Kings' art (`C2_FK_HUNTDAT`, a local copy): on the plain board
/// region 4 reads INCOMPATIBLE and nothing outside its box changes. Skipped
/// without the art.
#[test]
fn fallen_kings_dinopedia_reads_incompatible_on_the_plain_board() {
    let Some(menu) = std::env::var_os("C2_FK_HUNTDAT")
        .map(PathBuf::from)
        .and_then(|h| find_file(&h, "MENU"))
    else {
        eprintln!("skipped: no local Fallen Kings art");
        return;
    };
    let hit = std::fs::read(find_file(&menu, "MAIN_MAP.RAW").expect("map")).expect("map");
    let patch = prepare(&menu, true).expect("the Fallen Kings board");
    let Some(plain) = patch.plain.clone() else {
        panic!("INCOMPATIBLE should be lettered on the Dinopedia plate");
    };
    if let (Prepared::Patched(main), Some(dir)) =
        (&patch.main, std::env::var_os("C2_INCOMPATIBLE_DUMP"))
    {
        let png = crate::png::encode_rgba(W as u32, H as u32, &main.idle);
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(PathBuf::from(dir).join("incompatible_main_idle.png"), png);
    }
    let orig = |n: &str| {
        let t = board::read_tga(&menu, n).expect("tga");
        c2_core::color::image_to_rgba8(&t.pixels, false)
    };
    let (idle, hover, stats) = (orig("MENUM.TGA"), orig("MENUM_ON.TGA"), orig("MENUS.TGA"));
    if let Some(dir) = std::env::var_os("C2_INCOMPATIBLE_DUMP") {
        let dir = PathBuf::from(dir);
        let _ = std::fs::create_dir_all(&dir);
        let png = crate::png::encode_rgba(W as u32, H as u32, &plain.idle);
        let _ = std::fs::write(dir.join("incompatible_idle.png"), png);
        let png = crate::png::encode_rgba(W as u32, H as u32, &plain.hover);
        let _ = std::fs::write(dir.join("incompatible_hover.png"), png);
    }
    let (b, _) = button_box(&hit, INCOMPATIBLE_REGION).expect("region 4");
    for (after, before) in [
        (&plain.idle, &idle),
        (&plain.hover, &hover),
        (&plain.stats, &stats),
    ] {
        let changed = (0..W * H).filter(|i| after[i * 4..i * 4 + 4] != before[i * 4..i * 4 + 4]);
        for i in changed {
            let (x, y) = (i % W, i / W);
            assert!(
                (b.x0..=b.x1).contains(&x) && (b.y0..=b.y1).contains(&y),
                "pixel ({x}, {y}) outside region 4 changed"
            );
        }
    }
}

/// A synthetic board with five stacked buttons (regions 1 to 5), each its own
/// `Spec` plate: regions share idle, hover and hit pictures.
fn board_of(specs: &[Spec; 5]) -> (Art, Vec<u8>) {
    let mut art = specs[0].art().0;
    let mut hit = vec![0u8; W / 2 * (H / 2)];
    let (mut idle, mut hover) = (art.idle.clone(), art.hover.clone());
    idle.fill(5);
    hover.fill(5);
    for (i, spec) in specs.iter().enumerate() {
        let (one, h) = spec.art();
        // Move the plate (at Y0) down by i * 80 rows.
        let dy = i * 80;
        for y in Y0..Y0 + spec.h {
            for x in X0..X0 + spec.w {
                let (s, d) = ((y * W + x) * 4, ((y + dy - 200) * W + x) * 4);
                idle[d..d + 4].copy_from_slice(&one.idle[s..s + 4]);
                hover[d..d + 4].copy_from_slice(&one.hover[s..s + 4]);
                if h[(y / 2) * (W / 2) + x / 2] == REGION {
                    hit[((y + dy - 200) / 2) * (W / 2) + x / 2] = i as u8 + 1;
                }
            }
        }
    }
    art.idle = idle;
    art.hover = hover;
    (art, hit)
}

#[test]
fn page_relabels_every_button_not_only_region_2() {
    let specs = [(); 5].map(|_| Spec::new());
    let (art, hit) = board_of(&specs);
    let page = build_page(&art.idle, &art.hover, &hit).expect("page");
    assert!(page.badges.is_empty());
    assert_eq!(page.labels.len(), 5);
    for (i, l) in page.labels.iter().enumerate() {
        assert_eq!(l.region as usize, i + 1);
        assert_eq!(l.idle.len(), l.rect.2 as usize * l.rect.3 as usize * 4);
        // The sprite has lettering in the idle colour, a brighter hover one.
        let lit = |v: &[u8]| v.chunks(4).filter(|p| p[3] > 128).count();
        assert!(lit(&l.idle) > 30 && lit(&l.hover) > 30);
        let c = l.idle.chunks(4).find(|p| p[3] > 128).unwrap();
        assert!(c[0].abs_diff(180) < 40, "{c:?}");
    }
    // The old wording is gone from the page art of regions 1, 3 and 5.
    for r in [0usize, 2, 4] {
        let y0 = Y0 + r * 80 - 200;
        for y in y0 + 5..y0 + 55 {
            for x in X0 + 5..X0 + 235 {
                assert!(px(&page.idle, x, y)[0] < 120, "ink left at {x},{y}");
                assert!(px(&page.hover, x, y)[0] < 120, "hover ink at {x},{y}");
            }
        }
    }
    // Outside the plates nothing moved.
    assert_eq!(px(&page.idle, 10, 10), px(&art.idle, 10, 10));
}

/// Each main-board button (regions 1 to 5) differs from `vanilla` inside its
/// box, and no pixel outside the five boxes does.
fn assert_all_buttons_lettered(idle: &[u8], vanilla: &[u8], hit: &[u8]) {
    let mut boxed = vec![false; W * H];
    for region in 1..=5u8 {
        let (b, _) = button_box(hit, region).expect("button box");
        let mut changed = false;
        for y in b.y0..=b.y1 {
            for x in b.x0..=b.x1 {
                boxed[y * W + x] = true;
                changed |= px(idle, x, y) != px(vanilla, x, y);
            }
        }
        assert!(changed, "region {region} kept its old wording");
    }
    for i in (0..W * H).filter(|&i| !boxed[i]) {
        let (x, y) = (i % W, i / W);
        assert_eq!(
            px(idle, x, y),
            px(vanilla, x, y),
            "({x}, {y}) outside the buttons changed"
        );
    }
}

#[test]
fn main_board_letters_all_five_buttons_in_one_face() {
    let specs = [(); 5].map(|_| Spec::new());
    let (art, hit) = board_of(&specs);
    let main = lettered_main(&art, &hit, false).expect("all five letter");
    assert_all_buttons_lettered(&main.idle, &art.idle, &hit);
    assert_all_buttons_lettered(&main.stats, &art.stats, &hit);
}

#[test]
fn long_wording_is_scaled_to_fit_the_plate() {
    let spec = Spec::new();
    let (art, hit) = spec.art();
    let p = plan(&art.idle, &art.hover, &hit, REGION).expect("plan");
    let font = font().expect("font");
    let short = lettering(&font, &p, "MORE").expect("short");
    let long = lettering(&font, &p, "HARDCORE HUNT").expect("long");
    let extent = |c: &Coverage| {
        let w = c.bx.w();
        let xs: Vec<usize> = (0..c.data.len())
            .filter(|&i| c.data[i] > 0.2)
            .map(|i| i % w + c.bx.x0)
            .collect();
        (*xs.iter().min().unwrap(), *xs.iter().max().unwrap())
    };
    let (lo, hi) = extent(&long);
    assert!(
        lo >= p.lo && hi + FIT_MARGIN <= p.hi + 1,
        "{lo}..{hi} vs {}..{}",
        p.lo,
        p.hi
    );
    // Condensed, not just clipped: the capitals are shorter than MORE's.
    let rows = |c: &Coverage| {
        let w = c.bx.w();
        let ys: Vec<usize> = (0..c.data.len())
            .filter(|&i| c.data[i] > 0.2)
            .map(|i| i / w)
            .collect();
        ys.iter().max().unwrap() - ys.iter().min().unwrap()
    };
    assert!(rows(&long) < rows(&short));
}

#[test]
fn unreadable_button_gets_a_badge_and_keeps_its_art() {
    let mut specs = [(); 5].map(|_| Spec::new());
    specs[3].text = None;
    let (art, hit) = board_of(&specs);
    let page = build_page(&art.idle, &art.hover, &hit).expect("page");
    assert_eq!(page.badges.len(), 1);
    assert_eq!(page.badges[0].0, 4);
    assert_eq!(page.labels.len(), 4);
    let y = Y0 + 3 * 80 - 200 + 30;
    assert_eq!(px(&page.idle, X0 + 100, y), px(&art.idle, X0 + 100, y));
}

#[test]
fn page_rejects_wrongly_sized_art() {
    assert!(build_page(&[0; 16], &[0; 16], &[0; 4]).is_none());
}
