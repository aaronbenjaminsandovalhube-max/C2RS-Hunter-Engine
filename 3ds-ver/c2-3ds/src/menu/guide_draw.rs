//! Drawing the Field Guide: the tabs, filters, list and bar on the bottom
//! screen; the focused file's picture, status, skin and text on the top
//! screen. The places are `guide_layout`'s, so taps match the draw.

use super::guide::{FieldGuide, Shelf};
use super::guide_layout::{self as gl};
use super::Menu;
use crate::dhc_look::*;
use crate::draw2d::{Canvas, Rgba};
use crate::gpu::{Gpu, TOP_W};

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// The filters' short labels, to fit their chips.
fn kind_label(k: c2_core::dhc::filter::Kind) -> &'static str {
    use c2_core::dhc::filter::Kind::*;
    match k {
        All => "ALL",
        Dinosaurs => "DINOS",
        Aquatic => "AQUATIC",
        Ambient => "AMBIENT",
    }
}

fn centre(r: [f32; 4]) -> f32 {
    r[0] + r[2] / 2.0
}

impl Menu {
    /// Both screens.
    pub(super) fn draw_guide(&mut self, gpu: &mut Gpu) {
        let mut c = std::mem::replace(&mut self.c, Canvas::new(None));
        gpu.begin_2d(None);
        c.rect([0.0, 0.0, TOP_W as f32, 240.0], BG());
        c.rect([0.0, 15.0, TOP_W as f32, 1.0], LINE());
        c.flush(gpu);
        c.text(gpu, 4.0, 4.0, 1.0, HI(), "DHC-OS // FIELD GUIDE");
        if let Some(g) = self.guide.as_deref() {
            Self::guide_top(g, &mut c, gpu);
        } else {
            c.text_c(gpu, 200.0, 112.0, 1.0, LO(), "OPENING ARCHIVE...");
        }
        c.flush(gpu);
        gpu.begin_2d(Some([BG()[0], BG()[1], BG()[2]]));
        c.rect([0.0, 0.0, 320.0, 240.0], BG());
        if let Some(g) = self.guide.as_deref() {
            self.guide_bottom(g, &mut c, gpu);
        }
        c.flush(gpu);
        self.c = c;
    }

    fn guide_bottom(&self, g: &FieldGuide, c: &mut Canvas, gpu: &mut Gpu) {
        c.rect([0.0, 16.0, 320.0, 1.0], LINE());
        // The tabs.
        for (i, r) in gl::TABS.iter().enumerate() {
            let on = g.shelf as usize == i;
            frame(
                c,
                *r,
                if on { LO() } else { PANEL() },
                if on { MD() } else { LINE() },
            );
        }
        // The filters, lit when they narrow the list.
        let animals = g.shelf == Shelf::Animals;
        let f = &g.filter;
        let map = f
            .map
            .and_then(|m| g.cat.areas.get(m))
            .map_or("ALL".to_string(), |a| a.name.to_uppercase());
        let chips = [
            (
                format!("X {}", kind_label(f.kind)),
                f.kind != Default::default(),
            ),
            (
                format!("Y {}", f.status.label()),
                f.status != Default::default(),
            ),
            (format!("SEL {}", cut(&map, 8)), f.map.is_some()),
        ];
        if animals {
            for (r, (_, lit)) in gl::CHIPS.iter().zip(&chips) {
                frame(
                    c,
                    *r,
                    if *lit { LO() } else { PANEL() },
                    if *lit { HI() } else { LINE() },
                );
            }
        }
        // The focused row.
        let first = gl::first_row(g.focus());
        let n = g.len();
        if n > 0 {
            let y = gl::LIST_Y + (g.focus() - first) as f32 * gl::ROW;
            let fill = if g.reading { LINE() } else { LO() };
            c.rect([2.0, y, 316.0, gl::ROW - 1.0], fill);
        }
        // The bar.
        c.rect([0.0, 207.0, 320.0, 1.0], LINE());
        frame(c, gl::BACK, PANEL(), LINE());
        frame(c, gl::MID, PANEL(), LINE());
        frame(c, gl::SWITCH, MD(), HI());
        c.flush(gpu);
        c.text(gpu, 4.0, 4.0, 1.0, HI(), "FIELD GUIDE");
        for (i, (r, label)) in gl::TABS.iter().zip(["ANIMALS", "AREAS"]).enumerate() {
            let col = if g.shelf as usize == i { INV() } else { MD() };
            c.text_c(gpu, centre(*r), r[1] + 3.0, 1.0, col, label);
        }
        if animals {
            for (r, (label, lit)) in gl::CHIPS.iter().zip(&chips) {
                let col = if *lit { INV() } else { MD() };
                c.text_c(gpu, centre(*r), r[1] + 4.0, 1.0, col, &cut(label, 12));
            }
        }
        for k in (first..n).take(gl::ROWS) {
            let y = gl::LIST_Y + (k - first) as f32 * gl::ROW + 4.0;
            let on = k == g.focus() && !g.reading;
            let (name, right, col, rcol): (String, String, Rgba, Rgba) = match g.shelf {
                Shelf::Animals => {
                    let r = &g.rows[k];
                    match (r.entry, r.label) {
                        (None, _) => (r.name.clone(), "UNIDENTIFIED".into(), FAINT(), AMBER),
                        (_, Some(l)) => {
                            let tag = if l.starts_with("AMBIENT") {
                                "AMBIENT"
                            } else {
                                l
                            };
                            (r.name.clone(), tag.into(), MD(), LO())
                        }
                        _ if r.found => (r.name.clone(), "FOUND".into(), HI(), MD()),
                        _ => (r.name.clone(), String::new(), MD(), LO()),
                    }
                }
                Shelf::Areas => {
                    let name = g.cat.areas.get(k).map_or(String::new(), |a| a.name.clone());
                    (name, "SURVEY".into(), MD(), LO())
                }
            };
            let (col, rcol) = if on { (INV(), INV()) } else { (col, rcol) };
            let room = 38usize.saturating_sub(right.len() + 1);
            c.text(gpu, 6.0, y, 1.0, col, &cut(&name.to_uppercase(), room));
            c.text(gpu, 314.0 - right.len() as f32 * 8.0, y, 1.0, rcol, &right);
        }
        if n == 0 {
            let why = if f.narrows() && animals {
                "NO FILES MATCH THE FILTERS"
            } else {
                "NOTHING ON FILE"
            };
            c.text(gpu, 8.0, gl::LIST_Y + 4.0, 1.0, LO(), why);
        }
        let pages = n.div_ceil(gl::ROWS).max(1);
        if pages > 1 {
            let p = format!("{}/{pages}", first / gl::ROWS + 1);
            c.text(gpu, 314.0 - p.len() as f32 * 8.0, 197.0, 1.0, LO(), &p);
        }
        let back = if g.reading { "B LIST" } else { "L BACK" };
        c.text_c(gpu, centre(gl::BACK), gl::BACK[1] + 8.0, 1.0, MD(), back);
        let mid = match (g.reading, g.skins().is_empty()) {
            (false, _) => "A READ FILE",
            (true, false) => "X NEXT SKIN",
            (true, true) => "NEXT FILE",
        };
        c.text_c(gpu, centre(gl::MID), gl::MID[1] + 8.0, 1.0, MD(), mid);
        let switch = if animals { "R AREAS" } else { "R ANIMALS" };
        c.text_c(
            gpu,
            centre(gl::SWITCH),
            gl::SWITCH[1] + 8.0,
            1.0,
            INV(),
            switch,
        );
    }

    fn guide_top(g: &FieldGuide, c: &mut Canvas, gpu: &mut Gpu) {
        let n = g.len();
        if n > 0 {
            let pos = format!("{}/{n}", g.focus() + 1);
            c.text(gpu, 396.0 - pos.len() as f32 * 8.0, 4.0, 1.0, LO(), &pos);
        }
        let p = gl::PIC;
        frame(
            c,
            [p[0] - 1.0, p[1] - 1.0, p[2] + 2.0, p[3] + 2.0],
            PANEL(),
            LINE(),
        );
        c.rect([0.0, gl::FILE_Y - 5.0, TOP_W as f32, 1.0], LINE());
        c.flush(gpu);
        let row = g.row();
        let unknown = row.is_some_and(|r| r.entry.is_none());
        let skins = g.skins();
        let skin_missing = g
            .skin
            .is_some_and(|k| skins.get(k).is_some_and(Option::is_none));
        match g.pic.as_ref().and_then(|(_, t)| t.as_ref()) {
            // Menu pictures fill the texture's width: its top 0.58.
            Some(t) => c.image(gpu, t, p, [0.0, 0.0, 1.0, 0.58], [255; 4]),
            None if unknown || skin_missing => {
                c.text_c(gpu, centre(p), p[1] + p[3] / 2.0 - 8.0, 2.0, LO(), "???");
            }
            None if n > 0 => c.text_c(
                gpu,
                centre(p),
                p[1] + p[3] / 2.0 - 4.0,
                1.0,
                FAINT(),
                "NO IMAGE ON FILE",
            ),
            None => {}
        }
        // Beside the picture: name, kind, status, skin, keys.
        let x = 176.0;
        let line = |i: usize| 22.0 + i as f32 * 12.0;
        let (name, kind, status): (String, &str, (&str, Rgba)) = match (g.shelf, row) {
            (Shelf::Animals, Some(r)) => {
                let status = match (r.entry, r.found) {
                    (None, _) => ("UNIDENTIFIED", AMBER),
                    (_, true) => ("FOUND", HI()),
                    _ => ("NOT FOUND YET", LO()),
                };
                (
                    r.name.clone(),
                    r.label.unwrap_or(if unknown { "" } else { "DINOSAUR" }),
                    status,
                )
            }
            (Shelf::Areas, _) => {
                let name = g
                    .cat
                    .areas
                    .get(g.focus())
                    .map_or(String::new(), |a| a.name.clone());
                (name, "AREA SURVEY", ("", MD()))
            }
            _ => (String::new(), "", ("", MD())),
        };
        c.text(gpu, x, line(0), 1.0, HI(), &cut(&name.to_uppercase(), 27));
        c.text(gpu, x, line(1), 1.0, MD(), kind);
        c.text(gpu, x, line(2), 1.0, status.1, status.0);
        if !skins.is_empty() {
            let which = match g.skin {
                None => "OWN".to_string(),
                Some(k) => match skins.get(k).and_then(Option::as_ref) {
                    Some(t) => t.name.to_uppercase(),
                    None => "???".into(),
                },
            };
            let at = g.skin.map_or(0, |k| k + 1);
            c.text(
                gpu,
                x,
                line(3),
                1.0,
                MD(),
                &cut(&format!("SKIN {at}/{}: {which}", skins.len()), 27),
            );
        }
        let keys: &[&str] = if g.reading {
            if skins.is_empty() {
                &["UP/DOWN  SCROLL", "LEFT/RIGHT  BROWSE"]
            } else {
                &["UP/DOWN  SCROLL", "LEFT/RIGHT  BROWSE", "X/Y  SKINS"]
            }
        } else {
            &["A  READ THE FILE"]
        };
        for (i, k) in keys.iter().enumerate() {
            c.text(gpu, x, line(5 + i), 1.0, LO(), k);
        }
        // The file.
        let Some((_, lines)) = &g.file else {
            return;
        };
        for (i, (text, head)) in lines.iter().skip(g.top).take(gl::FILE_LINES).enumerate() {
            let y = gl::FILE_Y + i as f32 * gl::FILE_LINE;
            c.text(gpu, 8.0, y, 1.0, if *head { HI() } else { MD() }, text);
        }
        if lines.len() > gl::FILE_LINES {
            // Where the shown lines sit in the file.
            let track = gl::FILE_LINES as f32 * gl::FILE_LINE;
            let h = (track * gl::FILE_LINES as f32 / lines.len() as f32).max(6.0);
            let y = gl::FILE_Y + (track - h) * g.top as f32 / (lines.len() - gl::FILE_LINES) as f32;
            c.rect([394.0, gl::FILE_Y, 2.0, track], LINE());
            c.rect([393.0, y, 4.0, h], if g.reading { HI() } else { LO() });
            c.flush(gpu);
        }
    }
}
