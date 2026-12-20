//! The mission HUD on the GamePad: a "Mission" button at the map's top, shown
//! during a mission hunt, which swaps the GamePad for the mission's status
//! (the figures and lines are `c2_core::game::mission_hud`); Back swaps it
//! back. The hunt runs on meanwhile; the TV is not touched. Drawn into its
//! own 1024x1024 texture at the GamePad's resolution; C shows the one quad
//! over the GamePad's view. Independent of GX2.
use crate::menu::Menu;
use crate::ui::{rect, wrap, Canvas, Rect, HEIGHT, WIDTH};
use alloc::{format, string::String};
use c2_core::game::{HudView, Hunt};

pub const TEX_W: usize = 1024;
pub const TEX_H: usize = 1024;
/// Texture pixels per logical unit (the GamePad's 854 across the 1280).
const SCALE: f32 = 854.0 / 1280.0;
pub const QUAD_FLOATS: usize = 24;

/// The status screen's place in the texture, and the button's, below it.
const STATUS_SRC: Rect = rect(0.0, 0.0, WIDTH, HEIGHT);
const BUTTON_SRC: Rect = rect(0.0, 740.0, 180.0, 60.0);
/// The button on the GamePad screen (logical 1280x720): right of the MENU
/// button, clear of the map's zoom button.
const BUTTON: Rect = rect(417.0, 9.0, 180.0, 60.0);
/// Back on the status screen.
const BACK: Rect = rect(24.0, 636.0, 220.0, 60.0);
const LINE: f32 = 46.0;
const SIZE: f32 = 32.0;
/// Touch coordinates (854x480) to logical units.
const TOUCH_K: f32 = WIDTH / 854.0;

/// Which view is up, and what the texture holds.
#[derive(Default)]
pub struct MissionHud {
    view: HudView,
    drawn: Option<String>,
}

impl MissionHud {
    /// A new hunt starts on the hunt screen.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// A GamePad touch (854x480). True when the HUD took it: the button on
    /// the hunt screen, any touch on the status screen (Back leaves it).
    pub fn touch(&mut self, hunt: &Hunt, x: f32, y: f32) -> bool {
        let shown = hunt.mission_hud_shown();
        let (x, y) = (x * TOUCH_K, y * TOUCH_K);
        match self.view.now(shown) {
            HudView::Status => {
                if BACK.contains(x, y) {
                    self.view = self.view.back();
                }
                true
            }
            HudView::Normal => {
                let hit = shown && BUTTON.contains(x, y);
                if hit {
                    self.view = self.view.pressed(shown);
                }
                hit
            }
        }
    }

    /// Draws what changed and fills the quad: 1 with the quad (status screen
    /// or button), 0 with none; plus 256 if the texture changed.
    pub fn draw(
        &mut self,
        menu: &Menu,
        hunt: &Hunt,
        c: &mut Canvas,
        pos: &mut [f32],
        uv: &mut [f32],
    ) -> u32 {
        let shown = hunt.mission_hud_shown();
        let view = self.view.now(shown);
        self.view = view;
        let status = hunt.mission_status().filter(|_| shown);
        let key = match (&status, view) {
            (Some(s), HudView::Status) => Some(format!("s{:?}", s.lines())),
            (Some(_), HudView::Normal) => Some(String::from("b")),
            _ => None,
        };
        let mut out = 0;
        if key != self.drawn {
            let whole = rect(0.0, 0.0, TEX_W as f32 / SCALE, TEX_H as f32 / SCALE);
            c.set_clip(None);
            c.clear(whole);
            if let (Some(s), Some(_)) = (&status, &key) {
                match view {
                    HudView::Status => paint_status(menu, c, s),
                    HudView::Normal => paint_button(menu, c),
                }
            }
            self.drawn = key.clone();
            out |= 256;
        }
        match (key, view) {
            (Some(_), HudView::Status) => quad(pos, uv, STATUS_SRC, rect(0.0, 0.0, WIDTH, HEIGHT)),
            (Some(_), HudView::Normal) => quad(pos, uv, BUTTON_SRC, BUTTON),
            _ => return out,
        }
        out | 1
    }
}

fn paint_button(menu: &Menu, c: &mut Canvas) {
    let t = menu.theme();
    let at = rect(0.0, BUTTON_SRC.y, BUTTON_SRC.w, BUTTON_SRC.h);
    c.fill(at, t.edge);
    c.fill(at.inset(3.0), t.panel);
    c.text_centered(&menu.font, at, SIZE, t.white, "MISSION");
}

fn paint_status(menu: &Menu, c: &mut Canvas, s: &c2_core::game::MissionStatus) {
    let t = menu.theme();
    c.fill(STATUS_SRC, t.bg);
    c.frame(STATUS_SRC.inset(6.0), 3.0, t.edge);
    let mut y = 28.0;
    for (i, l) in s.lines().iter().enumerate() {
        let (size, col) = match l.met {
            _ if i == 0 => (SIZE * 1.3, t.gold),
            Some(true) => (SIZE, t.white),
            Some(false) => (SIZE, t.red),
            None => (SIZE, t.text),
        };
        for (k, row) in wrap(&menu.font, size, WIDTH - 80.0, &l.text)
            .iter()
            .enumerate()
        {
            let row = if k > 0 {
                format!("  {row}")
            } else {
                row.clone()
            };
            if y + size > BACK.y - 8.0 {
                break;
            }
            c.text(&menu.font, 40.0, y, size, col, &row);
            y += LINE;
        }
    }
    c.fill(BACK, t.edge);
    c.fill(BACK.inset(3.0), t.panel);
    c.text_centered(&menu.font, BACK, SIZE, t.white, "BACK");
}

/// The texture canvas.
pub fn canvas(px: &mut [u8], pitch: usize) -> Canvas<'_> {
    Canvas::with_scale(px, pitch, TEX_W, TEX_H, SCALE)
}

/// One quad: `src` (texture, logical units) shown at `dst` (screen).
fn quad(pos: &mut [f32], uv: &mut [f32], src: Rect, dst: Rect) {
    let (x0, x1) = (
        dst.x / WIDTH * 2.0 - 1.0,
        (dst.x + dst.w) / WIDTH * 2.0 - 1.0,
    );
    let (y0, y1) = (
        1.0 - dst.y / HEIGHT * 2.0,
        1.0 - (dst.y + dst.h) / HEIGHT * 2.0,
    );
    let (u0, u1) = (
        src.x * SCALE / TEX_W as f32,
        (src.x + src.w) * SCALE / TEX_W as f32,
    );
    let (v0, v1) = (
        src.y * SCALE / TEX_H as f32,
        (src.y + src.h) * SCALE / TEX_H as f32,
    );
    let corners = [
        (x0, y0, u0, v0),
        (x1, y0, u1, v0),
        (x1, y1, u1, v1),
        (x0, y0, u0, v0),
        (x1, y1, u1, v1),
        (x0, y1, u0, v1),
    ];
    for (i, (x, y, u, v)) in corners.into_iter().enumerate() {
        pos[i * 4..i * 4 + 4].copy_from_slice(&[x, y, 0.0, 1.0]);
        uv[i * 4..i * 4 + 4].copy_from_slice(&[u, v, 1.0, 0.0]);
    }
}
