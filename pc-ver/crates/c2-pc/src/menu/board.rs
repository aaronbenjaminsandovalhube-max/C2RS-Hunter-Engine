//! Screen pictures: a board's base image, lit regions and hit map.

use super::*;

/// A screen picture, its lit regions and hit map.
#[derive(Default)]
pub(super) struct Board {
    pub(super) base: Option<usize>,
    /// Lit cut-out per region id: image and its canvas rectangle.
    pub(super) lit: Vec<Option<(usize, Rect)>>,
    /// 400x300 region ids.
    pub(super) hit: Vec<u8>,
    /// Words drawn over it (a board composed from the mobile art).
    pub(super) labels: Vec<kit::Label>,
    /// The picture filling the window behind it, and whether the window
    /// around the board is darkened as the board is (the phone's).
    pub(super) back: Option<usize>,
    pub(super) dim: bool,
}

/// A menu picture drawn from the model at `file` (from `huntdat`), for
/// an animal with none (`c2_formats::portrait`).
pub(super) fn model_picture(hud: &mut Hud, gpu: &Gpu, huntdat: &Path, file: &str) -> Option<usize> {
    let car = c2_formats::car::parse(&std::fs::read(find_file(huntdat, file)?).ok()?).ok()?;
    let (w, h) = (357, 208);
    let rgba = c2_formats::portrait::render(&car.mesh, w, h, 0.8)?;
    Some(hud.add_image_filtered(gpu, w as u32, h as u32, &rgba, true))
}

/// A skin's tile picture: the one a modder supplied for its model or the
/// menu picture drawn for it (D56, `dhc::book::picture_files`), else one
/// drawn from its model.
pub(super) fn skin_picture(
    hud: &mut Hud,
    gpu: &Gpu,
    huntdat: &Path,
    file: &str,
    menu: Option<usize>,
) -> Option<usize> {
    let own = c2_core::dhc::book::picture_files(file, menu)
        .into_iter()
        .find_map(|p| {
            let t = read_tga(huntdat, p.trim_start_matches("HUNTDAT/"))?;
            // An empty frame (Triassic's 10th menu picture) is no picture.
            (!c2_formats::portrait::blank_picture(&t.pixels, t.width, t.height)).then_some(t)
        });
    match own {
        Some(t) => {
            let rgba = c2_core::color::image_to_rgba8(&t.pixels, false);
            Some(hud.add_image_filtered(gpu, t.width as u32, t.height as u32, &rgba, true))
        }
        None => model_picture(hud, gpu, huntdat, file),
    }
}

pub(super) fn read_tga(dir: &Path, name: &str) -> Option<c2_formats::tga::Picture> {
    let p = find_file(dir, name)?;
    match c2_formats::tga::parse(&std::fs::read(&p).ok()?) {
        Ok(t) => Some(t),
        Err(e) => {
            tracing::warn!("{}: {e}", p.display());
            None
        }
    }
}

impl Board {
    pub(super) fn load(
        hud: &mut Hud,
        gpu: &Gpu,
        dir: &Path,
        base: &str,
        on: &str,
        map: &str,
        over: Option<(&[u8], &[u8])>,
    ) -> Self {
        // `over`: the base and lit pictures (800x600 RGBA8) to use in place
        // of the files `base` and `on` (the patched classic board).
        let mut b = Board {
            base: match over {
                Some((base, _)) => Some(hud.add_image_filtered(gpu, 800, 600, base, true)),
                None => read_tga(dir, base).map(|t| {
                    let rgba = c2_core::color::image_to_rgba8(&t.pixels, false);
                    hud.add_image_filtered(gpu, t.width as u32, t.height as u32, &rgba, true)
                }),
            },
            lit: Vec::new(),
            labels: Vec::new(),
            back: None,
            dim: false,
            hit: find_file(dir, map)
                .and_then(|p| std::fs::read(p).ok())
                .filter(|h| h.len() == 400 * 300)
                .unwrap_or_default(),
        };
        let rgba = match over {
            Some((_, on)) => on.to_vec(),
            None => match read_tga(dir, on).filter(|t| t.width == 800 && t.height == 600) {
                Some(on) => c2_core::color::image_to_rgba8(&on.pixels, false),
                None => return b,
            },
        };
        if b.hit.is_empty() {
            return b;
        }
        // Bounding box of each region, in hit-map pixels.
        let mut bb = vec![(usize::MAX, usize::MAX, 0, 0); 256];
        for (i, &r) in b.hit.iter().enumerate() {
            if r != 0 {
                let (x, y) = (i % 400, i / 400);
                let e = &mut bb[r as usize];
                *e = (e.0.min(x), e.1.min(y), e.2.max(x), e.3.max(y));
            }
        }
        b.lit = vec![None; 256];
        for (r, &(x0, y0, x1, y1)) in bb.iter().enumerate() {
            if x0 == usize::MAX {
                continue;
            }
            let (px, py, w, h) = (x0 * 2, y0 * 2, (x1 - x0 + 1) * 2, (y1 - y0 + 1) * 2);
            let mut cut = vec![0u8; w * h * 4];
            for y in 0..h {
                for x in 0..w {
                    let (cx, cy) = (px + x, py + y);
                    if b.hit[cy / 2 * 400 + cx / 2] as usize == r {
                        let s = (cy * 800 + cx) * 4;
                        let d = (y * w + x) * 4;
                        cut[d..d + 4].copy_from_slice(&rgba[s..s + 4]);
                    }
                }
            }
            let id = hud.add_image_filtered(gpu, w as u32, h as u32, &cut, true);
            b.lit[r] = Some((id, (px as f32, py as f32, w as f32, h as f32)));
        }
        b
    }

    /// The region under canvas point `p` (0 = none).
    pub(super) fn region(&self, p: Option<(f32, f32)>) -> u8 {
        let Some((x, y)) = p else { return 0 };
        if !(0.0..CW).contains(&x) || !(0.0..CH).contains(&y) || self.hit.is_empty() {
            return 0;
        }
        self.hit[(y as usize / 2) * 400 + x as usize / 2]
    }

    /// Canvas point `p` moved onto the nearest region within `reach` canvas
    /// pixels when it is on none: a finger covers more than the board's
    /// small buttons. `p` itself when it is on a region or none is near.
    /// Only regions `live` accepts are reached for: a slot the screen leaves
    /// blank (the classic MORE page's) has no hit area to snap onto.
    pub(super) fn snap(&self, p: (f32, f32), reach: f32, live: impl Fn(u8) -> bool) -> (f32, f32) {
        if self.hit.is_empty() || self.region(Some(p)) != 0 {
            return p;
        }
        let step = reach.max(0.0) as i32 / 2;
        let (cx, cy) = ((p.0 / 2.0).floor() as i32, (p.1 / 2.0).floor() as i32);
        let mut best: Option<(i32, (f32, f32))> = None;
        for dy in -step..=step {
            for dx in -step..=step {
                let (x, y) = (cx + dx, cy + dy);
                if !(0..400).contains(&x) || !(0..300).contains(&y) {
                    continue;
                }
                let d = dx * dx + dy * dy;
                let r = self.hit[(y * 400 + x) as usize];
                if d <= step * step && r != 0 && live(r) && best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, (x as f32 * 2.0 + 1.0, y as f32 * 2.0 + 1.0)));
                }
            }
        }
        best.map_or(p, |(_, at)| at)
    }
}

/// How far, in canvas pixels, a touch reaches for a button it missed. The
/// PC's smallest buttons are 34 canvas px tall (MD_MAP, MR_MAP); with this
/// reach a finger's target is about 74 px, roughly 9 mm on a 6-inch
/// 1080p screen letterboxed at 1.8x (about 0.12 mm per canvas px).
pub(super) const TOUCH_REACH: f32 = 20.0;

#[cfg(test)]
mod snap_tests {
    use super::*;

    fn board_with_button() -> Board {
        let mut hit = vec![0u8; 400 * 300];
        // A button 20x10 hit-map pixels (40x20 canvas) at (100, 100).
        for y in 100..110 {
            for x in 100..120 {
                hit[y * 400 + x] = 3;
            }
        }
        Board {
            hit,
            ..Board::default()
        }
    }

    #[test]
    fn a_touch_just_outside_a_button_lands_on_it() {
        let b = board_with_button();
        // Canvas (200, 210) is on the button's left edge (x = 200); 18 canvas
        // pixels left of it is inside the reach, 30 is not.
        let all = |_| true;
        assert_eq!(b.region(Some((182.0, 210.0))), 0);
        let at = b.snap((182.0, 210.0), TOUCH_REACH, all);
        assert_eq!(b.region(Some(at)), 3);
        assert_eq!(b.snap((170.0, 210.0), TOUCH_REACH, all), (170.0, 210.0));
        // On the button already: unchanged.
        assert_eq!(b.snap((210.0, 210.0), TOUCH_REACH, all), (210.0, 210.0));
    }

    /// The classic MORE page's slots touch one another (the main board's
    /// hit map), and a blank slot keeps its region there: a finger near it
    /// lands on the offered slot beside it, or stays where it is.
    #[test]
    fn a_touch_never_snaps_onto_a_blank_slot() {
        let mut hit = vec![0u8; 400 * 300];
        // Slot 1 (blank) on rows 100..110, slot 2 (offered) on 110..120.
        for y in 100..120 {
            for x in 100..120 {
                hit[y * 400 + x] = if y < 110 { 1 } else { 2 };
            }
        }
        let b = Board {
            hit,
            ..Board::default()
        };
        let offered = |r: u8| r == 2;
        // Left of the board, on slot 1's last row: slot 1 is nearest.
        let p = (186.0, 218.0);
        assert_eq!(b.region(Some(b.snap(p, TOUCH_REACH, |_| true))), 1);
        assert_eq!(b.region(Some(b.snap(p, TOUCH_REACH, offered))), 2);
        // Beside slot 1's top row, slot 2 is out of reach: no snap at all.
        let top = (190.0, 200.0);
        assert_eq!(b.region(Some(b.snap(top, TOUCH_REACH, |_| true))), 1);
        assert_eq!(b.snap(top, TOUCH_REACH, offered), top);
    }

    /// The statistics header (region 6) is a button of the main board, but
    /// the classic MORE page has five slots only: a finger beside it never
    /// reaches for region 6 there, and does on the main board.
    #[test]
    fn a_touch_reaches_the_statistics_header_only_on_the_main_board() {
        let mut hit = vec![0u8; 400 * 300];
        for y in 0..20 {
            for x in 300..390 {
                hit[y * 400 + x] = 6;
            }
        }
        let b = Board {
            hit,
            ..Board::default()
        };
        let p = (590.0, 20.0);
        let page_slots = |r: u8| (1..=5).contains(&r);
        assert_eq!(b.region(Some(b.snap(p, TOUCH_REACH, |_| true))), 6);
        assert_eq!(b.snap(p, TOUCH_REACH, page_slots), p);
    }
}

/// The classic MORE page (`patch.rs`): the main board's art with every
/// button's wording erased, and the wording of each as sprites drawn over it.
#[derive(Default)]
pub(super) struct MorePage {
    pub(super) board: Board,
    /// Region, canvas box, idle and hover sprite of each button's wording.
    pub(super) labels: Vec<(u8, Rect, usize, usize)>,
    /// Buttons whose art could not be read: region and box, to be badged.
    pub(super) badges: Vec<(u8, Rect)>,
}
