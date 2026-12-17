//! The live viewer of the DHC OS theme editor: the terminal's main menu and
//! its dinosaur and map carousels, drawn from the colour slots as they are
//! edited. Placeholder names stand in for the animals and maps, and the
//! pictures are empty frames: no 3D models and no game data are needed.
//!
//! The layout follows the game's (`c2-pc`'s `menu/terminal`), on its 800 x 600
//! canvas. It is a picture of the colours, not the game's renderer: the CRT
//! effects are left out.

use c2_formats::dhc_theme::{find, Theme};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Vec2};

/// The canvas the layout is made on, as the game's.
const W: f32 = 800.0;
const H: f32 = 600.0;
/// The content's left edge and width on the canvas.
const L: f32 = 20.0;
const CW: f32 = 760.0;
/// The text sizes: the menus' and the small captions'.
const PX: f32 = 16.0;
const SMALL: f32 = 12.0;

/// What the viewer shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum View {
    #[default]
    Main,
    Dinos,
    Maps,
}

impl View {
    pub(super) const ALL: [View; 3] = [View::Main, View::Dinos, View::Maps];

    pub(super) fn label(self) -> &'static str {
        match self {
            View::Main => "Main menu",
            View::Dinos => "Dinosaur carousel",
            View::Maps => "Map carousel",
        }
    }
}

/// Draws the colours' viewer `width` points wide.
pub(super) fn show(ui: &mut egui::Ui, theme: &Theme, view: View, width: f32) {
    let size = Vec2::new(width, width * H / W);
    let (resp, painter) = ui.allocate_painter(size, Sense::hover());
    let canvas = Canvas {
        painter,
        origin: resp.rect.min,
        scale: width / W,
        theme,
        hover: resp.hover_pos(),
    };
    canvas.frame();
    match view {
        View::Main => canvas.main_menu(),
        View::Dinos => canvas.carousel(true),
        View::Maps => canvas.carousel(false),
    }
}

struct Canvas<'a> {
    painter: egui::Painter,
    origin: Pos2,
    scale: f32,
    theme: &'a Theme,
    hover: Option<Pos2>,
}

impl Canvas<'_> {
    /// Slot `key`'s colour.
    fn c(&self, key: &str) -> Color32 {
        let [r, g, b] = self.theme.color(find(key).unwrap_or(0));
        Color32::from_rgb(r, g, b)
    }

    /// The panel colour over the background (the game draws it at 0.85).
    fn panel(&self) -> Color32 {
        mix(self.c("panel"), self.c("bg"), 0.85)
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(
            self.origin + Vec2::new(x, y) * self.scale,
            Vec2::new(w, h) * self.scale,
        )
    }

    fn fill(&self, r: (f32, f32, f32, f32), color: Color32) {
        self.painter
            .rect_filled(self.rect(r.0, r.1, r.2, r.3), 0.0, color);
    }

    /// A one-unit frame with `fill` inside.
    fn boxed(&self, r: (f32, f32, f32, f32), fill: Color32, line: Color32) {
        self.fill(r, fill);
        for s in [
            (r.0, r.1, r.2, 1.0),
            (r.0, r.1 + r.3 - 1.0, r.2, 1.0),
            (r.0, r.1, 1.0, r.3),
            (r.0 + r.2 - 1.0, r.1, 1.0, r.3),
        ] {
            self.fill(s, line);
        }
    }

    fn text(&self, x: f32, y: f32, px: f32, color: Color32, t: &str) {
        self.painter.text(
            self.origin + Vec2::new(x, y) * self.scale,
            Align2::LEFT_TOP,
            t,
            FontId::monospace(px * 0.85 * self.scale),
            color,
        );
    }

    /// Text centred on `cx`.
    fn centred(&self, cx: f32, y: f32, px: f32, color: Color32, t: &str) {
        self.painter.text(
            self.origin + Vec2::new(cx, y) * self.scale,
            Align2::CENTER_TOP,
            t,
            FontId::monospace(px * 0.85 * self.scale),
            color,
        );
    }

    /// Text ending at `right`.
    fn right(&self, right: f32, y: f32, px: f32, color: Color32, t: &str) {
        self.painter.text(
            self.origin + Vec2::new(right, y) * self.scale,
            Align2::RIGHT_TOP,
            t,
            FontId::monospace(px * 0.85 * self.scale),
            color,
        );
    }

    fn hovered(&self, r: (f32, f32, f32, f32)) -> bool {
        self.hover
            .is_some_and(|p| self.rect(r.0, r.1, r.2, r.3).contains(p))
    }

    /// The background and the top bar.
    fn frame(&self) {
        self.fill((0.0, 0.0, W, H), self.c("bg"));
        self.text(L, 12.0, PX, self.c("hi"), "DINOHUNT CORP // DHC-OS");
        self.right(L + CW, 14.0, SMALL, self.c("lo"), "HUNTER: PLACEHOLDER");
        self.fill((L, 34.0, CW, 1.0), self.c("line"));
    }

    /// The status bar: key hints at the left, `right` at the right.
    fn status(&self, hints: &str, right: &str) {
        self.fill((L, 568.0, CW, 1.0), self.c("line"));
        self.text(L, 576.0, SMALL, self.c("lo"), hints);
        self.right(L + CW, 576.0, SMALL, self.c("md"), right);
    }

    fn main_menu(&self) {
        self.text(60.0, 76.0, PX, self.c("lo"), "MAIN MENU");
        let items = [
            "HUNT",
            "HARDCORE HUNT",
            "SURVIVAL",
            "SPECIMEN DATABASE",
            "TROPHY ROOM",
            "OPTIONS",
            "HUNTERS",
            "CLASSIC MENU",
            "QUIT",
        ];
        let rows = |i: usize| (L + 30.0, 100.0 + i as f32 * 36.0, 380.0, 32.0);
        // The first row is selected; a row under the pointer takes over.
        let selected = (0..items.len())
            .find(|&i| self.hovered(rows(i)))
            .unwrap_or(0);
        for (i, item) in items.iter().enumerate() {
            let row = rows(i);
            let label = format!("[{}] {item}", i + 1);
            let y = row.1 + 8.0;
            if i == selected {
                self.fill(row, self.c("md"));
                self.boxed(
                    (row.0 + 1.0, row.1 + 1.0, row.2 - 2.0, row.3 - 2.0),
                    Color32::TRANSPARENT,
                    self.c("inv"),
                );
                self.text(row.0 + 4.0, y, PX, self.c("inv"), ">");
                self.text(row.0 + 30.0, y, PX, self.c("inv"), &label);
            } else {
                self.text(row.0 + 30.0, y, PX, self.c("md"), &label);
            }
        }
        let panel = (470.0, 96.0, 310.0, 196.0);
        self.boxed(panel, self.panel(), self.c("line"));
        let lines = [
            ("HUNTER  PLACEHOLDER", "hi"),
            ("ACCOUNT 2500 PTS", "md"),
            ("RANK    EXPERT", "md"),
            ("", "md"),
            ("RULES   RECIPE", "amber"),
            ("ISLANDS 2 RESTRICTED", "md"),
            ("LICENCE 200 PTS", "md"),
        ];
        for (i, (t, key)) in lines.iter().enumerate() {
            self.text(
                panel.0 + 12.0,
                panel.1 + 14.0 + i as f32 * 24.0,
                PX,
                self.c(key),
                t,
            );
        }
        self.text(
            panel.0,
            panel.1 + panel.3 + 12.0,
            SMALL,
            self.c("lo"),
            "Plan a hunt: area, targets, arms and gear.",
        );
        self.status("[ESC] BACK   UP/DOWN   ENTER", "DHC-OS");
    }

    fn carousel(&self, dinos: bool) {
        // The trail of stages along the top: the shown one lit.
        let stages = ["MAP", "DINOSAURS", "GUNS", "EQUIPMENT"];
        let here = if dinos { 1 } else { 0 };
        let mut x = L + 250.0;
        for (i, s) in stages.iter().enumerate() {
            let color = if i == here {
                self.c("hi")
            } else {
                self.c("faint")
            };
            self.text(x, 14.0, SMALL, color, s);
            x += s.len() as f32 * SMALL * 0.6 + 8.0;
            if i + 1 < stages.len() {
                self.text(x, 14.0, SMALL, self.c("faint"), ">");
                x += SMALL * 0.6 + 8.0;
            }
        }
        self.right(L + CW, 46.0, PX, self.c("yellow"), "TOTAL POINTS: 2500");

        let (top, h) = (72.0, 404.0);
        let record = (L, top, 176.0, h);
        let carousel = (L + 186.0, top, CW - 176.0 - 252.0 - 20.0, h);
        let info = (L + CW - 252.0, top, 252.0, h);
        self.fill(carousel, self.panel());
        self.fill(info, self.panel());
        self.record(record, dinos);
        self.carousel_items(carousel, dinos);
        self.info(info, dinos);
        self.bottom();
        self.status(
            if dinos {
                "[ESC] BACK   LEFT/RIGHT BROWSE   SPACE ADD   ENTER NEXT"
            } else {
                "[ESC] BACK   LEFT/RIGHT BROWSE   ENTER USE THIS MAP"
            },
            "POINTS LEFT 1800",
        );
    }

    /// The loadout record.
    fn record(&self, r: (f32, f32, f32, f32), dinos: bool) {
        self.fill(r, self.panel());
        let (x, w) = (r.0 + 10.0, r.2 - 20.0);
        self.text(x, r.1 + 8.0, SMALL, self.c("lo"), "LOADOUT RECORD");
        let mut y = r.1 + 34.0;
        self.fill((x, y - 6.0, w, 1.0), self.c("line"));
        let head = |s: &str, y: &mut f32| {
            self.text(x, *y, SMALL, self.c("lo"), s);
            *y += 18.0;
        };
        head("MAP", &mut y);
        self.text(x, y, SMALL, self.c("white"), "Placeholder Map 1");
        y += 28.0;
        head("DINOSAURS", &mut y);
        for name in ["Placeholder Dino A", "Placeholder Dino B"] {
            self.text(x, y, SMALL, self.c("red"), "x");
            self.text(
                x + 14.0,
                y,
                SMALL,
                self.c("blue"),
                &name[..name.len().min(16)],
            );
            y += 18.0;
        }
        if dinos {
            self.text(x, y, SMALL, self.c("lo"), "+1 MORE");
            y += 18.0;
        }
        y += 10.0;
        head("GUNS", &mut y);
        self.text(x, y, SMALL, self.c("red"), "x");
        self.text(x + 14.0, y, SMALL, self.c("white"), "Placeholder Gun");
        y += 28.0;
        head("EQUIPMENT", &mut y);
        self.text(x, y, SMALL, self.c("faint"), "Pending");
    }

    /// The carousel: neighbours peeking in from the edges, the centred
    /// item's empty frame, its name and tag, the chevrons.
    fn carousel_items(&self, c: (f32, f32, f32, f32), dinos: bool) {
        let cx = c.0 + c.2 / 2.0;
        let item_w = c.2 * 0.62;
        let item_h = (item_w * 0.75).min(c.3 - 110.0);
        let top = c.1 + 44.0;
        // Neighbours first, cut to the panel.
        let clip = self.rect(c.0 + 1.0, c.1, c.2 - 2.0, c.3);
        let side = self.painter.with_clip_rect(clip);
        for off in [-1.0f32, 1.0] {
            let (w, h) = (item_w * 0.6, item_h * 0.6);
            let reach = c.2 / 2.0 + w * 0.2;
            let r = (cx + off * reach - w / 2.0, top + (item_h - h) / 2.0, w, h);
            let rr = self.rect(r.0, r.1, r.2, r.3);
            side.rect_filled(rr, 0.0, mix(self.c("bg"), self.c("line"), 0.5));
            for e in [
                (r.0, r.1, r.2, 1.0),
                (r.0, r.1 + r.3 - 1.0, r.2, 1.0),
                (r.0, r.1, 1.0, r.3),
                (r.0 + r.2 - 1.0, r.1, 1.0, r.3),
            ] {
                side.rect_filled(self.rect(e.0, e.1, e.2, e.3), 0.0, self.c("faint"));
            }
        }
        let mid = (cx - item_w / 2.0, top, item_w, item_h);
        self.boxed(mid, self.c("bg"), self.c("md"));
        self.centred(
            cx,
            mid.1 + mid.3 / 2.0 - 6.0,
            SMALL,
            self.c("faint"),
            "NO PICTURE",
        );
        self.centred(cx, c.1 + 12.0, SMALL, self.c("lo"), "2/5");
        let y = mid.1 + mid.3 + 12.0;
        let (name, color) = if dinos {
            ("PLACEHOLDER DINO 2", self.c("blue"))
        } else {
            ("PLACEHOLDER MAP 2", self.c("white"))
        };
        self.centred(cx, y, PX, color, name);
        let tag = if dinos {
            "ADDED TO YOUR HUNT"
        } else {
            "IN YOUR LOADOUT"
        };
        self.centred(cx, y + 22.0, SMALL, self.c("hi"), tag);
        self.centred(cx, y + 40.0, SMALL, self.c("red"), "NOT ENOUGH POINTS");
        for (x, label) in [(c.0 + 8.0, "<"), (c.0 + c.2 - 24.0, ">")] {
            let r = (x - 4.0, mid.1 + mid.3 / 2.0 - 16.0, 28.0, 32.0);
            let color = if self.hovered(r) {
                self.c("hi")
            } else {
                self.c("md")
            };
            self.text(x, r.1 + 8.0, PX, color, label);
        }
    }

    /// The survey of the highlighted item.
    fn info(&self, r: (f32, f32, f32, f32), dinos: bool) {
        let (x, mut y) = (r.0 + 12.0, r.1 + 12.0);
        let name = if dinos {
            "PLACEHOLDER DINO 2"
        } else {
            "PLACEHOLDER MAP 2"
        };
        self.text(x, y, SMALL, self.c("hi"), name);
        y += 22.0;
        self.fill((x, y - 6.0, r.2 - 24.0, 1.0), self.c("line"));
        let rows: [(&str, &str); 5] = if dinos {
            [
                ("CLASS     ", "PLACEHOLDER"),
                ("DIET      ", "PLACEHOLDER"),
                ("LICENCE   ", "200 PTS"),
                ("STATUS    ", "CONFIRMED"),
                ("NOTE      ", "SURVEY TEXT"),
            ]
        } else {
            [
                ("AREA      ", "PLACEHOLDER"),
                ("TIME      ", "DAWN DAY NIGHT"),
                ("RULES     ", "RECIPE"),
                ("STATUS    ", "CONFIRMED"),
                ("NOTE      ", "SURVEY TEXT"),
            ]
        };
        for (head, value) in rows {
            let key = match head.trim() {
                "STATUS" => "ok",
                "RULES" | "LICENCE" => "amber",
                _ => "md",
            };
            self.text(x, y, SMALL, self.c("lo"), head);
            self.text(x + 10.0 * SMALL * 0.6, y, SMALL, self.c(key), value);
            y += 20.0;
        }
        y += 8.0;
        self.text(x, y, SMALL, self.c("lo"), "A line of the");
        self.text(x, y + 16.0, SMALL, self.c("lo"), "item's description.");
    }

    /// The bottom bar: the buttons and the points left.
    fn bottom(&self) {
        let y = 72.0 + 404.0 + 8.0;
        let next = (L + CW - 100.0, y + 18.0, 100.0, 36.0);
        let probe = (L, y + 18.0, 330.0, 36.0);
        let button = |r: (f32, f32, f32, f32), label: &str, base: &str, hi: &str| {
            let key = if self.hovered(r) { hi } else { base };
            self.fill(r, self.c(key));
            self.centred(r.0 + r.2 / 2.0, r.1 + 10.0, PX, self.c("white"), label);
        };
        button(probe, "DEPLOY OBSERVATION PROBE", "probe", "probe_hi");
        button(next, "NEXT", "button", "button_hi");
        self.right(
            L + CW - 120.0,
            y + 4.0,
            SMALL,
            self.c("orange"),
            "POINTS LEFT 1800",
        );
    }
}

/// `a` over `b` at `alpha`.
fn mix(a: Color32, b: Color32, alpha: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) * alpha + f32::from(y) * (1.0 - alpha) + 0.5) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}
