//! Drawing the Advanced DHC OS UI's carousel stages, maps and dinosaurs
//! (spec §2–§4, §8; ref1): the loadout record at the left, the carousel in
//! the middle and the highlighted item's survey at the right, under a title with the
//! account and over the points remaining. Pointer targets come from the
//! same layout ([`Menu::prep_hits`]).

use c2_core::dhc::prep::{Prep, Stage};
use c2_core::dhc::terminal::Terminal;
use c2_core::dhc::Tab;

use super::draw::{PX, SMALL};
use super::geom::{Geom, PRIMARY, TOUCH};
use super::palette::*;
use super::prep::PrepHit;
use super::previews::State;

/// A 3D preview to draw: its list, column item, window rectangle, the
/// window x range it is cut to, and its light.
pub(in crate::menu) type PrepView = (Tab, usize, (f32, f32, f32, f32), (f32, f32), f32);
use super::*;

/// The colour language (spec §8); outlines stay the terminal's green.
pub(super) const BLUE: [f32; 4] = [0.45, 0.72, 1.0, 1.0];
pub(super) const WHITE: [f32; 4] = [0.93, 0.96, 0.94, 1.0];
pub(super) const YELLOW: [f32; 4] = [1.0, 0.86, 0.3, 1.0];
const ORANGE: [f32; 4] = [1.0, 0.62, 0.2, 1.0];
pub(super) const BUTTON: [f32; 4] = [0.62, 0.13, 0.13, 1.0];
pub(super) const BUTTON_HI: [f32; 4] = [0.78, 0.2, 0.2, 1.0];

const TOP: f32 = 72.0;
const PANEL_H: f32 = 404.0;
const RECORD_W: f32 = 176.0;
const INFO_W: f32 = 252.0;
const GAP: f32 = 10.0;
/// The centred item's share of the carousel's width; a neighbour is this
/// much smaller, and shows only its inner edge.
const ITEM_W: f32 = 0.62;
const SIDE_SCALE: f32 = 0.6;
const PEEK: f32 = 0.3;
/// The bottom bar's buttons' widths (NEXT is the dinosaur stage's).
const BUTTON_W: f32 = 190.0;
const NEXT_W: f32 = 100.0;
const HUNT_W: f32 = 140.0;
const PROBE_W: f32 = 330.0;

/// How much an out-of-reach item's picture is dimmed, and the alpha of the
/// grey gradient laid over it at its top and its foot.
const GREY_DIM: f32 = 0.55;
const GREY_TOP: f32 = 0.15;
const GREY_FOOT: f32 = 0.6;

/// The points remaining's colour: orange with the whole balance left,
/// reaching red as the share left falls (spec §8, linear between them).
pub(super) fn points_colour(score: i32, remaining: i32) -> [f32; 4] {
    let left = c2_core::dhc::prep::points_left(score, remaining);
    let mut c = RED;
    for k in 0..3 {
        c[k] = RED[k] + (ORANGE[k] - RED[k]) * left;
    }
    c
}

/// Where the map stage's panels go.
#[derive(Clone, Copy)]
pub(super) struct PrepGeom {
    /// The compact sizes are in use: bigger chevrons.
    compact: bool,
    pub record: Rect,
    pub carousel: Rect,
    pub info: Rect,
    pub bottom: Rect,
}

impl PrepGeom {
    pub(super) fn new(g: Geom) -> Self {
        let mid_w = g.w - RECORD_W - INFO_W - 2.0 * GAP;
        PrepGeom {
            compact: g.compact,
            record: (g.l, TOP, RECORD_W, PANEL_H),
            carousel: (g.l + RECORD_W + GAP, TOP, mid_w, PANEL_H),
            info: (g.right() - INFO_W, TOP, INFO_W, PANEL_H),
            bottom: (g.l, TOP + PANEL_H + 8.0, g.w, 76.0),
        }
    }

    /// The centred item's box (and the 3D preview's).
    pub(super) fn centre(self) -> Rect {
        let c = self.carousel;
        let w = c.2 * ITEM_W;
        let h = (w * 0.75).min(c.3 - 110.0);
        (c.0 + (c.2 - w) / 2.0, c.1 + 44.0, w, h)
    }

    /// Item at `offset` items from the centre: its box, and how lit it is
    /// (none: off the carousel).
    pub(super) fn item(self, offset: f32) -> Option<(Rect, f32)> {
        self.item_at(offset, 0.0)
    }

    /// As `item`, the carousel slid `shift` canvas units sideways (a
    /// stage coming in or going out).
    pub(super) fn item_at(self, offset: f32, shift: f32) -> Option<(Rect, f32)> {
        let (c, mid) = (self.carousel, self.centre());
        let a = offset.abs();
        if a >= 2.0 {
            return None;
        }
        let near = a.min(1.0);
        let scale = 1.0 - (1.0 - SIDE_SCALE) * near;
        let (w, h) = (mid.2 * scale, mid.3 * scale);
        let side_w = mid.2 * SIDE_SCALE;
        // A neighbour's centre sits past the carousel's edge, so only
        // PEEK of it shows.
        let reach = c.2 / 2.0 + side_w * (0.5 - PEEK);
        let x = c.0 + c.2 / 2.0 + offset * reach - w / 2.0 + shift;
        let y = mid.1 + (mid.3 - h) / 2.0;
        let lit = if a <= 1.0 {
            1.0 - 0.65 * a
        } else {
            0.35 * (2.0 - a)
        };
        Some(((x, y, w, h), lit))
    }

    /// The canvas x range a stage's carousel shows through while it sits
    /// `d` screens off (`Prep::stage_offset`): its own window, slid with
    /// it and cut to the panel. A stage going out keeps its neighbours to
    /// itself, so none is left over the next stage's peeking neighbour.
    pub(super) fn slid_clip(self, d: f32) -> (f32, f32) {
        let c = self.carousel;
        let shift = d * c.2;
        (
            c.0.max(c.0 + shift) + 1.0,
            (c.0 + c.2).min(c.0 + c.2 + shift) - 1.0,
        )
    }

    /// How lit a stage's carousel items are while it sits `d` screens
    /// off: whole for most of the slide, fading out over the last stretch
    /// (and in over the first), so the strip of a stage going out does
    /// not linger at the panel's edge while the slide settles.
    pub(super) fn slide_light(d: f32) -> f32 {
        ((1.0 - d.abs()) / 0.3).clamp(0.0, 1.0)
    }

    /// The chevron's size: compact, as wide and tall as a finger needs.
    fn chevron(self) -> (f32, f32) {
        if self.compact {
            (TOUCH, PRIMARY)
        } else {
            (26.0, 52.0)
        }
    }

    pub(super) fn prev(self) -> Rect {
        let (c, (w, h)) = (self.carousel, self.chevron());
        (c.0 + 2.0, c.1 + c.3 / 2.0 - h / 2.0 - 14.0, w, h)
    }

    pub(super) fn next(self) -> Rect {
        let (c, (w, h)) = (self.carousel, self.chevron());
        (c.0 + c.2 - w - 2.0, c.1 + c.3 / 2.0 - h / 2.0 - 14.0, w, h)
    }

    /// The main button, at the right of the bottom bar (USE THIS MAP; ADD
    /// TO HUNT or ADD TO LOADOUT, left of NEXT; BEGIN HUNT, at the far
    /// right). Tall enough for a finger.
    pub(super) fn button(self, stage: Stage) -> Rect {
        let b = self.bottom;
        let (w, right) = match stage {
            Stage::World | Stage::Map => (BUTTON_W, 0.0),
            Stage::Dinos | Stage::Guns => (BUTTON_W, NEXT_W + 8.0),
            Stage::Gear => (HUNT_W, 0.0),
        };
        (b.0 + b.2 - 10.0 - right - w, b.1 + 10.0, w, b.3 - 20.0)
    }

    /// The other button: NEXT, right of the main one, or the observation
    /// probe, left of it.
    pub(super) fn side_button(self, stage: Stage) -> Option<Rect> {
        let b = self.bottom;
        let (w, right) = match stage {
            Stage::World | Stage::Map => return None,
            Stage::Dinos | Stage::Guns => (NEXT_W, 0.0),
            Stage::Gear => (PROBE_W, HUNT_W + 8.0),
        };
        Some((b.0 + b.2 - 10.0 - right - w, b.1 + 10.0, w, b.3 - 20.0))
    }

    /// The x where the bar's buttons begin.
    pub(super) fn buttons_left(self, stage: Stage) -> f32 {
        let main = self.button(stage).0;
        self.side_button(stage).map_or(main, |s| main.min(s.0))
    }
}

impl Menu {
    pub(super) fn prep_geom(&self) -> PrepGeom {
        PrepGeom::new(self.geom())
    }

    /// A carousel stage's pointer targets: the centred item and the
    /// button use it, a neighbour is highlighted, the chevrons browse.
    pub(super) fn prep_hits(&self) -> Vec<(Rect, PrepHit)> {
        let Some(v) = &self.term else {
            return Vec::new();
        };
        let (pg, t, stage) = (self.prep_geom(), &v.term, v.prep.stage);
        let mut out = vec![
            (self.back_rect(), PrepHit::Back),
            (pg.button(stage), PrepHit::Use),
            (pg.prev(), PrepHit::Prev),
            (pg.next(), PrepHit::Next),
        ];
        out.extend(self.record_hits(v, pg.record));
        out.extend(self.trail_hits(v, self.geom()));
        if let Some(r) = pg.side_button(stage) {
            out.push((
                r,
                if stage == Stage::Gear {
                    PrepHit::Probe
                } else {
                    PrepHit::Continue
                },
            ));
        }
        if stage == Stage::Gear {
            out[1].1 = PrepHit::Hunt;
            out.extend(self.gear_hits(v, pg));
            return out;
        }
        let h = v.prep.highlight(t, stage);
        let c = pg.carousel;
        for (i, off) in v.prep.placed(t, stage) {
            let Some((r, _)) = pg.item(off) else {
                continue;
            };
            let (x0, x1) = (r.0.max(c.0), (r.0 + r.2).min(c.0 + c.2));
            if x1 > x0 {
                let hit = if i == h {
                    PrepHit::Use
                } else {
                    PrepHit::Item(i)
                };
                out.push(((x0, r.1, x1 - x0, r.3), hit));
            }
        }
        out
    }

    /// The 3D previews to draw, farthest from the centre first: each
    /// built item the carousel shows, as its list, column item, window
    /// rectangle, window x range of the panel it is cut to, and light.
    pub(in crate::menu) fn prep_view_rects(&self) -> Vec<PrepView> {
        let Some(v) = self.term.as_ref().filter(|_| self.prep_shown()) else {
            return Vec::new();
        };
        let (s, ox, oy) = self.canvas();
        let pg = self.prep_geom();
        let c = pg.carousel;
        let mut out = Vec::new();
        for (stage, d) in v.prep.shown() {
            if matches!(stage, Stage::Gear | Stage::World) {
                continue;
            }
            let (x0, x1) = pg.slid_clip(d);
            if x1 <= x0 {
                continue;
            }
            let clip = (ox + x0 * s, ox + x1 * s);
            let tab = stage.tab();
            let mut order = v.prep.placed(&v.term, stage);
            order.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
            for (i, off) in order {
                let Some(&item) = v.map[tab.index()].get(i) else {
                    continue;
                };
                if v.previews.state(tab, item) != State::Ready {
                    continue;
                }
                let Some((r, lit)) = pg.item_at(off, d * c.2) else {
                    continue;
                };
                // Dark models would still cover the list rising under them.
                let dim = v.prep.dim(stage, d);
                if dim < 0.3 {
                    continue;
                }
                // Nor leave a dark sliver at the edge as their stage goes
                // (dimmed models draw near black, not see-through).
                let edge = PrepGeom::slide_light(d);
                if edge < 0.5 {
                    continue;
                }
                let lit = lit * dim * edge;
                out.push((
                    tab,
                    item,
                    (ox + r.0 * s, oy + r.1 * s, r.2 * s, r.3 * s),
                    clip,
                    lit,
                ));
            }
        }
        out
    }

    /// Picture `id` fitted into `r` (aspect kept, centred), cut to the
    /// columns `clip` spans, tinted `k` (1: as drawn).
    fn prep_picture(
        &self,
        out: &mut Vec<Sprite>,
        id: Option<usize>,
        r: Rect,
        clip: (f32, f32),
        k: f32,
    ) {
        let Some((id, pw, ph)) =
            id.and_then(|i| self.hud.image(i).map(|im| (i, im.w as f32, im.h as f32)))
        else {
            self.prep_clipped_fill(out, r, clip, [0.0, 0.0, 0.0, 0.5 * k]);
            return;
        };
        if pw <= 0.0 || ph <= 0.0 {
            return;
        }
        let f = (r.2 / pw).min(r.3 / ph);
        let (w, h) = (pw * f, ph * f);
        let (x, y) = (r.0 + (r.2 - w) / 2.0, r.1 + (r.3 - h) / 2.0);
        let (x0, x1) = (x.max(clip.0), (x + w).min(clip.1));
        if x1 <= x0 {
            return;
        }
        let (s, ox, oy) = self.canvas();
        out.push(Sprite {
            size: Some([(x1 - x0) * s, h * s]),
            uv: [(x0 - x) / w, 0.0, (x1 - x) / w, 1.0],
            color: [k, k, k, 1.0],
            ..Sprite::new(id, ox + x0 * s, oy + y * s, 1.0)
        });
    }

    /// The grey vertical gradient over an item out of reach: light at the
    /// top, heavier at the foot, as in the phone menus' greyed items.
    fn prep_grey(&self, out: &mut Vec<Sprite>, r: Rect, clip: (f32, f32), k: f32) {
        const STRIPS: usize = 8;
        let h = r.3 / STRIPS as f32;
        for n in 0..STRIPS {
            let a = (GREY_TOP + (GREY_FOOT - GREY_TOP) * n as f32 / (STRIPS - 1) as f32) * k;
            let strip = (r.0, r.1 + h * n as f32, r.2, h + 0.5);
            self.prep_clipped_fill(out, strip, clip, [0.45, 0.45, 0.45, a]);
        }
    }

    pub(super) fn prep_clipped_fill(
        &self,
        out: &mut Vec<Sprite>,
        r: Rect,
        clip: (f32, f32),
        c: [f32; 4],
    ) {
        let (x0, x1) = (r.0.max(clip.0), (r.0 + r.2).min(clip.1));
        if x1 > x0 {
            self.fill(out, (x0, r.1, x1 - x0, r.3), c);
        }
    }

    /// A carousel stage.
    pub(super) fn draw_prep(&self, out: &mut Vec<Sprite>) {
        let Some(v) = &self.term else { return };
        let (t, prep) = (&v.term, &v.prep);
        let (g, pg) = (self.geom(), self.prep_geom());
        self.term_frame(out);
        self.prep_title(out, t, prep, g);
        // The panels stay put; what is in them slides (spec §9): the
        // carousel sideways, the equipment up from below, the survey
        // down from above as the last one goes up.
        self.term_panel(out, pg.carousel);
        self.fill(out, pg.info, BG());
        self.term_panel(out, pg.info);
        for (stage, d) in prep.shown() {
            // One goes before the other comes: each is only there for
            // the half of the slide nearest its own stage.
            let fade = (1.0 - 2.0 * d.abs()).clamp(0.0, 1.0);
            let start = out.len();
            if stage == Stage::Gear {
                self.prep_gear(out, v, pg);
                self.prep_motion(out, start, (0.0, d * 70.0), fade, pg.carousel);
            } else if stage == Stage::World {
                self.prep_worlds(out, v, pg, d);
            } else {
                self.prep_carousel(out, v, pg, stage, d);
            }
            let start = out.len();
            self.prep_info(out, v, pg, stage);
            self.prep_motion(out, start, (0.0, -d.abs() * 48.0), fade, pg.info);
        }
        self.prep_record(out, v, pg.record);
        self.prep_bottom(out, t, pg, prep.stage);
        // With the button hints on (Options), each button carries its
        // key and the status bar keeps only Back.
        let pad = self.pad_used;
        let hints = match (self.pc.hints != 0, prep.stage, pad) {
            (true, _, true) => "[B] BACK",
            (true, _, false) => "[ESC] BACK",
            (false, Stage::World, true) => "[B] BACK   D-PAD BROWSE   [A]/[R] USE THIS WORLD",
            (false, Stage::World, false) => {
                "[ESC] BACK   LEFT/RIGHT or wheel BROWSE   ENTER USE THIS WORLD"
            }
            (false, Stage::Map, true) => "[B] BACK   D-PAD BROWSE   [A]/[R] USE THIS MAP",
            (false, Stage::Map, false) => {
                "[ESC] BACK   LEFT/RIGHT or wheel BROWSE   ENTER USE THIS MAP"
            }
            (false, Stage::Gear, true) => "[B] BACK  [A] PICK  [X] TIME  [START] HUNT  [Y] OBSERVE",
            (false, Stage::Gear, false) => {
                "[ESC] BACK  UP/DOWN  ENTER PICK  T TIME  Q TRANQ  F HUNT  O OBSERVE"
            }
            (false, _, true) => "[B] BACK   D-PAD BROWSE   [A] ADD   [R] NEXT",
            (false, _, false) => "[ESC] BACK   LEFT/RIGHT BROWSE   SPACE ADD   ENTER NEXT",
        };
        self.term_status(out, hints, &format!("POINTS LEFT {}", t.remaining()));
    }

    /// Where each stage's name sits in the trail along the top, beside the
    /// corporation's name: the stage, its label, and its x and width.
    pub(super) fn trail(
        &self,
        t: &Terminal,
        prep: &Prep,
        g: Geom,
    ) -> Vec<(Stage, &'static str, f32, f32)> {
        let corp = "DINOHUNT CORP // DHC-OS";
        // Compact: past the Back button at the top left (`term_frame`).
        let mut x = g.l + self.sized(self.text_width(PX, corp) + 24.0, 144.0);
        let worlds = !prep.groups(t).is_empty();
        let mut out = Vec::new();
        for s in Stage::ALL {
            if s == Stage::World && !worlds {
                continue;
            }
            let label = match s {
                Stage::World => "WORLD",
                Stage::Map => "MAP",
                Stage::Dinos => "DINOSAURS",
                Stage::Guns => "GUNS",
                Stage::Gear => "EQUIPMENT",
            };
            let w = self.text_width(SMALL, label);
            out.push((s, label, x, w));
            x += w + 8.0;
            if s.next().is_some() {
                x += self.text_width(SMALL, ">") + 8.0;
            }
        }
        out
    }

    /// The trail's pointer targets: each stage's name goes to that stage,
    /// the corporation's name to the main menu (compact, the Back button
    /// stands where the name is). Tall enough for a finger when compact.
    pub(super) fn trail_hits(&self, v: &TermView, g: Geom) -> Vec<(Rect, PrepHit)> {
        let (y, h) = if g.compact { (0.0, TOUCH) } else { (6.0, 26.0) };
        let mut out: Vec<(Rect, PrepHit)> = self
            .trail(&v.term, &v.prep, g)
            .into_iter()
            .map(|(s, _, x, w)| ((x - 4.0, y, w + 8.0, h), PrepHit::Stage(s)))
            .collect();
        if !g.compact {
            let w = self.text_width(PX, "DINOHUNT CORP // DHC-OS");
            out.push(((g.l - 4.0, y, w + 8.0, h), PrepHit::Home));
        }
        out
    }

    /// The stages along the top beside the corporation's name, the one
    /// shown lit and the one under the pointer brighter; the account at
    /// the right in yellow.
    fn prep_title(&self, out: &mut Vec<Sprite>, t: &Terminal, prep: &Prep, g: Geom) {
        let trail = self.trail(t, prep, g);
        for (i, &(s, label, x, w)) in trail.iter().enumerate() {
            let hover = inside(self.cursor, (x - 4.0, 6.0, w + 8.0, 26.0));
            let c = if s == prep.stage {
                HI()
            } else if hover {
                MD()
            } else {
                FAINT()
            };
            self.text(out, x, 14.0, SMALL, c, label);
            if i + 1 < trail.len() {
                let ax = x + w + 8.0;
                self.text(out, ax, 14.0, SMALL, FAINT(), ">");
            }
        }
        let total = format!("TOTAL POINTS: {}", t.score);
        let w = self.text_width(PX, &total);
        self.text(out, g.right() - w, 46.0, PX, YELLOW, &total);
    }

    /// The carousel: neighbours first (farthest first), cut to the panel
    /// so only their inner edges show; then the centred item, as its 3D
    /// preview when it is ready (drawn after the sprites, `scene.rs`) or
    /// its picture.
    fn prep_carousel(
        &self,
        out: &mut Vec<Sprite>,
        v: &TermView,
        pg: PrepGeom,
        stage: Stage,
        d: f32,
    ) {
        let (t, prep) = (&v.term, &v.prep);
        let c = pg.carousel;
        let tab = stage.tab();
        let mut order = prep.placed(t, stage);
        let n = order.len();
        let x = c.0 + c.2 / 2.0;
        let clip = pg.slid_clip(d);
        order.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        let h = prep.highlight(t, stage);
        let settled = prep.settled(t, stage);
        let pics = &self.columns[tab.index()].pics;
        for (i, off) in order {
            let Some((r, lit)) = pg.item_at(off, d * c.2) else {
                continue;
            };
            let lit = lit * prep.dim(stage, d) * PrepGeom::slide_light(d);
            // Out of reach (not enough points left): greyed.
            let dear = tab != Tab::Gear && !t.affordable(tab, i);
            let lit = if dear { lit * GREY_DIM } else { lit };
            let pic = v.map[tab.index()]
                .get(i)
                .and_then(|&k| pics.get(k).copied().flatten());
            let state = v.map[tab.index()].get(i).map_or(State::Failed, |&k| {
                if self.flat_weapon(tab, k) {
                    State::Failed
                } else {
                    v.previews.state(tab, k)
                }
            });
            if state == State::Failed {
                self.prep_picture(out, pic, r, clip, lit);
            } else {
                // The model turns here (drawn after the sprites,
                // `scene.rs`) on the panel itself, over a hologram stand.
                if stage != Stage::Map {
                    let on = if i == h && settled { 1.0 } else { 0.0 };
                    self.prep_stand(out, r, clip, lit, on, t.clock());
                }
            }
            if dear {
                self.prep_grey(out, r, clip, lit);
            }
        }
        let start = out.len();
        let head = format!("{}/{}", prep.place(t, stage).unwrap_or(0) + 1, n);
        self.text(
            out,
            x - self.text_width(SMALL, &head) / 2.0,
            c.1 + 12.0,
            SMALL,
            LO(),
            &head,
        );
        if n == 0 {
            let s = "NOTHING ON FILE";
            self.text(
                out,
                x - self.text_width(SMALL, s) / 2.0,
                c.1 + c.3 / 2.0,
                SMALL,
                LO(),
                s,
            );
            self.prep_motion(out, start, (d * c.2, 0.0), 1.0 - d.abs(), c);
            return;
        }
        // Under the centred item: its name (a dinosaur's in blue), and
        // whether it is in the record.
        let mid = pg.centre();
        let name = t
            .cat
            .list(tab)
            .get(h)
            .map_or(String::new(), |it| it.name.trim().to_uppercase());
        let name_colour = if stage == Stage::Dinos { BLUE } else { WHITE };
        let y = mid.1 + mid.3 + 12.0;
        self.term_text(
            out,
            x - self.text_width(PX, &name).min(c.2 - 20.0) / 2.0,
            y,
            PX,
            name_colour,
            &name,
            c.2 - 20.0,
        );
        let tag = if !t.affordable(tab, h) && tab != Tab::Gear {
            ("NOT ENOUGH POINTS", RED)
        } else if t.picked(tab, h) {
            (
                match stage {
                    Stage::Map => "IN YOUR LOADOUT",
                    Stage::Dinos => "ADDED TO YOUR HUNT",
                    _ => "ADDED TO YOUR LOADOUT",
                },
                HI(),
            )
        } else if v.previews_building(stage, h) {
            ("RENDERING SURVEY...", LO())
        } else {
            ("", LO())
        };
        self.text(
            out,
            x - self.text_width(SMALL, tag.0) / 2.0,
            y + 22.0,
            SMALL,
            tag.1,
            tag.0,
        );
        for (r, label) in [(pg.prev(), "<"), (pg.next(), ">")] {
            let c = if inside(self.cursor, r) { HI() } else { MD() };
            self.text(
                out,
                r.0 + (r.2 - self.text_width(PX, label)) / 2.0,
                r.1 + (r.3 - 16.0) / 2.0,
                PX,
                c,
                label,
            );
        }
        // The name, the tag and the chevrons go with their stage.
        self.prep_motion(out, start, (d * c.2, 0.0), 1.0 - d.abs(), c);
    }

    /// Moves the sprites made since `start` by `by` canvas units and
    /// fades them to `alpha` of their own: a stage's content sliding or
    /// fading in or out of its panel.
    /// Whatever then starts outside `panel` is dropped, so text slides
    /// out of its panel's edge instead of over its neighbours.
    pub(super) fn prep_motion(
        &self,
        out: &mut Vec<Sprite>,
        start: usize,
        by: (f32, f32),
        alpha: f32,
        panel: Rect,
    ) {
        let (s, ox, oy) = self.canvas();
        let moved = by != (0.0, 0.0) || alpha < 1.0;
        let (x0, y0) = (ox + panel.0 * s, oy + panel.1 * s);
        let (x1, y1) = (x0 + panel.2 * s, y0 + panel.3 * s);
        let mut at = 0;
        out.retain_mut(|sp| {
            at += 1;
            if at <= start || !moved {
                return true;
            }
            sp.x += by.0 * s;
            sp.y += by.1 * s;
            sp.color[3] *= alpha.clamp(0.0, 1.0);
            sp.x >= x0 && sp.x <= x1 && sp.y >= y0 && sp.y <= y1
        });
    }

    /// The loadout record: the World (in its colour, when the instance has
    /// Worlds), map, dinosaurs (blue), guns (white), equipment. A red x
    /// before each dinosaur and gun takes it out of the hunt.
    fn prep_record(&self, out: &mut Vec<Sprite>, v: &TermView, r: Rect) {
        let t = &v.term;
        self.fill(out, r, BG());
        self.term_panel(out, r);
        let (x, w) = (r.0 + 10.0, r.2 - 20.0);
        let head = if self.ui.finger {
            "HOLD x: REMOVE"
        } else {
            "LOADOUT RECORD"
        };
        self.text(out, x, r.1 + 8.0, SMALL, LO(), head);
        let world = record_world(v);
        for line in record_lines(t, r, world.as_ref()) {
            match line.kind {
                Line::World => {
                    if let Some((name, c)) = &world {
                        self.term_text(out, x, line.y, SMALL, *c, name, w);
                    }
                }
                Line::Rule => self.fill(out, (x, line.y, w, 1.0), LINE()),
                Line::Head(h) => self.text(out, x, line.y, SMALL, LO(), h),
                Line::Pending => self.text(out, x, line.y, SMALL, FAINT(), "Pending"),
                Line::More(n) => self.text(out, x, line.y, SMALL, LO(), &format!("+{n} MORE")),
                Line::Name(tab, i, colour) => {
                    let (mut tx, mut tw) = (x, w);
                    if removable(tab) {
                        self.text(out, x, line.y, SMALL, RED, "x");
                        (tx, tw) = (x + X_W, w - X_W);
                    }
                    let name = t.cat.list(tab).get(i).map_or("", |it| it.name.as_str());
                    let name = if tab == Tab::Area {
                        &t.cat.areas[t.area].name
                    } else {
                        name
                    };
                    self.term_text(out, tx, line.y, SMALL, colour, name, tw);
                }
            }
        }
    }

    /// The loadout record's red x targets (a full row's width, so a
    /// finger finds it).
    fn record_hits(&self, v: &TermView, r: Rect) -> Vec<(Rect, PrepHit)> {
        record_lines(&v.term, r, record_world(v).as_ref())
            .into_iter()
            .filter_map(|l| match l.kind {
                Line::Name(tab, i, _) if removable(tab) => {
                    Some(((r.0, l.y - 2.0, r.2, ROW), PrepHit::Remove(tab, i)))
                }
                _ => None,
            })
            .collect()
    }
}

/// Width the red x takes before a name.
const X_W: f32 = 16.0;
/// A record row's height.
const ROW: f32 = 16.0;

/// Whether the record's rows of `tab` carry a remove x.
fn removable(tab: Tab) -> bool {
    matches!(tab, Tab::Targets | Tab::Arms)
}

enum Line {
    /// The chosen World's name.
    World,
    Rule,
    Head(&'static str),
    Pending,
    More(usize),
    /// A picked item (the map's `i` is unused) and its colour.
    Name(Tab, usize, [f32; 4]),
}

struct RecordLine {
    y: f32,
    kind: Line,
}

/// The record's World line: none without Worlds; the chosen World's name
/// and colour, or Pending (faint) before one is chosen.
fn record_world(v: &TermView) -> Option<(String, [f32; 4])> {
    let groups = v.prep.groups(&v.term);
    if groups.is_empty() {
        return None;
    }
    Some(match v.prep.world.and_then(|w| groups.get(w)) {
        Some(g) => (g.name.clone(), world_colour(g.color, 1.0)),
        None => ("Pending".into(), FAINT()),
    })
}

/// A World's hologram colour as RGBA, at `a`.
pub(super) fn world_colour(c: [u8; 3], a: f32) -> [f32; 4] {
    let f = |b: u8| b as f32 / 255.0;
    [f(c[0]), f(c[1]), f(c[2]), a]
}

/// The record's lines top to bottom, for drawing and for hit-testing.
fn record_lines(t: &Terminal, r: Rect, world: Option<&(String, [f32; 4])>) -> Vec<RecordLine> {
    let mut lines = Vec::new();
    let mut y = r.1 + 30.0;
    if world.is_some() {
        lines.push(RecordLine {
            y,
            kind: Line::Head("WORLD"),
        });
        y += ROW;
        lines.push(RecordLine {
            y,
            kind: Line::World,
        });
        y += ROW + 4.0;
        lines.push(RecordLine {
            y,
            kind: Line::Rule,
        });
        y += 8.0;
    }
    let sections: [(&'static str, Tab, [f32; 4]); 4] = [
        ("MAP", Tab::Area, WHITE),
        ("DINOSAURS", Tab::Targets, BLUE),
        ("GUNS", Tab::Arms, WHITE),
        ("EQUIPMENT", Tab::Gear, MD()),
    ];
    let bottom = r.1 + r.3 - 8.0;
    for (k, (head, tab, colour)) in sections.into_iter().enumerate() {
        if k > 0 {
            lines.push(RecordLine {
                y,
                kind: Line::Rule,
            });
            y += 8.0;
        }
        lines.push(RecordLine {
            y,
            kind: Line::Head(head),
        });
        y += ROW;
        let picks: Vec<usize> = match tab {
            Tab::Area => (t.cat.areas.get(t.area).is_some())
                .then_some(t.area)
                .into_iter()
                .collect(),
            _ => (0..t.cat.list(tab).len())
                .filter(|&i| t.picked(tab, i))
                .collect(),
        };
        // Each list keeps room for the ones after it.
        let room = ((bottom - y - (3 - k) as f32 * 40.0) / ROW)
            .floor()
            .max(1.0) as usize;
        if picks.is_empty() {
            lines.push(RecordLine {
                y,
                kind: Line::Pending,
            });
            y += ROW;
        }
        let shown = if picks.len() > room {
            room.saturating_sub(1)
        } else {
            picks.len()
        };
        for &i in &picks[..shown] {
            lines.push(RecordLine {
                y,
                kind: Line::Name(tab, i, colour),
            });
            y += ROW;
        }
        if shown < picks.len() {
            lines.push(RecordLine {
                y,
                kind: Line::More(picks.len() - shown),
            });
            y += ROW;
        }
        y += 4.0;
    }
    lines
}

impl Menu {
    /// Whether weapon `k` of list `tab` shows its menu picture instead
    /// of its model: a scoped one (the scope is a picture over the
    /// screen), or one the hands rules ask for (`menu art`).
    pub(super) fn flat_weapon(&self, tab: Tab, k: usize) -> bool {
        tab == Tab::Arms && self.specimens.menu_art(k)
    }
}

impl TermView {
    pub(super) fn previews_building(&self, stage: Stage, h: usize) -> bool {
        let tab = stage.tab();
        self.map[tab.index()]
            .get(h)
            .is_some_and(|&k| self.previews.building(tab, k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The compact chevrons are finger sized and stay on the carousel,
    /// apart from each other and from the bottom bar.
    #[test]
    fn compact_chevrons_are_finger_sized_and_on_the_carousel() {
        for win in [800.0, 1330.0] {
            let pg = PrepGeom::new(Geom::for_width(win).sized(true));
            let (c, p, n) = (pg.carousel, pg.prev(), pg.next());
            for r in [p, n] {
                assert!(r.2 >= TOUCH && r.3 >= TOUCH, "{r:?}");
                assert!(r.0 >= c.0 && r.0 + r.2 <= c.0 + c.2, "{r:?}");
                assert!(r.1 >= c.1 && r.1 + r.3 <= c.1 + c.3, "{r:?}");
            }
            assert!(p.0 + p.2 <= n.0);
            // Plain sizes are as before.
            let plain = PrepGeom::new(Geom::for_width(win));
            assert_eq!((plain.prev().2, plain.prev().3), (26.0, 52.0));
        }
    }

    #[test]
    fn points_go_from_orange_to_red_by_the_share_spent() {
        assert_eq!(points_colour(1000, 1000), ORANGE);
        assert_eq!(points_colour(1000, 0), RED);
        assert_eq!(points_colour(1000, -5), RED);
        assert_eq!(points_colour(0, 0), ORANGE);
        // 20,000 down to 2,000 warns more than 100 down to 80 (spec §8).
        let (big, small) = (points_colour(20_000, 2_000), points_colour(100, 80));
        assert!(big[1] < small[1], "{big:?} {small:?}");
    }

    #[test]
    fn the_panels_sit_side_by_side_above_the_status_bar() {
        for win in [800.0, 1600.0] {
            let pg = PrepGeom::new(Geom::for_width(win));
            let (r, c, i, b) = (pg.record, pg.carousel, pg.info, pg.bottom);
            assert!(r.0 + r.2 < c.0 && c.0 + c.2 < i.0, "{r:?} {c:?} {i:?}");
            assert!(c.1 + c.3 < b.1 && b.1 + b.3 <= 568.0);
            let mid = pg.centre();
            assert!(mid.0 > c.0 && mid.0 + mid.2 < c.0 + c.2 && mid.1 + mid.3 + 40.0 < c.1 + c.3);
            for stage in Stage::ALL.into_iter().filter(|s| *s != Stage::World) {
                let btn = pg.button(stage);
                assert!(btn.0 > b.0 && btn.0 + btn.2 <= b.0 + b.2);
                assert!(btn.1 >= b.1 && btn.1 + btn.3 <= b.1 + b.3);
                assert!(btn.3 >= 44.0, "a finger's height");
            }
            let (btn, next) = (
                pg.button(Stage::Dinos),
                pg.side_button(Stage::Dinos).unwrap_or_default(),
            );
            assert!(btn.0 + btn.2 < next.0 && next.0 + next.2 <= b.0 + b.2);
            let _ = i;
        }
    }

    /// The gear stage's bar: BEGIN HUNT at the far right, observer mode
    /// left of it, and the bar's text stopping before both.
    #[test]
    fn begin_hunt_is_the_gear_stages_rightmost_button() {
        for win in [800.0, 1600.0] {
            let pg = PrepGeom::new(Geom::for_width(win));
            let b = pg.bottom;
            let hunt = pg.button(Stage::Gear);
            let probe = pg.side_button(Stage::Gear).unwrap_or_default();
            assert_eq!(hunt.0 + hunt.2, b.0 + b.2 - 10.0);
            assert!(b.0 < probe.0 && probe.0 + probe.2 < hunt.0);
            assert_eq!(pg.buttons_left(Stage::Gear), probe.0);
            assert_eq!((hunt.2, probe.2), (HUNT_W, PROBE_W));
        }
    }

    #[test]
    fn neighbours_peek_in_from_the_edges_and_fade() {
        let pg = PrepGeom::new(Geom::for_width(800.0));
        let c = pg.carousel;
        let (centre, lit) = pg.item(0.0).unwrap_or_default();
        assert_eq!((centre, lit), (pg.centre(), 1.0));
        let (right, lit_r) = pg.item(1.0).unwrap_or_default();
        let shown = c.0 + c.2 - right.0;
        assert!(
            (shown - right.2 * PEEK).abs() < 0.5,
            "{shown} of {}",
            right.2
        );
        assert!(lit_r < 0.5);
        let (left, _) = pg.item(-1.0).unwrap_or_default();
        assert!((left.0 + left.2 - c.0 - right.2 * PEEK).abs() < 0.5);
        assert!(pg.item(2.0).is_none() && pg.item(-2.5).is_none());
    }

    #[test]
    fn a_stage_fades_only_at_the_ends_of_its_slide() {
        assert_eq!(PrepGeom::slide_light(0.0), 1.0);
        assert_eq!(PrepGeom::slide_light(-0.6), 1.0);
        assert!(PrepGeom::slide_light(0.85) < 0.6);
        assert_eq!(PrepGeom::slide_light(1.0), 0.0);
    }

    /// A stage sliding out shows only through its own window: near the
    /// end of the slide its left neighbour, carried right with it, shows
    /// no more than its usual peek at the seam, instead of standing over
    /// the incoming stage's right neighbour.
    #[test]
    fn a_stage_going_out_keeps_its_neighbours_to_itself() {
        let pg = PrepGeom::new(Geom::for_width(800.0));
        let c = pg.carousel;
        assert_eq!(pg.slid_clip(0.0), (c.0 + 1.0, c.0 + c.2 - 1.0));
        for d in [0.9, 0.97, 0.995] {
            let (x0, x1) = pg.slid_clip(d);
            let (left, _) = pg.item_at(-1.0, d * c.2).unwrap_or_default();
            let shown = (left.0 + left.2).min(x1) - left.0.max(x0);
            // The uncut panel would show most of it.
            let panel = (left.0 + left.2).min(c.0 + c.2) - left.0.max(c.0);
            assert!(panel > left.2 * 0.5, "{d}: {panel}");
            let peek = left.2 * PEEK + 1.0;
            assert!(shown <= peek, "{d}: {shown} of {} shows", left.2);
            // Going out to the left, the same for its right neighbour.
            let (x0, x1) = pg.slid_clip(-d);
            let (right, _) = pg.item_at(1.0, -d * c.2).unwrap_or_default();
            assert!((right.0 + right.2).min(x1) - right.0.max(x0) <= peek);
        }
    }
}
