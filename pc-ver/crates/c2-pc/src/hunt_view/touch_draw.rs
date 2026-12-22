//! What the touch buttons look like: each control's picture from the
//! hunt's `TouchTheme` (the phone's art, a theme's sheet, or our drawn
//! buttons with text labels) at the shared places of `touch_layout`, so the
//! picture is where the touch answers. Also the drawn hexagons of the
//! weapon and call pickers for a game without the phone's art.

use super::touch::RIPPLE;
use super::touch_layout::Layout;
use super::*;
use crate::menu::kit::LIGHT;
use crate::touch_geom::Edge;
use crate::touch_theme::Source;
use c2_formats::touch_theme::Ctl;

const INK: [f32; 3] = [0.1, 0.1, 0.1];

/// The shift that moves a block spanning `lo`..`hi` into the bottom corner
/// of a `screen`: its right edge (or left, when `right` is false) and its
/// bottom edge `margin` pixels in from the screen's.
pub(super) fn corner_shift(
    lo: [f32; 2],
    hi: [f32; 2],
    screen: (u32, u32),
    right: bool,
    margin: f32,
) -> [f32; 2] {
    let dx = if right {
        screen.0 as f32 - margin - hi[0]
    } else {
        margin - lo[0]
    };
    let dy = screen.1 as f32 - margin - hi[1];
    [dx, dy]
}

impl HuntView {
    /// The buttons' translucent backs, under the compass and the buttons
    /// (not in the map, the trophy room or observing, which have only some
    /// of them).
    pub(super) fn draw_touch_panels(&self, out: &mut Vec<Sprite>) {
        let Some(t) = &self.touch_art else { return };
        if !(self.touch.on && !self.hunt.map_mode && self.touch_full()) {
            return;
        }
        let Some(a) = t.art(Ctl::Back, false) else {
            return;
        };
        let g = self.touch_geom();
        for edge in [Edge::Left, Edge::Right] {
            let (x, y, w, h) = g.back(edge);
            let uv = match edge {
                Edge::Left => [0.0, 0.0, 1.0, 1.0],
                Edge::Right => [1.0, 0.0, 0.0, 1.0],
            };
            out.push(Sprite {
                uv,
                size: Some([w, h]),
                color: [1.0, 1.0, 1.0, a.back_alpha],
                ..Sprite::new(a.image, x, y, 1.0)
            });
        }
    }

    /// The rounds (the bullet pictures) on the phone's touch layout move to
    /// the bottom corner the stick does not take: the right, or the left
    /// when lefty. The top corners stay clear for the menu tab and the
    /// compass. The rounds keep their arrangement; `rounds` is what the
    /// weapon drew this frame.
    pub(super) fn touch_rounds_to_corner(&self, rounds: &mut [Sprite], scale: f32) {
        if !self.touch.on || rounds.is_empty() {
            return;
        }
        let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
        for s in rounds.iter() {
            let [w, h] = super::hud_look::sprite_size(&self.hud, s);
            lo = [lo[0].min(s.x), lo[1].min(s.y)];
            hi = [hi[0].max(s.x + w), hi[1].max(s.y + h)];
        }
        let right = !self.touch_geom().lefty;
        let [dx, dy] = corner_shift(lo, hi, self.screen, right, 6.0 * scale);
        for s in rounds.iter_mut() {
            s.x += dx;
            s.y += dy;
        }
    }

    /// A word centred on (x, y) in the 8x8 font, `px` tall.
    fn word(
        &self,
        (x, y): (f32, f32),
        px: f32,
        color: [f32; 4],
        text: &str,
        out: &mut Vec<Sprite>,
    ) {
        let w = self.hud.label_width(px, text);
        out.extend(self.hud.label(x - w / 2.0, y - px / 2.0, px, color, text));
    }

    /// `px`, made smaller if `text` would be wider than `max` at it.
    fn fit(&self, px: f32, max: f32, text: &str) -> f32 {
        let w = self.hud.label_width(px, text);
        if w > max {
            (px * max / w).floor().max(6.0)
        } else {
            px
        }
    }

    /// A round control: the theme's picture (pressed while `held`) at
    /// `circle`, with `label` over our drawn buttons; without a picture the
    /// phone kit's yellow disc and word.
    fn round_ctl(
        &self,
        ctl: Ctl,
        held: bool,
        (x, y, d): (f32, f32, f32),
        alpha: f32,
        label: &str,
        out: &mut Vec<Sprite>,
    ) {
        let art = self.touch_art.as_ref().and_then(|t| t.art(ctl, held));
        let Some(a) = art else {
            if let Some(k) = &self.kit {
                k.disc_at((x, y, d), [0.95, 0.86, 0.25, alpha * 0.8], out);
                k.centred_text(
                    (x, y),
                    (d * 0.3).round(),
                    [0.1, 0.1, 0.1, alpha],
                    label,
                    out,
                );
            }
            return;
        };
        out.push(Sprite {
            size: Some([d, d]),
            color: [1.0, 1.0, 1.0, alpha],
            ..Sprite::new(a.image, x - d / 2.0, y - d / 2.0, 1.0)
        });
        let sheet_number = ctl == Ctl::Weapon && self.touch_source() != Source::Apk;
        if a.drawn || sheet_number {
            let px = self.fit((d * 0.26).round(), d * 0.74, label);
            self.word((x, y), px, [INK[0], INK[1], INK[2], alpha], label, out);
        }
    }

    fn touch_source(&self) -> Source {
        self.touch_art.as_ref().map_or(Source::Drawn, |t| t.source)
    }

    /// The buttons over the hunt.
    pub(super) fn draw_touch(&self, out: &mut Vec<Sprite>) {
        let Some(t) = &self.touch_art else { return };
        if !self.touch.on {
            return;
        }
        let lay = self.touch_layout();
        let kitless = self.kit.is_none();
        if self.hunt.map_mode {
            // The way back out of the map.
            let (x, y, w, h) = lay.compass;
            self.map_button((x + w / 2.0, y + h / 2.0, lay.geom.button()), 0.9, out);
            return;
        }
        let stick_held = self.touch.stick.is_some();
        let a = if stick_held { 0.95 } else { 0.7 };
        let (sx, sy, sd) = lay.stick;
        self.round_ctl(Ctl::Stick, stick_held, (sx, sy, sd), a, "", out);
        let (kx, ky) = self.touch.knob;
        self.round_ctl(
            Ctl::Knob,
            stick_held,
            (sx + kx, sy + ky, sd * 0.43),
            a,
            "",
            out,
        );
        // Every mode has a way to the menu, the trophy room and observing
        // included.
        if kitless {
            self.menu_tab(&lay, out);
        }
        if !self.touch_full() {
            return;
        }
        if kitless {
            // The compass's place: the way into the map.
            let (x, y, w, h) = lay.compass;
            self.map_button((x + w / 2.0, y + h / 2.0, lay.geom.button()), 0.85, out);
        }
        let prefs = self.setup.pc.touch;
        let fire_held = self.touch.fire.is_some();
        if let Some(c) = lay.attached {
            // The fire button at the weapon; the left one is binoculars.
            let a = if fire_held { 1.0 } else { 0.85 };
            self.round_ctl(Ctl::Fire, fire_held, c, a, "FIRE", out);
        }
        if self.touch_armed() && prefs.fire == FIRE_LEFT {
            let a = if fire_held { 1.0 } else { 0.85 };
            self.round_ctl(Ctl::Fire, fire_held, lay.left, a, "FIRE", out);
        } else {
            let on = self.hunt.bin_mode;
            let a = if on { 1.0 } else { 0.85 };
            self.round_ctl(Ctl::Binoculars, on, lay.left, a, "BINO", out);
        }
        let held = |kind| matches!(self.touch.hold, Some((_, k, _)) if k == kind);
        let a = if held(Pick::Call) { 1.0 } else { 0.85 };
        // The phone's call: a gold ring spreads from the button and fades.
        if let Some(t0) = self.touch.called {
            let f = t0.elapsed().as_secs_f32() / RIPPLE;
            if let (Some(art), true) = (t.art(Ctl::CallCircle, false), f < 1.0) {
                let (x, y, d) = lay.call;
                let d = d * (1.0 + 1.6 * f);
                out.push(Sprite {
                    size: Some([d, d]),
                    color: [1.0, 1.0, 1.0, 1.0 - f],
                    ..Sprite::new(art.image, x - d / 2.0, y - d / 2.0, 1.0)
                });
            }
        }
        self.round_ctl(Ctl::Call, held(Pick::Call), lay.call, a, "CALL", out);
        let ws = &self.hunt.weapons;
        let w = ws.target;
        let wheld = held(Pick::Weapon);
        let a = if wheld || ws.pose().is_some() {
            1.0
        } else {
            0.7
        };
        let label = (w + 1).to_string();
        match t.weapon_picture(w) {
            // The APK's picture of the weapon.
            Some(id) => {
                let (x, y, d) = lay.weapon;
                out.push(Sprite {
                    size: Some([d, d]),
                    color: [1.0, 1.0, 1.0, a],
                    ..Sprite::new(id, x - d / 2.0, y - d / 2.0, 1.0)
                });
            }
            None => self.round_ctl(Ctl::Weapon, wheld, lay.weapon, a, &label, out),
        }
        // The rounds left, small at the button's top right corner.
        if ws.pose().is_some() {
            let (x, y, d) = lay.weapon;
            let px = (lay.geom.sh * 0.026).round();
            let ammo = self.kit_ammo();
            match &self.kit {
                Some(k) => k.text_right((x + d * 0.55, y - d * 0.72), px, LIGHT, &ammo, out),
                None => {
                    let right = x + d * 0.55;
                    let at = (right - self.hud.label_width(px, &ammo), y - d * 0.72);
                    out.extend(self.hud.label(
                        at.0 + 1.0,
                        at.1 + 1.0,
                        px,
                        [0.0, 0.0, 0.0, 0.8],
                        &ammo,
                    ));
                    out.extend(self.hud.label(at.0, at.1, px, LIGHT, &ammo));
                }
            }
        }
    }

    /// The compass's place without the phone's art: a round button that
    /// opens the map (and closes it again).
    fn map_button(&self, c: (f32, f32, f32), alpha: f32, out: &mut Vec<Sprite>) {
        if self.kit.is_some() {
            // The phone's own: its yellow disc and word.
            self.round_ctl(Ctl::Call, false, c, alpha, "map", out);
            return;
        }
        let art = self
            .touch_art
            .as_ref()
            .and_then(|t| t.art(Ctl::Call, false));
        let Some(a) = art else { return };
        let (x, y, d) = c;
        out.push(Sprite {
            size: Some([d, d]),
            color: [1.0, 1.0, 1.0, alpha],
            ..Sprite::new(a.image, x - d / 2.0, y - d / 2.0, 1.0)
        });
        self.word(
            (x, y),
            (d * 0.26).round(),
            [INK[0], INK[1], INK[2], alpha],
            "MAP",
            out,
        );
    }

    /// The "menu" tab at the top middle (the DHC OS screens' MENU tab is
    /// not drawn when these buttons are).
    fn menu_tab(&self, lay: &Layout, out: &mut Vec<Sprite>) {
        let (x, y, w, h) = lay.tab;
        out.extend(self.hud.rect(x, y, w, h, [0.1, 0.1, 0.12, 0.7]));
        self.word(
            (x + w / 2.0, y + h / 2.0),
            (h * 0.55).round(),
            [0.95, 0.86, 0.25, 1.0],
            "MENU",
            out,
        );
    }

    /// The weapon or call picker as drawn hexagons (no phone art): each a
    /// name and, for a weapon, its rounds, the picked one ringed.
    pub(super) fn draw_drawn_hexes(&self, row: usize, out: &mut Vec<Sprite>) {
        let Some(t) = &self.touch_art else { return };
        let list = self.pick_list(self.picker_kind);
        let places = HuntKit::hex_places(self.screen, list.len());
        for (n, (&i, (x, y, w, h))) in list.iter().zip(places).enumerate() {
            out.push(Sprite {
                size: Some([w, h]),
                color: [1.0, 1.0, 1.0, 0.9],
                ..Sprite::new(t.cell, x, y, 1.0)
            });
            let (name, sub) = match self.picker_kind {
                Pick::Weapon => {
                    let ws = &self.hunt.weapons;
                    let shots = ws.rounds(i);
                    let sub = if shots > 0 {
                        shots.to_string()
                    } else {
                        "empty".to_string()
                    };
                    (ws.info[i].name.to_string(), sub)
                }
                Pick::Call => (
                    self.call_name_of(i as i32)
                        .unwrap_or_else(|| format!("Call {}", i as i32 - 9)),
                    String::new(),
                ),
            };
            let on = [0.95, 0.9, 0.7, 1.0];
            let px = (h * 0.12).round().max(8.0);
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            let lines = wrap(&name, |s| self.hud.label_width(px, s) <= w * 0.8);
            let total = lines.len() as f32 + if sub.is_empty() { 0.0 } else { 1.0 };
            let mut ly = cy - total * px * 1.15 / 2.0 + px * 0.6;
            for line in &lines {
                self.word((cx, ly), px, on, line, out);
                ly += px * 1.15;
            }
            if !sub.is_empty() {
                self.word((cx, ly), px * 0.9, [0.8, 0.8, 0.8, 1.0], &sub, out);
            }
            if n == row {
                out.push(Sprite {
                    size: Some([w, h]),
                    ..Sprite::new(t.active, x, y, 1.0)
                });
            }
        }
    }
}

/// `text` broken at spaces into lines that each `fit`.
fn wrap(text: &str, fit: impl Fn(&str) -> bool) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(l) if fit(&format!("{l} {word}")) => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines.truncate(3);
    lines
}

#[cfg(test)]
mod tests {
    use super::{corner_shift, wrap};

    #[test]
    fn long_names_break_at_spaces() {
        let fit = |s: &str| s.len() <= 10;
        assert_eq!(wrap("Tranquilizer Rifle", fit), ["Tranquilizer", "Rifle"]);
        assert_eq!(wrap("Bow", fit), ["Bow"]);
        assert!(wrap("", fit).is_empty());
    }

    /// A block at the top left moved to the bottom right ends `margin` in
    /// from the right and the bottom; to the left it starts `margin` in.
    #[test]
    fn a_block_moves_into_the_bottom_corner_with_its_margin() {
        let (lo, hi, screen) = ([6.0, 6.0], [100.0, 50.0], (1920, 1080));
        let [dx, dy] = corner_shift(lo, hi, screen, true, 12.0);
        assert_eq!((hi[0] + dx, hi[1] + dy), (1908.0, 1068.0));
        let [dx, dy] = corner_shift(lo, hi, screen, false, 12.0);
        assert_eq!((lo[0] + dx, hi[1] + dy), (12.0, 1068.0));
    }
}
