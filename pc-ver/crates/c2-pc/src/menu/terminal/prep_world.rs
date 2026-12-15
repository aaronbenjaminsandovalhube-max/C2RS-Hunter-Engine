//! The Advanced DHC OS UI's World stage (spec §14; ADV-WORLDS): a
//! carousel of Worlds (map groups), each a projected hologram of the same
//! globe, told apart only by its colour (the recipe's `color`, green
//! without one) and its name; and the highlighted World's survey: its
//! maps, with their pictures, and the dinosaurs and guns exclusive to it.
//! Like the hologram stand (`prep_stand.rs`), only filled rectangles: the
//! globe's wireframe, land and orbit are dots, the projector's beam is
//! thin shafts.

use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use c2_core::dhc::prep::Stage;
use c2_core::dhc::{Group, Tab};

use super::draw::{PX, SMALL};
use super::palette::*;
use super::prep_draw::{world_colour, PrepGeom, BLUE, WHITE};
use super::*;

/// The globe's tilt towards the viewer (radians) and its spin (radians a
/// second, the centred World only).
const TILT: f32 = 0.38;
const SPIN: f32 = 0.35;
/// Meridians and parallels, and the dots along each.
const MERIDIANS: usize = 12;
const MERIDIAN_DOTS: usize = 40;
const PARALLELS: [f32; 5] = [-60.0, -30.0, 0.0, 30.0, 60.0];
const PARALLEL_DOTS: usize = 64;
/// How bright the near and the far side of the wireframe are.
const NEAR: f32 = 0.8;
const FAR: f32 = 0.14;

/// The land on every globe: points of a fixed pattern where a smooth
/// field is high, the same for every World (they differ by colour only).
fn land() -> &'static [[f32; 3]] {
    static LAND: OnceLock<Vec<[f32; 3]>> = OnceLock::new();
    LAND.get_or_init(|| {
        (0..6000)
            .filter_map(|i| {
                let (u, v) = (
                    (i as f32 * 0.618_034).fract(),
                    (i as f32 * 0.754_877_7).fract(),
                );
                let (lon, lat) = (u * TAU, (v * 2.0 - 1.0).asin());
                let f = (lon * 2.0 + 0.6).sin()
                    + (lat * 3.0 + lon * 1.3).sin() * 0.8
                    + (lon * 5.0 - lat * 2.0).sin() * 0.45;
                (f > 0.85 && lat.abs() < 1.25)
                    .then(|| [lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin()])
            })
            .collect()
    })
}

/// A point of the unit sphere turned by `rot` about its axis and tilted
/// towards the viewer: screen offset (x right, y down) and depth (positive:
/// the near side).
fn project([x, y, z]: [f32; 3], rot: f32) -> (f32, f32, f32) {
    let (sr, cr) = rot.sin_cos();
    let (x1, z1) = (x * cr + z * sr, -x * sr + z * cr);
    let (st, ct) = TILT.sin_cos();
    (x1, -(y * ct - z1 * st), y * st + z1 * ct)
}

fn on_sphere(lat: f32, lon: f32) -> [f32; 3] {
    [lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin()]
}

/// The colour `c` at alpha `a`.
fn tint(c: [f32; 4], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], (c[3] * a).clamp(0.0, 1.0)]
}

impl Menu {
    /// The World carousel, slid `d` screens off (`Prep::stage_offset`).
    pub(super) fn prep_worlds(&self, out: &mut Vec<Sprite>, v: &TermView, pg: PrepGeom, d: f32) {
        let (t, prep) = (&v.term, &v.prep);
        let c = pg.carousel;
        let groups = prep.groups(t);
        let mut order = prep.placed(t, Stage::World);
        let n = order.len();
        let clip = pg.slid_clip(d);
        order.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        let h = prep.highlight(t, Stage::World);
        let time = t.clock();
        let settled = prep.settled(t, Stage::World);
        for (i, off) in order {
            let (Some(g), Some((r, lit))) = (groups.get(i), pg.item_at(off, d * c.2)) else {
                continue;
            };
            let lit = lit * PrepGeom::slide_light(d);
            // The centred World turns; its neighbours hold still.
            let centred = i == h && settled;
            let rot = if centred { time * SPIN } else { i as f32 * 1.3 };
            self.hologram(
                out,
                r,
                clip,
                world_colour(g.color, 1.0),
                rot,
                lit,
                time,
                centred,
            );
        }
        let start = out.len();
        let x = c.0 + c.2 / 2.0;
        let head = format!("{}/{}", prep.place(t, Stage::World).unwrap_or(0) + 1, n);
        self.text(
            out,
            x - self.text_width(SMALL, &head) / 2.0,
            c.1 + 12.0,
            SMALL,
            LO(),
            &head,
        );
        if let Some(g) = groups.get(h) {
            let mid = pg.centre();
            let name = g.name.trim().to_uppercase();
            let y = mid.1 + mid.3 + 12.0;
            let nx = x - self.text_width(PX, &name).min(c.2 - 20.0) / 2.0;
            self.term_text(
                out,
                nx,
                y,
                PX,
                world_colour(g.color, 1.0),
                &name,
                c.2 - 20.0,
            );
            if prep.world == Some(h) {
                let tag = "YOUR WORLD";
                self.text(
                    out,
                    x - self.text_width(SMALL, tag) / 2.0,
                    y + 22.0,
                    SMALL,
                    HI(),
                    tag,
                );
            }
        }
        for (r, label) in [(pg.prev(), "<"), (pg.next(), ">")] {
            let col = if inside(self.cursor, r) { HI() } else { MD() };
            let lx = r.0 + (r.2 - self.text_width(PX, label)) / 2.0;
            self.text(out, lx, r.1 + (r.3 - 16.0) / 2.0, PX, col, label);
        }
        self.prep_motion(out, start, (d * c.2, 0.0), 1.0 - d.abs(), c);
    }

    /// One World's hologram in item box `r`, cut to the `clip` columns: a
    /// projector disc with a beam rising to a wireframe globe with land
    /// and an orbit ring, in colour `c`, turned `rot`, lit `lit`; `live`
    /// adds the flicker and the odd glitch of the centred one.
    #[allow(clippy::too_many_arguments)]
    fn hologram(
        &self,
        out: &mut Vec<Sprite>,
        r: Rect,
        clip: (f32, f32),
        c: [f32; 4],
        rot: f32,
        lit: f32,
        time: f32,
        live: bool,
    ) {
        let radius = (r.2 * 0.3).min(r.3 * 0.36);
        // A glitch now and then: the globe jumps sideways for a moment.
        let glitch = live && (time * 0.31).fract() < 0.015;
        let cx = r.0
            + r.2 / 2.0
            + if glitch {
                (time * 90.0).sin() * 4.0
            } else {
                0.0
            };
        let cy = r.1 + r.3 * 0.42;
        let flicker = if live {
            0.92 + 0.08 * (time * 31.0).sin() * (time * 7.0).sin()
        } else {
            1.0
        };
        let k = lit * flicker;
        let dot = (radius / 60.0).clamp(1.0, 2.0);
        let mut put = |x: f32, y: f32, size: f32, a: f32| {
            self.prep_clipped_fill(
                out,
                (cx + x - size / 2.0, cy + y - size / 2.0, size, size),
                clip,
                tint(c, a * k),
            );
        };
        // The projector: a disc of dots under the globe and the beam from
        // its rim up to the globe's lower half, fading as it rises.
        let (base, rx, ry) = (radius * 1.32, radius * 0.6, radius * 0.13);
        for ring in 0..3 {
            let (sx, sy) = (
                rx * (1.0 + ring as f32 * 0.2),
                ry * (1.0 + ring as f32 * 0.2),
            );
            for i in 0..72 {
                let a = i as f32 / 72.0 * TAU;
                let front = 0.7 + 0.3 * a.sin();
                put(
                    a.cos() * sx,
                    base + ring as f32 * 4.0 + a.sin() * sy,
                    dot,
                    (0.7 - ring as f32 * 0.2) * front,
                );
            }
        }
        for i in 0..24 {
            let a = i as f32 / 24.0 * TAU;
            let (bx, by) = (a.cos() * rx, base + a.sin() * ry);
            let (tx, ty) = (a.cos() * radius * 0.95, radius * 0.3);
            for s in 0..10 {
                let f = s as f32 / 10.0;
                put(bx + (tx - bx) * f, by + (ty - by) * f, 1.0, 0.3 * (1.0 - f));
            }
        }
        // The wireframe: the far side faint.
        let mut line = |pts: &mut dyn Iterator<Item = [f32; 3]>, size: f32, bright: f32| {
            for p in pts {
                let (x, y, z) = project(p, rot);
                put(
                    x * radius,
                    y * radius,
                    size,
                    if z > 0.0 { NEAR * bright } else { FAR },
                );
            }
        };
        for m in 0..MERIDIANS {
            let lon = m as f32 / MERIDIANS as f32 * TAU;
            let mut pts = (0..=MERIDIAN_DOTS)
                .map(|s| on_sphere(-PI / 2.0 + s as f32 / MERIDIAN_DOTS as f32 * PI, lon));
            line(&mut pts, dot, 0.9);
        }
        for lat in PARALLELS {
            let lat = lat.to_radians();
            let equator = lat == 0.0;
            let mut pts =
                (0..PARALLEL_DOTS).map(|s| on_sphere(lat, s as f32 / PARALLEL_DOTS as f32 * TAU));
            line(
                &mut pts,
                if equator { dot * 1.5 } else { dot },
                if equator { 1.0 } else { 0.8 },
            );
        }
        // The land, on the near side only.
        for &p in land() {
            let (x, y, z) = project(p, rot);
            if z > -0.05 {
                put(x * radius, y * radius, dot, 0.45 + z * 0.5);
            }
        }
        // The outline, and an orbit ring with a marker going round it.
        for i in 0..96 {
            let a = i as f32 / 96.0 * TAU;
            put(a.cos() * radius, a.sin() * radius, dot, 0.5);
        }
        let (sa, ca) = (-0.25f32).sin_cos();
        let orbit = |a: f32| {
            let (ex, ey) = (a.cos() * radius * 1.28, a.sin() * radius * 0.3);
            (ex * ca - ey * sa, ex * sa + ey * ca)
        };
        for i in 0..120 {
            let (x, y) = orbit(i as f32 / 120.0 * TAU);
            put(x, y, 1.0, 0.3);
        }
        let (x, y) = orbit(time * 0.6);
        put(x, y, dot * 2.5, 0.9);
    }

    /// The highlighted World's survey: its name in its colour, its maps
    /// with their menu pictures, and the dinosaurs and guns exclusive to
    /// it.
    pub(super) fn prep_info_world(&self, out: &mut Vec<Sprite>, v: &TermView, pg: PrepGeom) {
        let t = &v.term;
        let p = pg.info;
        let (x, w) = (p.0 + 10.0, p.2 - 20.0);
        self.text(out, x, p.1 + 8.0, SMALL, LO(), "WORLD SURVEY");
        let groups = v.prep.groups(t);
        let Some(g) = groups.get(v.prep.highlight(t, Stage::World)) else {
            return;
        };
        let limit = p.1 + p.3 - 8.0;
        let mut y = p.1 + 28.0;
        let colour = world_colour(g.color, 1.0);
        self.term_text(out, x, y, PX, colour, &g.name.trim().to_uppercase(), w);
        y += 20.0;
        let count = match (g.other, g.areas.len()) {
            (true, _) => "MAPS IN NO WORLD".to_string(),
            (false, 1) => "1 MAP".to_string(),
            (false, n) => format!("{n} MAPS"),
        };
        self.text(out, x, y, SMALL, MD(), &count);
        y += 22.0;
        self.text(out, x, y, SMALL, LO(), "MAPS IN THIS WORLD");
        y += 16.0;
        let exclusive = self.world_exclusives(t, g);
        // Room is kept for the exclusives below the maps.
        let keep = 44.0 + 14.0 * exclusive.len().min(3) as f32;
        let (thumb_w, row) = (56.0, 40.0);
        for (n, &a) in g.areas.iter().enumerate() {
            let left = g.areas.len() - n;
            if y + row + keep > limit && left > 1 {
                self.text(out, x, y, SMALL, LO(), &format!("+{left} MORE"));
                y += 16.0;
                break;
            }
            let pic = v.map[0]
                .get(a)
                .and_then(|&k| self.columns[0].pics.get(k).copied().flatten());
            self.world_thumb(out, pic, (x, y, thumb_w, row - 6.0));
            let name = t.cat.areas.get(a).map_or("", |it| it.name.trim());
            let tx = x + thumb_w + 8.0;
            self.term_text(
                out,
                tx,
                y + (row - 6.0) / 2.0 - 7.0,
                SMALL,
                WHITE,
                name,
                w - thumb_w - 8.0,
            );
            y += row;
        }
        y += 8.0;
        if y + 30.0 > limit {
            return;
        }
        self.text(out, x, y, SMALL, LO(), "EXCLUSIVE TO THIS WORLD");
        y += 16.0;
        if exclusive.is_empty() {
            let note = ["NONE. EVERY OTHER DINOSAUR AND GUN IS ISSUED ON ALL MAPS.".to_string()];
            for l in wrap(&self.hud, SMALL, w, &note) {
                if y + 14.0 > limit {
                    break;
                }
                self.text(out, x, y, SMALL, LO(), &l);
                y += 14.0;
            }
            return;
        }
        for (name, c) in exclusive {
            if y + 14.0 > limit {
                break;
            }
            self.term_text(out, x, y, SMALL, c, &name, w);
            y += 14.0;
        }
    }

    /// World `g`'s exclusive dinosaurs (blue) and guns (white), by name.
    fn world_exclusives(
        &self,
        t: &c2_core::dhc::terminal::Terminal,
        g: &Group,
    ) -> Vec<(String, [f32; 4])> {
        [(Tab::Targets, BLUE), (Tab::Arms, WHITE)]
            .into_iter()
            .flat_map(|(tab, c)| {
                t.rules
                    .exclusives(&t.cat, g, tab)
                    .into_iter()
                    .filter_map(move |i| {
                        Some((t.cat.list(tab).get(i)?.name.trim().to_uppercase(), c))
                    })
            })
            .collect()
    }

    /// A map's menu picture fitted into `r` and framed, or an empty frame.
    fn world_thumb(&self, out: &mut Vec<Sprite>, pic: Option<usize>, r: Rect) {
        let fitted = pic.and_then(|id| {
            let im = self.hud.image(id)?;
            let (pw, ph) = (im.w as f32, im.h as f32);
            (pw > 0.0 && ph > 0.0).then(|| {
                let k = (r.2 / pw).min(r.3 / ph);
                (id, pw * k, ph * k)
            })
        });
        match fitted {
            Some((id, dw, dh)) => {
                let (px, py) = (r.0 + (r.2 - dw) / 2.0, r.1 + (r.3 - dh) / 2.0);
                self.image(out, Some(id), (px, py, dw, dh));
                self.term_box(
                    out,
                    (px - 1.0, py - 1.0, dw + 2.0, dh + 2.0),
                    [0.0; 4],
                    LINE(),
                );
            }
            None => self.term_box(out, r, [0.0, 0.0, 0.0, 0.3], FAINT()),
        }
    }
}
