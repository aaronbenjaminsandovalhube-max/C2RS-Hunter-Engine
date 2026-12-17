//! The Field Guide's skin box: under an animal's model a VIEW SKINS button
//! opens a box of every skin place of the species. A skin found is a
//! picture (`board::skin_picture`: a modder's or its menu picture, else one
//! drawn from its model), one never found a large question mark; its name
//! stays hidden until it is found. A tap
//! or click on a found skin shows it in the file's 3D view, and the pad's
//! D-pad (or the arrows) moves a focus over the tiles, a strip under them
//! saying which skin it is on. The box takes the lower left panel (the
//! notes' place) so the model stays in view, and what it shows is only the
//! file's own view: the hunt setup's carousels never take a skin from it.
//! What the box does is `c2_core::dhc::terminal` (`act_skin_box`).

use c2_core::dhc::terminal::SKIN_COLS;

use super::draw::*;
use super::geom::TOUCH;
use super::*;

pub(super) const TILE_GAP: f32 = 6.0;
const BUTTON_H: f32 = 26.0;

/// The bottom strip of the model's panel: the caption, and for an animal
/// with skins the button too (compact: a larger one).
pub(super) const STRIP: f32 = 22.0;
pub(super) const STRIP_COMPACT: f32 = 30.0;
const STRIP_SKINS: f32 = 52.0;
const STRIP_SKINS_COMPACT: f32 = 90.0;

/// Tile pictures drawn per frame (each renders a model).
const PICS_PER_FRAME: usize = 2;

/// The shown file has a skin box (an animal with two or more skins).
pub(super) fn has_box(v: &TermView) -> bool {
    v.term.file_slots().len() >= 2
}

impl Menu {
    /// The model panel's bottom strip for file `v`.
    pub(super) fn model_strip(&self, v: &TermView) -> f32 {
        if has_box(v) {
            self.sized(STRIP_SKINS, STRIP_SKINS_COMPACT)
        } else {
            self.sized(STRIP, STRIP_COMPACT)
        }
    }

    /// The VIEW SKINS button, in the model panel's strip.
    pub(super) fn skin_button(&self) -> Rect {
        let p = self.geom().file_pic();
        let (up, h) = (self.sized(32.0, TOUCH + 4.0), self.sized(BUTTON_H, TOUCH));
        (p.0 + 8.0, p.1 + p.3 - up, p.2 - 16.0, h)
    }

    /// The box's CLOSE button.
    fn skin_close(&self) -> Rect {
        let d = self.geom().file_text();
        let (w, h) = (self.sized(84.0, 128.0), self.sized(24.0, TOUCH));
        (d.0 + d.2 - w - 8.0, d.1 + self.sized(4.0, 3.0), w, h)
    }

    /// The box's heading, a tile's name and the strip under the tiles.
    fn skin_head(&self) -> f32 {
        self.sized(32.0, TOUCH + 6.0)
    }

    fn skin_name(&self) -> f32 {
        self.sized(15.0, 20.0)
    }

    fn skin_detail(&self) -> f32 {
        self.sized(34.0, 46.0)
    }

    /// A tile's size: the picture's, and the name under it.
    pub(super) fn skin_tile_size(&self) -> (f32, f32) {
        let d = self.geom().file_text();
        let cols = SKIN_COLS as f32;
        let w = (d.2 - 16.0 - (cols - 1.0) * TILE_GAP) / cols;
        (w, w * 208.0 / 357.0 + self.skin_name())
    }

    /// Rows of tiles the box shows at once.
    pub(super) fn skin_rows_visible(&self) -> usize {
        let d = self.geom().file_text();
        let (_, h) = self.skin_tile_size();
        let room = d.3 - self.skin_head() - self.skin_detail() - 4.0;
        (((room + TILE_GAP) / (h + TILE_GAP)) as usize).max(1)
    }

    /// Place `i`'s tile with `first` the first row shown (none: scrolled
    /// out of view).
    fn skin_tile(&self, first: usize, i: usize) -> Option<Rect> {
        let d = self.geom().file_text();
        let (w, h) = self.skin_tile_size();
        let row = (i / SKIN_COLS).checked_sub(first)?;
        if row >= self.skin_rows_visible() {
            return None;
        }
        Some((
            d.0 + 8.0 + (i % SKIN_COLS) as f32 * (w + TILE_GAP),
            d.1 + self.skin_head() + row as f32 * (h + TILE_GAP),
            w,
            h,
        ))
    }

    /// The pointer targets of the open box: its tiles and CLOSE.
    pub(super) fn skin_hits(&self, v: &TermView) -> Vec<(Rect, Hit)> {
        let tiles = (0..v.term.file_slots().len())
            .filter_map(|i| Some((self.skin_tile(v.skin_first, i)?, Hit::Row(i))));
        tiles.chain([(self.skin_close(), Hit::Skins)]).collect()
    }

    /// The VIEW SKINS button, with how many skins are found.
    pub(super) fn draw_skin_button(&self, out: &mut Vec<Sprite>, v: &TermView) {
        let slots = v.term.file_slots();
        let found = slots.iter().flatten().count();
        let r = self.skin_button();
        let hot = inside(self.cursor, r);
        self.term_box(out, r, if hot { LO() } else { [0.0, 0.0, 0.0, 0.3] }, MD());
        let label = format!("VIEW SKINS  {found}/{}", slots.len());
        let w = self.text_width(SMALL, &label);
        let c = if hot { INV() } else { HI() };
        self.text(
            out,
            r.0 + (r.2 - w) / 2.0,
            r.1 + (r.3 - self.text_size(SMALL)) / 2.0 - 1.0,
            SMALL,
            c,
            &label,
        );
    }

    /// The open box, in the notes' place.
    pub(super) fn draw_skin_box(&self, out: &mut Vec<Sprite>, v: &TermView) {
        let t = &v.term;
        let d = self.geom().file_text();
        let slots = t.file_slots();
        let focus = t.skin_picker();
        self.term_box(out, d, PANEL(), LINE());
        let found = slots.iter().flatten().count();
        let head = format!("SKINS  {found}/{} FOUND", slots.len());
        self.text(out, d.0 + 10.0, d.1 + 10.0, SMALL, HI(), &head);
        let c = self.skin_close();
        let hot = inside(self.cursor, c);
        self.term_box(out, c, if hot { LO() } else { [0.0; 4] }, MD());
        let w = self.text_width(SMALL, "CLOSE");
        let ink = if hot { INV() } else { HI() };
        let y = self.row_text_y(c, SMALL, 6.0);
        self.text(out, c.0 + (c.2 - w) / 2.0, y, SMALL, ink, "CLOSE");
        let (tw, _) = self.skin_tile_size();
        let pic_h = tw * 208.0 / 357.0;
        for (i, slot) in slots.iter().enumerate() {
            let Some(r) = self.skin_tile(v.skin_first, i) else {
                continue;
            };
            let shown = slot.is_some() && *slot == t.file_skin();
            if focus == Some(i) {
                self.fill(out, r, alpha(LO(), 0.35));
            }
            let pic = (r.0 + 2.0, r.1 + 2.0, r.2 - 4.0, pic_h - 2.0);
            self.fill(out, pic, [0.0, 0.0, 0.0, 0.5]);
            let name = match slot.and_then(|k| t.file_skins().get(k)) {
                Some(skin) => {
                    let id = v
                        .skin_pics
                        .iter()
                        .find(|(f, _)| *f == skin.file)
                        .and_then(|(_, id)| *id);
                    self.image(out, id, pic);
                    skin.name.trim().to_uppercase()
                }
                None => {
                    let w = self.text_width(34.0, "?");
                    self.text(
                        out,
                        pic.0 + (pic.2 - w) / 2.0,
                        pic.1 + (pic.3 - 34.0) / 2.0,
                        34.0,
                        LO(),
                        "?",
                    );
                    "???".to_string()
                }
            };
            let line = match (focus == Some(i), shown) {
                (true, _) => AMBER(),
                (_, true) => HI(),
                _ => LINE(),
            };
            self.term_box(out, r, [0.0; 4], line);
            if focus == Some(i) {
                self.term_box(
                    out,
                    (r.0 + 1.0, r.1 + 1.0, r.2 - 2.0, r.3 - 2.0),
                    [0.0; 4],
                    line,
                );
            }
            let ink = if slot.is_some() { MD() } else { LO() };
            self.term_text(
                out,
                r.0 + 4.0,
                r.1 + pic_h + 1.0,
                SMALL,
                ink,
                &name,
                r.2 - 8.0,
            );
        }
        let rows = slots.len().div_ceil(SKIN_COLS);
        if v.skin_first + self.skin_rows_visible() < rows {
            self.text(
                out,
                d.0 + d.2 - 24.0,
                d.1 + d.3 - self.skin_detail() - 14.0,
                SMALL,
                LO(),
                "v",
            );
        }
        if v.skin_first > 0 {
            self.text(
                out,
                d.0 + d.2 - 24.0,
                d.1 + self.skin_head() - 2.0,
                SMALL,
                LO(),
                "^",
            );
        }
        // What the focus is on, and what a pick does.
        self.fill(
            out,
            (d.0 + 8.0, d.1 + d.3 - self.skin_detail(), d.2 - 16.0, 1.0),
            LINE(),
        );
        let (line1, line2) = match focus.and_then(|i| slots.get(i)) {
            Some(Some(k)) => {
                let name = t
                    .file_skins()
                    .get(*k)
                    .map_or(String::new(), |s| s.name.trim().to_uppercase());
                if t.file_skin() == Some(*k) {
                    (
                        format!("{name}  (SHOWN)"),
                        "BACK TO THE ANIMAL'S OWN MODEL: PICK IT AGAIN",
                    )
                } else if self.pad_used {
                    (name, "[A] SHOW IN THE 3D VIEW   [B] CLOSE")
                } else {
                    (name, "CLICK OR ENTER: SHOW IN THE 3D VIEW   ESC: CLOSE")
                }
            }
            _ => (
                "NOT FOUND YET".to_string(),
                "KILL IT, BE KILLED BY IT OR SCAN IT TO FIND IT",
            ),
        };
        let y = d.1 + d.3 - self.skin_detail() + self.sized(4.0, 2.0);
        self.term_text(out, d.0 + 10.0, y, SMALL, HI(), &line1, d.2 - 20.0);
        let y = y + self.sized(15.0, 22.0);
        self.term_text(out, d.0 + 10.0, y, SMALL, LO(), line2, d.2 - 20.0);
    }

    /// Draws up to [`PICS_PER_FRAME`] of the open box's skin pictures not
    /// drawn yet (a skin found, from its model).
    pub(super) fn update_skin_pics(&mut self, gpu: &Gpu) {
        let Some(v) = &self.term else { return };
        if v.term.skin_picker().is_none() {
            return;
        }
        let todo: Vec<(String, Option<usize>)> = v
            .term
            .file_slots()
            .iter()
            .flatten()
            .filter_map(|&k| {
                let s = v.term.file_skins().get(k)?;
                Some((s.file.clone(), s.menu))
            })
            .filter(|(f, _)| !v.skin_pics.iter().any(|(g, _)| g == f))
            .take(PICS_PER_FRAME)
            .collect();
        for (f, menu) in todo {
            let id = board::skin_picture(&mut self.hud, gpu, &self.huntdat, &f, menu);
            if let Some(v) = &mut self.term {
                v.skin_pics.push((f, id));
            }
        }
    }
}
