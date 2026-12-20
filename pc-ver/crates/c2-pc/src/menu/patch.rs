//! The classic main board's button lettering, changed in memory. When MORE
//! is offered, OPTIONS becomes MORE on the main board and the other four
//! buttons are lettered in the same face (HUNT, TROPHY, CREDITS, QUIT), and
//! the MORE page is the same board with its five buttons relettered
//! (OPTIONS, SURVIVAL, HARDCORE HUNT, MISSIONS, GO BACK; [`PAGE_TEXT`]).
//!
//! The board is baked art (`MENUM`, `MENUM_ON`, `MENUS`, 800x600) with a hit
//! map (`MAIN_MAP.RAW`, regions 1 to 5 = hunt, options, trophy, credits,
//! quit), so the lettering cannot be changed by drawing a label. The wording is erased by vertical
//! margin-strip mirror-tiling (a clean strip beside the text is mirrored
//! across it, so bevels, shading and grain continue; no blur, which would
//! smear the bright letters into a cloud) and "MORE" is stamped in the
//! button's own idle and hover colours with a vendored display face (Cinzel,
//! SIL OFL 1.1: `assets/fonts/Cinzel-OFL.txt`). Nothing is written to the
//! game folder. When the art does not look like a button this can read (see
//! [`plan`]), the art stays and a drawn badge stands in ([`Prepared::Badge`],
//! [`Page::badges`]). The page's wording is returned as transparent sprites
//! over the erased art, so a slot the pack does not offer simply stays blank.

use super::wording as w;
use super::*;
use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont, VariableFont};

pub(super) const W: usize = 800;
pub(super) const H: usize = 600;
/// The hit map's options region.
const REGION: u8 = 2;
/// Weight of the lettering (the face ranges 400 to 900); stems come out 6 px at the vanilla size.
const WEIGHT: f32 = 800.0;
/// Share of the old wording's measured height used for the new capitals. The
/// measured box includes the bevel and the overshoot of round letters, so the
/// vanilla capitals are about 0.84 of it (23 px of 27 on the main board).
const CAP_SCALE: f32 = 0.84;
const FONT: &[u8] = include_bytes!("../../assets/fonts/Cinzel.ttf");
/// Summed channel difference (idle vs hover) of a pixel that belongs to the text.
const LIT: i32 = 60;
/// Fewest text pixels a plate must show to be trusted as having wording.
const MIN_LIT: usize = 40;
/// Gap between two columns of text pixels that still belong to one word.
const WORD_GAP: usize = 8;
/// The narrower gap that separates a medallion from wording set close to it.
const RING_GAP: usize = 4;
/// Margin kept around the text, and the width of the soft seam.
const PAD: usize = 4;
const FEATHER: usize = 3;
/// Narrowest clean strip worth mirroring.
const MIN_STRIP: usize = 6;
const MAX_STRIP: usize = 64;
/// Strip texture (see [`texture`]) from which a plate counts as camouflage:
/// it is repeated, not mirrored, and its margin rows are smoothed.
const TEXTURED: f32 = 10.0;
/// Overlap of two repeats of the strip, and the reach of the margin-row smoothing.
const CROSSFADE: usize = 8;
/// Far-end strip columns checked for the plate border, and how far (of 255)
/// from the strip's median brightness one must be to count as border.
const BORDER_COLS: usize = 3;
const BORDER_DEV: f32 = 14.0;
const SMOOTH: usize = 10;
/// Smallest fill of its bounding box that a button may have.
const MIN_FILL: f32 = 0.85;
/// Space kept between new wording and the plate's right border.
const FIT_MARGIN: usize = 14;

/// The three 800x600 RGBA8 pictures of the board that show the button.
#[derive(Clone)]
pub(super) struct Art {
    pub idle: Vec<u8>,
    pub hover: Vec<u8>,
    pub stats: Vec<u8>,
}

/// The MORE page's wording, top to bottom: the main board's regions 1 to 5.
pub(super) const PAGE_TEXT: [&str; 5] = [
    w::OPTIONS,
    w::SURVIVAL,
    w::HARDCORE_HUNT,
    w::MISSIONS,
    w::GO_BACK,
];

/// The main board's region 4 wording where the Fallen Kings Dinopedia art
/// stands: the Android build cannot run the Dinopedia, so its button says so.
pub(super) const INCOMPATIBLE_REGION: u8 = 4;
pub(super) const INCOMPATIBLE_TEXT: &str = w::INCOMPATIBLE;

/// Everything [`prepare`] makes from the board's art.
pub(super) struct Patch {
    /// The main board: OPTIONS lettered MORE.
    pub main: Prepared,
    pub page: Page,
    /// The main board without MORE, for a board whose OPTIONS stays: the
    /// art with [`INCOMPATIBLE_TEXT`] on region 4 when that was asked for.
    pub plain: Option<Art>,
}

/// One MORE page button's lettering: RGBA sprites (straight alpha) the size
/// of the region's box, in the idle and the hover colour.
pub(super) struct PageLabel {
    pub region: u8,
    pub rect: Rect,
    pub idle: Vec<u8>,
    pub hover: Vec<u8>,
}

/// The MORE page: the board with every button's wording erased, and the
/// wording of each as a sprite. A button whose art cannot be read keeps its
/// wording and is listed in `badges` (region and box) to be covered by a
/// drawn badge.
pub(super) struct Page {
    pub idle: Vec<u8>,
    pub hover: Vec<u8>,
    pub labels: Vec<PageLabel>,
    pub badges: Vec<(u8, Rect)>,
}

/// What loading the board's art for the MORE button came to.
pub(super) enum Prepared {
    /// The art, with MORE where OPTIONS was.
    Patched(Art),
    /// The art could not be read as a lettered button: it stays as it is
    /// and a drawn MORE badge covers the button's rectangle.
    Badge(Rect),
}

/// An inclusive pixel box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bx {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

impl Bx {
    fn w(&self) -> usize {
        self.x1 - self.x0 + 1
    }
    fn h(&self) -> usize {
        self.y1 - self.y0 + 1
    }
    fn rect(&self) -> Rect {
        (
            self.x0 as f32,
            self.y0 as f32,
            self.w() as f32,
            self.h() as f32,
        )
    }
}

/// Where the clean strip that is mirrored over the text lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Strip {
    /// Right of the erased box: `x0`.., `w` wide.
    Right(usize, usize),
    /// Left of it, ending just before the box: `w` wide.
    Left(usize, usize),
    /// None beside it: blend the rows above and below.
    Vertical,
}

/// Everything the erase and the stamp need, measured from the art.
#[derive(Debug)]
struct Plan {
    button: Bx,
    erase: Bx,
    text: Bx,
    strip: Strip,
    /// The button has a medallion left of its wording, which stays left-aligned.
    medallion: bool,
    /// The room inside the plate border, left and right.
    lo: usize,
    hi: usize,
    idle_fg: [u8; 3],
    hover_fg: [u8; 3],
}

/// Reads the board's art from `dir` and makes the MORE button and page;
/// `None` when the board is missing or not the 800x600 one (left untouched).
/// `incompatible` also letters region 4 [`INCOMPATIBLE_TEXT`] (see
/// [`Patch::plain`]).
pub(super) fn prepare(dir: &Path, incompatible: bool) -> Option<Patch> {
    let rgba = |name: &str| {
        let t = board::read_tga(dir, name).filter(|t| t.width == W && t.height == H)?;
        Some(c2_core::color::image_to_rgba8(&t.pixels, false))
    };
    let hit = std::fs::read(find_file(dir, "MAIN_MAP.RAW")?)
        .ok()
        .filter(|h| h.len() == W / 2 * (H / 2))?;
    let art = Art {
        idle: rgba("MENUM.TGA")?,
        hover: rgba("MENUM_ON.TGA")?,
        stats: rgba("MENUS.TGA")?,
    };
    let page = build_page(&art.idle, &art.hover, &hit)?;
    let mut plain = None;
    if incompatible {
        let mut relabelled = art.clone();
        if stamp_wording(
            &mut relabelled,
            &hit,
            INCOMPATIBLE_REGION,
            INCOMPATIBLE_TEXT,
        )
        .is_some()
        {
            plain = Some(relabelled);
        }
    }
    let main = match lettered_main(&art, &hit, incompatible).or_else(|| {
        // Only MORE: the fallback when a sibling button will not letter.
        let mut only_more = plain.clone().unwrap_or_else(|| art.clone());
        replace_options(&mut only_more, &hit).map(|()| only_more)
    }) {
        Some(main) => Prepared::Patched(main),
        None => Prepared::Badge(button_box(&hit, REGION)?.0.rect()),
    };
    Some(Patch { main, page, plain })
}

/// The main board when MORE replaces OPTIONS: OPTIONS lettered MORE, and
/// HUNT, TROPHY, the fourth button (CREDITS, or INCOMPATIBLE where the
/// Dinopedia cannot run) and QUIT lettered in the same face, so the five
/// align. `None` (the art untouched) unless all five letter.
fn lettered_main(art: &Art, hit: &[u8], incompatible: bool) -> Option<Art> {
    let fourth = if incompatible {
        INCOMPATIBLE_TEXT
    } else {
        w::CREDITS
    };
    let labels = [
        (REGION, w::MORE),
        (1, w::HUNT),
        (3, w::TROPHY),
        (INCOMPATIBLE_REGION, fourth),
        (5, w::QUIT),
    ];
    // One face for all five: OPTIONS' size and offset (its own ink is the
    // vanilla cap height; QUIT's tail would otherwise enlarge its label),
    // condensed to the smallest size that fits every label, so the longest
    // wording (INCOMPATIBLE) sets the size for all of them.
    let font = font()?;
    let mut m = metrics(&font, &plan(&art.idle, &art.hover, hit, REGION)?)?;
    for (region, text) in labels {
        let p = plan(&art.idle, &art.hover, hit, region)?;
        m.size = m.size.min(fit_size(&font, &p, text, m.size));
    }
    let mut main = art.clone();
    for (region, text) in labels {
        stamp_wording_with(&mut main, hit, region, text, Some(m))?;
    }
    Some(main)
}

/// Replaces the OPTIONS wording on all three pictures with MORE. `None`
/// (the art untouched) when the button cannot be read with confidence.
pub(super) fn replace_options(art: &mut Art, hit: &[u8]) -> Option<()> {
    stamp_wording(art, hit, REGION, w::MORE)
}

/// Replaces region `region`'s wording on all three pictures with `text`.
/// `None` (the art untouched) when the button cannot be read with confidence
/// or the wording does not fit its plate.
fn stamp_wording(art: &mut Art, hit: &[u8], region: u8, text: &str) -> Option<()> {
    stamp_wording_with(art, hit, region, text, None)
}

/// [`stamp_wording`] at the given metrics (`None`: the plate's own).
fn stamp_wording_with(
    art: &mut Art,
    hit: &[u8],
    region: u8,
    text: &str,
    m: Option<Metrics>,
) -> Option<()> {
    let full = W * H * 4;
    if art.idle.len() != full || art.hover.len() != full || art.stats.len() != full {
        return None;
    }
    let plan = plan(&art.idle, &art.hover, hit, region)?;
    let font = font()?;
    let cov = match m {
        Some(m) => lettering_with(&font, &plan, text, m)?,
        None => lettering(&font, &plan, text)?,
    };
    let (mut idle, mut hover, mut stats) = (art.idle.clone(), art.hover.clone(), art.stats.clone());
    for img in [&mut idle, &mut hover, &mut stats] {
        erase(img, plan.erase, plan.strip);
    }
    stamp(&mut idle, &cov, plan.idle_fg, false);
    stamp(&mut stats, &cov, plan.idle_fg, false);
    stamp(&mut hover, &cov, plan.hover_fg, true);
    (art.idle, art.hover, art.stats) = (idle, hover, stats);
    Some(())
}

/// The buttons' lettering face: heavy (the face is variable, 400..900).
fn font() -> Option<FontRef<'static>> {
    let mut font = FontRef::try_from_slice(FONT).ok()?;
    font.set_variation(b"wght", WEIGHT);
    Some(font)
}

/// The MORE page from the main board's idle and hover art: every button
/// (regions 1 to 5) erased and its [`PAGE_TEXT`] made as sprites. `None`
/// only for art of the wrong size.
fn build_page(idle: &[u8], hover: &[u8], hit: &[u8]) -> Option<Page> {
    if idle.len() != W * H * 4 || hover.len() != W * H * 4 {
        return None;
    }
    let font = font()?;
    let mut page = Page {
        idle: idle.to_vec(),
        hover: hover.to_vec(),
        labels: Vec::new(),
        badges: Vec::new(),
    };
    for (i, text) in PAGE_TEXT.iter().enumerate() {
        let region = i as u8 + 1;
        // Measured on the original art; the buttons do not overlap.
        let read =
            plan(idle, hover, hit, region).and_then(|p| Some((lettering(&font, &p, text)?, p)));
        let Some((cov, p)) = read else {
            if let Some((b, _)) = button_box(hit, region) {
                page.badges.push((region, b.rect()));
            }
            continue;
        };
        erase(&mut page.idle, p.erase, p.strip);
        erase(&mut page.hover, p.erase, p.strip);
        page.labels.push(PageLabel {
            region,
            rect: cov.bx.rect(),
            idle: sprite(&cov, p.idle_fg, false),
            hover: sprite(&cov, p.hover_fg, true),
        });
    }
    Some(page)
}

/// Region `region`'s pixel box and how much of it the region fills.
fn button_box(hit: &[u8], region: u8) -> Option<(Bx, f32)> {
    if hit.len() != W / 2 * (H / 2) {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1, mut n) = (usize::MAX, usize::MAX, 0, 0, 0usize);
    for (i, _) in hit.iter().enumerate().filter(|(_, &r)| r == region) {
        let (x, y) = (i % (W / 2), i / (W / 2));
        (x0, y0, x1, y1, n) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y), n + 1);
    }
    if n == 0 {
        return None;
    }
    let b = Bx {
        x0: x0 * 2,
        y0: y0 * 2,
        x1: x1 * 2 + 1,
        y1: y1 * 2 + 1,
    };
    Some((b, (n * 4) as f32 / (b.w() * b.h()) as f32))
}

fn px(img: &[u8], x: usize, y: usize) -> [u8; 4] {
    let i = (y * W + x) * 4;
    [img[i], img[i + 1], img[i + 2], img[i + 3]]
}

fn set(img: &mut [u8], x: usize, y: usize, c: [u8; 3]) {
    let i = (y * W + x) * 4;
    img[i..i + 3].copy_from_slice(&c);
}

/// The colour of the lettering in `img`: the mean of the quarter of the
/// text-box pixels that differ most from the plate (the mean of the box's
/// pixels that are not wording, which the glow does not reach).
fn ink(img: &[u8], wording: &[&(usize, usize, i32)], text: Bx) -> [u8; 3] {
    let mut on = vec![false; W * H];
    for l in wording {
        on[l.1 * W + l.0] = true;
    }
    let (mut plate, mut n) = ([0usize; 3], 0usize);
    for y in text.y0..=text.y1 {
        for x in text.x0..=text.x1 {
            if !on[y * W + x] {
                let p = px(img, x, y);
                (0..3).for_each(|c| plate[c] += usize::from(p[c]));
                n += 1;
            }
        }
    }
    let plate = [0, 1, 2].map(|c| (plate[c] / n.max(1)) as i32);
    let far = |l: &(usize, usize, i32)| {
        let p = px(img, l.0, l.1);
        (0..3)
            .map(|c| (i32::from(p[c]) - plate[c]).abs())
            .sum::<i32>()
    };
    let mut v: Vec<_> = wording
        .iter()
        .map(|l| (far(l), px(img, l.0, l.1)))
        .collect();
    v.sort_by_key(|e| std::cmp::Reverse(e.0));
    v.truncate((v.len() / 4).max(1));
    [0, 1, 2].map(|c| (v.iter().map(|e| usize::from(e.1[c])).sum::<usize>() / v.len()) as u8)
}

/// Measures the button; `None` when it is not a lettered, rectangular plate
/// with a clean strip (or clean rows) to mirror.
fn plan(idle: &[u8], hover: &[u8], hit: &[u8], region: u8) -> Option<Plan> {
    let (button, fill) = button_box(hit, region)?;
    if fill < MIN_FILL {
        return None;
    }
    // The pixels the hover changes: the wording (and its glow).
    let mut lit = Vec::new();
    for y in button.y0..=button.y1 {
        for x in button.x0..=button.x1 {
            if hit[(y / 2) * (W / 2) + x / 2] != region {
                continue;
            }
            let (a, b) = (px(idle, x, y), px(hover, x, y));
            let d: i32 = (0..3)
                .map(|c| (i32::from(a[c]) - i32::from(b[c])).abs())
                .sum();
            if d >= LIT {
                lit.push((x, y, d));
            }
        }
    }
    if lit.len() < MIN_LIT {
        return None;
    }
    // Word runs by column; a first run well apart from the rest, within the
    // button's height of its left edge, is a medallion (not wording).
    let mut cols = vec![false; W];
    for &(x, _, _) in &lit {
        cols[x] = true;
    }
    let runs_with = |from: usize, gap: usize| {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for x in (from..=button.x1).filter(|&x| cols[x]) {
            match runs.last_mut() {
                Some(r) if x - r.1 <= gap => r.1 = x,
                _ => runs.push((x, x)),
            }
        }
        runs
    };
    let mut runs = runs_with(button.x0, WORD_GAP);
    // A ring set close to its wording (CREDITS, QUIT) merges with it under
    // the word gap: split off a ring-sized first run at a narrower gap.
    let reach = button.x0 + button.h() * 6 / 5;
    if let Some(&ring) = runs_with(button.x0, RING_GAP).first() {
        let near = ring.0 <= button.x0 + button.h() / 4 && ring.1 <= reach;
        if runs[0].1 > ring.1 && near && ring.1 - ring.0 >= button.h() / 2 {
            let mut split = vec![ring];
            split.extend(runs_with(ring.1 + 1, WORD_GAP));
            runs = split;
        }
    }
    let medallion = runs.len() >= 2 && runs[0].1 - button.x0 <= button.h() * 6 / 5;
    let text_x0 = if medallion { runs[1].0 } else { runs[0].0 };
    let wording: Vec<_> = lit.iter().filter(|l| l.0 >= text_x0).collect();
    if wording.len() < MIN_LIT {
        return None;
    }
    let text = Bx {
        x0: text_x0,
        y0: wording.iter().map(|l| l.1).min()?,
        x1: wording.iter().map(|l| l.0).max()?,
        y1: wording.iter().map(|l| l.1).max()?,
    };
    // The wording's colour in each state.
    let (idle_fg, hover_fg) = (ink(idle, &wording, text), ink(hover, &wording, text));

    // The box to erase and the clean room around it, inside the plate border.
    let inset = (button.h() / 8).max(4);
    let lo = if medallion {
        runs[0].1 + 3
    } else {
        button.x0 + inset
    };
    let hi = button.x1.saturating_sub(inset);
    let erase = Bx {
        x0: text.x0.saturating_sub(PAD).max(lo),
        y0: text.y0.saturating_sub(PAD).max(button.y0 + 1),
        x1: (text.x1 + PAD).min(hi),
        y1: (text.y1 + PAD).min(button.y1 - 1),
    };
    let right = hi.saturating_sub(erase.x1);
    let left = erase.x0.saturating_sub(lo);
    let strip = if right >= MIN_STRIP {
        Strip::Right(erase.x1 + 1, right.min(MAX_STRIP))
    } else if left >= MIN_STRIP {
        Strip::Left(erase.x0 - left.min(MAX_STRIP), left.min(MAX_STRIP))
    } else if erase.y0 >= button.y0 + 3 && erase.y1 + 3 <= button.y1 {
        Strip::Vertical
    } else {
        return None;
    };
    let strip = trim_border(idle, erase, strip);
    Some(Plan {
        button,
        erase,
        text,
        strip,
        medallion,
        lo,
        hi,
        idle_fg,
        hover_fg,
    })
}

/// Mean brightness of column `x` over the rows of `e`.
fn column_mean(img: &[u8], e: Bx, x: usize) -> f32 {
    let sum: f32 = (e.y0..=e.y1)
        .map(|y| {
            px(img, x, y)[..3]
                .iter()
                .map(|&c| f32::from(c))
                .sum::<f32>()
        })
        .sum();
    sum / (3 * e.h()) as f32
}

/// The strip without the plate's own border: its far end can reach the
/// bright inner frame line, which repeating would copy into the erased box
/// as vertical lines. Drops far-end columns while one of the last
/// [`BORDER_COLS`] departs from the strip's median by over [`BORDER_DEV`].
fn trim_border(img: &[u8], e: Bx, strip: Strip) -> Strip {
    let (x0, w, right) = match strip {
        Strip::Right(x, w) => (x, w, true),
        Strip::Left(x, w) => (x, w, false),
        Strip::Vertical => return strip,
    };
    let v: Vec<f32> = (x0..x0 + w).map(|x| column_mean(img, e, x)).collect();
    let mut sorted = v.clone();
    sorted.sort_by(f32::total_cmp);
    let median = sorted[w / 2];
    let odd = |i: usize| (v[i] - median).abs() > BORDER_DEV;
    let mut keep = w;
    while keep > MIN_STRIP {
        let far = |k: usize| if right { keep - 1 - k } else { w - keep + k };
        if (0..BORDER_COLS).any(|k| odd(far(k))) {
            keep -= 1;
        } else {
            break;
        }
    }
    match strip {
        Strip::Right(x, _) => Strip::Right(x, keep),
        _ => Strip::Left(x0 + w - keep, keep),
    }
}

/// Spread (standard deviation) of the strip's column brightness: flat
/// plates stay under 9, the camouflage plates of Fallen Kings read 10 to 24.
fn texture(img: &[u8], e: Bx, strip: Strip) -> f32 {
    let (x0, x1) = match strip {
        Strip::Right(x, w) | Strip::Left(x, w) => (x, x + w - 1),
        Strip::Vertical => (e.x0, e.x1),
    };
    let v: Vec<f32> = (x0..=x1).map(|x| column_mean(img, e, x)).collect();
    let mean = v.iter().sum::<f32>() / v.len() as f32;
    (v.iter().map(|a| (a - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt()
}

/// Colour of `a` and `b` mixed `t` (0 = `a`).
fn mix(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    [0, 1, 2, 3].map(|c| (f32::from(a[c]) * (1.0 - t) + f32::from(b[c]) * t).round() as u8)
}

/// Row `y` averaged over `x` +- [`SMOOTH`]: the margin rows of a camouflage
/// plate (clean of wording) without their blobs, so the rows blended
/// across the erased box do not streak.
fn smooth_row(img: &[u8], x: usize, y: usize) -> [u8; 4] {
    let (lo, hi) = (x.saturating_sub(SMOOTH), (x + SMOOTH).min(W - 1));
    let n = (hi - lo + 1) as u32;
    [0, 1, 2, 3].map(|c| ((lo..=hi).map(|i| u32::from(px(img, i, y)[c])).sum::<u32>() / n) as u8)
}

/// The strip sample for `d` pixels from the box edge, tiled by translation
/// (not mirrored) with a [`CROSSFADE`] at each repeat: a camouflage plate
/// mirrored shows paired blobs and folds, a repeated one only a soft seam.
fn repeat_at(strip: Strip, d: usize, sample: impl Fn(usize) -> [u8; 4]) -> [u8; 4] {
    let w = match strip {
        Strip::Right(_, w) | Strip::Left(_, w) => w,
        Strip::Vertical => return sample(0),
    };
    let fade = CROSSFADE.min(w / 3);
    let period = w - fade;
    let j = d % period;
    if d < period || j >= fade {
        sample(j)
    } else {
        // Continues the previous repeat's end into this repeat's start.
        mix(
            sample(j + period),
            sample(j),
            (j + 1) as f32 / (fade + 1) as f32,
        )
    }
}

/// Index `j` bounced back and forth over `0..n`: 0 1 2 2 1 0 0 1 ...
fn pingpong(j: usize, n: usize) -> usize {
    let m = j % (2 * n);
    if m < n {
        m
    } else {
        2 * n - 1 - m
    }
}

/// Paints the clean strip, mirrored and tiled (repeated on a textured plate),
/// over box `e`; the box's edges
/// blend into what was there over [`FEATHER`] pixels.
fn erase(img: &mut [u8], e: Bx, strip: Strip) {
    let src = img.to_vec();
    let textured = texture(&src, e, strip) >= TEXTURED;
    for y in e.y0..=e.y1 {
        for x in e.x0..=e.x1 {
            let tiled = match strip {
                Strip::Right(x0, _) if textured => {
                    repeat_at(strip, e.x1 - x, |j| px(&src, x0 + j, y))
                }
                Strip::Left(x0, w) if textured => {
                    repeat_at(strip, x - e.x0, |j| px(&src, x0 + w - 1 - j, y))
                }
                Strip::Right(x0, w) => px(&src, x0 + pingpong(e.x1 - x, w), y),
                Strip::Left(x0, w) => px(&src, x0 + w - 1 - pingpong(x - e.x0, w), y),
                Strip::Vertical => {
                    let row = |y| {
                        if textured {
                            smooth_row(&src, x, y)
                        } else {
                            px(&src, x, y)
                        }
                    };
                    let t = (y - e.y0 + 1) as f32 / (e.y1 - e.y0 + 2) as f32;
                    mix(row(e.y0 - 1), row(e.y1 + 1), t)
                }
            };
            let edge = (x - e.x0).min(e.x1 - x).min(y - e.y0).min(e.y1 - y);
            let a = ((edge + 1) as f32 / (FEATHER + 1) as f32).min(1.0);
            let old = px(&src, x, y);
            set(
                img,
                x,
                y,
                [0, 1, 2].map(|c| {
                    (f32::from(tiled[c]) * a + f32::from(old[c]) * (1.0 - a)).round() as u8
                }),
            );
        }
    }
}

/// Coverage (0..1) of the lettering over the button's pixel box.
struct Coverage {
    bx: Bx,
    data: Vec<f32>,
}

/// `text` in the face, as tall as the old wording's capitals, aligned as
/// they were (left beside a medallion, else centred), and condensed in size
/// to fit the room inside the plate border when it is longer.
/// Where a button's lettering goes: its size, and its centre's offset from
/// the plate's centre.
#[derive(Clone, Copy, Debug)]
struct Metrics {
    size: f32,
    dy: f32,
}

/// The cap height of `font` at `size` px.
fn cap_height(font: &FontRef, size: f32) -> Option<f32> {
    let g = font
        .glyph_id('M')
        .with_scale_and_position(size, point(0.0, 0.0));
    font.outline_glyph(g).map(|o| o.px_bounds().height())
}

/// The metrics the plate's own wording gives: the size from its ink's
/// height, the offset from the ink's centre.
fn metrics(font: &FontRef, plan: &Plan) -> Option<Metrics> {
    let size = plan.text.h() as f32 * CAP_SCALE * 100.0 / cap_height(font, 100.0)?.max(1.0);
    let dy =
        (plan.text.y0 + plan.text.y1) as f32 / 2.0 - (plan.button.y0 + plan.button.y1) as f32 / 2.0;
    Some(Metrics { size, dy })
}

fn lettering(font: &FontRef, plan: &Plan, text: &str) -> Option<Coverage> {
    lettering_with(font, plan, text, metrics(font, plan)?)
}

/// The span a label may take inside its plate: `(left, hi)`, inclusive.
fn room(plan: &Plan) -> (usize, usize) {
    let left = if plan.medallion {
        plan.text.x0
    } else {
        plan.lo
    };
    (left, plan.hi.saturating_sub(FIT_MARGIN).max(left + 1))
}

/// The advance width of `text` at `size` px, with the letter spacing.
fn width_at(font: &FontRef, text: &str, size: f32) -> f32 {
    let n = text.chars().count().saturating_sub(1) as f32;
    let sf = font.as_scaled(PxScale::from(size));
    let adv: f32 = text.chars().map(|c| sf.h_advance(font.glyph_id(c))).sum();
    adv + size * 0.08 * n
}

/// `size`, condensed if needed so `text` fits the plate's room.
fn fit_size(font: &FontRef, plan: &Plan, text: &str, size: f32) -> f32 {
    let (left, hi) = room(plan);
    let room = (hi - left) as f32;
    let w = width_at(font, text, size);
    if w > room {
        size * room / w
    } else {
        size
    }
}

/// [`lettering`] at the given metrics, so several plates can share one face.
fn lettering_with(font: &FontRef, plan: &Plan, text: &str, m: Metrics) -> Option<Coverage> {
    let size = fit_size(font, plan, text, m.size);
    let hi = room(plan).1;
    let scale = PxScale::from(size);
    let sf = font.as_scaled(scale);
    let w = width_at(font, text, size);
    let x0 = if plan.medallion {
        plan.text.x0 as f32
    } else {
        let c = (plan.text.x0 + plan.text.x1) as f32 / 2.0 - w / 2.0;
        c.clamp(plan.lo as f32, (hi as f32 - w).max(plan.lo as f32))
    };
    let centre = (plan.button.y0 + plan.button.y1) as f32 / 2.0 + m.dy;
    let baseline = centre + cap_height(font, size)? / 2.0;
    let bx = plan.button;
    let mut data = vec![0.0f32; bx.w() * bx.h()];
    let mut pen = x0;
    for c in text.chars() {
        let id = font.glyph_id(c);
        if let Some(o) = font.outline_glyph(id.with_scale_and_position(scale, point(pen, baseline)))
        {
            let b = o.px_bounds();
            o.draw(|gx, gy, v| {
                let (x, y) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if x >= bx.x0 as i32 && y >= bx.y0 as i32 {
                    let (x, y) = (x as usize - bx.x0, y as usize - bx.y0);
                    if x < bx.w() && y < bx.h() {
                        data[y * bx.w() + x] = data[y * bx.w() + x].max(v.clamp(0.0, 1.0));
                    }
                }
            });
        }
        pen += sf.h_advance(id) + size * 0.08;
    }
    Some(Coverage { bx, data })
}

/// The lettering's alpha at (`x`, `y`) of its box; with `bloom`, under a
/// soft halo.
fn alpha(cov: &Coverage, x: usize, y: usize, bloom: bool) -> f32 {
    let (w, h) = (cov.bx.w(), cov.bx.h());
    let t = cov.data[y * w + x];
    if !bloom {
        return t;
    }
    let mut s = 0.0;
    for dy in -2i32..=2 {
        for dx in -2i32..=2 {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            if (0..w as i32).contains(&nx) && (0..h as i32).contains(&ny) {
                s += cov.data[ny as usize * w + nx as usize];
            }
        }
    }
    t.max((s / 25.0 * 1.6).min(1.0) * 0.55)
}

/// The lettering as straight-alpha RGBA the size of its box.
fn sprite(cov: &Coverage, fg: [u8; 3], bloom: bool) -> Vec<u8> {
    let (w, h) = (cov.bx.w(), cov.bx.h());
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let a = alpha(cov, x, y, bloom);
            let o = (y * w + x) * 4;
            out[o..o + 3].copy_from_slice(&fg);
            out[o + 3] = (a * 255.0).round() as u8;
        }
    }
    out
}

/// Composites the lettering in `fg`; with `bloom`, under a soft halo.
fn stamp(img: &mut [u8], cov: &Coverage, fg: [u8; 3], bloom: bool) {
    let (w, h) = (cov.bx.w(), cov.bx.h());
    for y in 0..h {
        for x in 0..w {
            let a = alpha(cov, x, y, bloom);
            if a <= 0.0 {
                continue;
            }
            let (px_, py_) = (cov.bx.x0 + x, cov.bx.y0 + y);
            let old = px(img, px_, py_);
            set(
                img,
                px_,
                py_,
                [0, 1, 2]
                    .map(|c| (f32::from(fg[c]) * a + f32::from(old[c]) * (1.0 - a)).round() as u8),
            );
        }
    }
}

#[cfg(test)]
#[path = "patch_tests.rs"]
mod tests;
