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
    plan(&art.idle, &art.hover, &hit)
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
    let p = plan(&art.idle, &art.hover, &hit).expect("plan");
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
    assert!(button_box(&vec![0u8; W / 2 * (H / 2)]).is_none());
    assert!(button_box(&[1, 2, 3]).is_none());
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
    let Some(Prepared::Patched(art)) = prepare(&menu) else {
        panic!("the original board should be patched");
    };
    assert_eq!(art.idle.len(), W * H * 4);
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
        ] {
            let png = crate::png::encode_rgba(W as u32, H as u32, img);
            let _ = std::fs::write(dir.join(format!("more_{name}.png")), png);
        }
    }
}
