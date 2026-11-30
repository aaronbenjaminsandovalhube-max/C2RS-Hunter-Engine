//! The pause and exit prompts, and the hint bars: under a prompt, the open
//! map's, or the controls' (a PC setting).

use super::*;

impl HuntView {
    /// The pause and exit prompts and the one hint bar that fits.
    pub(super) fn draw_prompts(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        let pause_below = self.draw_pause(screen, scale, out);
        if self.hunt.show_exit() {
            self.draw_exit(screen, scale, out);
        } else if self.hunt.paused {
            let below = pause_below.unwrap_or_else(|| {
                self.pause_img
                    .and_then(|i| self.hud.image(i))
                    .map_or(screen.1 as f32 / 2.0, |im| {
                        (screen.1 as f32 + im.h as f32 * scale) / 2.0
                    })
            });
            let hint: &[(&str, &str)] = if self.pad_last {
                &[("Start", "Resume"), ("Select", "Exit menu")]
            } else {
                &[("P", "Resume"), ("Esc", "Exit menu")]
            };
            self.hint_bar(out, screen, scale, below + 8.0 * scale, true, hint);
        } else if self.hunt.map_mode {
            let y = screen.1 as f32 - 28.0 * scale;
            self.hint_bar(out, screen, scale, y, true, self.map_hints());
        } else if self.setup.pc.hints != 0
            && self.hunt.death.is_none()
            && !self.touch.on
            && self.picker.is_none()
        {
            self.draw_control_hints(screen, scale, out);
        }
    }

    /// Paused: `PAUSE.TGA`, or the kit's popup (not under the exit
    /// prompt), whose bottom edge it returns.
    fn draw_pause(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) -> Option<f32> {
        if !self.hunt.paused {
            return None;
        }
        if let Some((id, w, h)) = self
            .pause_img
            .and_then(|i| self.hud.image(i).map(|im| (i, im.w, im.h)))
        {
            let x = (screen.0 as f32 - w as f32 * scale) / 2.0;
            let y = (screen.1 as f32 - h as f32 * scale) / 2.0;
            out.push(Sprite::new(id, x, y, scale));
            return None;
        }
        self.kit
            .as_ref()
            .filter(|_| !self.hunt.show_exit())
            .map(|k| k.popup(&self.hud, screen, "Paused", out))
    }

    /// Asking to leave in the DHC OS terminal's look (its option on): a
    /// panel with the same keys as `EXIT.TGA`'s prompt.
    fn draw_term_exit(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        use crate::menu::palette::{BG, HI, LINE, LO, MD};
        let ((x, y, w, h), rows) = term_exit_rects(screen, scale);
        out.extend(
            self.hud
                .rect(x - scale, y - scale, w + 2.0 * scale, h + 2.0 * scale, LINE),
        );
        out.extend(self.hud.rect(x, y, w, h, [BG[0], BG[1], BG[2], 0.94]));
        let px = 14.0 * scale;
        let small = 12.0 * scale;
        let line = |out: &mut Vec<Sprite>, row: f32, size: f32, c: [f32; 4], t: &str| {
            out.extend(
                self.hud
                    .label(x + 20.0 * scale, y + row * scale, size, c, t),
            );
        };
        line(out, 16.0, small, LO, "DHC-OS // FIELD LINK");
        out.extend(self.hud.rect(
            x + 12.0 * scale,
            y + 36.0 * scale,
            w - 24.0 * scale,
            scale,
            LINE,
        ));
        line(out, 48.0, px, HI, "LEAVE THE HUNT?");
        let keys = if self.pad_last {
            ["A", "Y", "B"]
        } else {
            ["Y", "R", "N"]
        };
        let labels = [
            format!("[{}] LEAVE AND SAVE", keys[0]),
            format!("[{}] RESTART (THIS HUNT IS NOT SAVED)", keys[1]),
            format!("[{}] RESUME", keys[2]),
        ];
        for (i, r) in labels.iter().enumerate() {
            let on = i == self.exit_focus;
            if on {
                let (rx, ry, rw, rh) = rows[i];
                out.extend(
                    self.hud
                        .rect(rx, ry, rw, rh, [LINE[0], LINE[1], LINE[2], 0.45]),
                );
            }
            line(out, 82.0 + i as f32 * 26.0, px, if on { HI } else { MD }, r);
        }
    }

    /// Whether the exit prompt is the terminal-look panel (clickable).
    pub(super) fn term_exit_prompt(&self) -> bool {
        self.hunt.show_exit() && self.kit.is_none() && crate::menu::terminal_look(&self.setup.pc)
    }

    /// Runs button `i` of the exit prompt: leave, restart, resume.
    pub(super) fn exit_button(&mut self, i: usize) {
        match i {
            0 => self.hunt.confirm_exit(),
            1 if !self.hunt.opts.trophy => self.restart_hunt(),
            2 => self.hunt.exit_prompt = false,
            _ => {}
        }
    }

    /// The terminal-look prompt's buttons by keys (up/down, Enter) and
    /// the pointer (hover focuses, a click runs).
    pub(super) fn term_exit_input(&mut self, input: &Input) {
        let moved = input.cursor != self.exit_cursor;
        self.exit_cursor = input.cursor;
        if input.pressed(KeyCode::ArrowDown) || input.pressed(KeyCode::Tab) {
            self.exit_focus = (self.exit_focus + 1) % 3;
        }
        if input.pressed(KeyCode::ArrowUp) {
            self.exit_focus = (self.exit_focus + 2) % 3;
        }
        let (_, rows) =
            term_exit_rects(self.screen, (self.screen.1 as f32 / 480.0).floor().max(1.0));
        let hit = rows.iter().position(|&(x, y, w, h)| {
            input
                .cursor
                .is_some_and(|(px, py)| px >= x && py >= y && px < x + w && py < y + h)
        });
        if let Some(i) = hit {
            if moved {
                self.exit_focus = i;
            }
            if input.clicked && !input.grabbed {
                self.exit_button(i);
                return;
            }
        }
        if input.pressed(KeyCode::Enter) || input.pressed(KeyCode::NumpadEnter) {
            self.exit_button(self.exit_focus);
        }
    }

    /// Asking to leave: `EXIT.TGA` and its hints, or the kit's menu.
    fn draw_exit(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        if self.kit.is_none() && crate::menu::terminal_look(&self.setup.pc) {
            self.draw_term_exit(screen, scale, out);
            return;
        }
        let mut below = screen.1 as f32 / 2.0;
        if let Some((id, w, h)) = self
            .exit_img
            .and_then(|i| self.hud.image(i).map(|im| (i, im.w, im.h)))
        {
            let x = (screen.0 as f32 - w as f32 * scale) / 2.0;
            let y = (screen.1 as f32 - h as f32 * scale) / 2.0;
            out.push(Sprite::new(id, x, y, scale));
            below = y + h as f32 * scale;
        } else if let Some(k) = &self.kit {
            // The phone's menu: hexagons along the top, each with its
            // key.
            let keys = if self.pad_last {
                ["Y", "B", "A"]
            } else {
                ["R", "N", "Y"]
            };
            let items = [
                ("RESTART", keys[0]),
                ("RESUME", keys[1]),
                ("ESCAPE!", keys[2]),
            ];
            k.menu(&self.hud, screen, &items, out);
            below = f32::NAN;
        }
        let hint: &[(&str, &str)] = if self.pad_last {
            &[("A", "Leave"), ("Y", "Restart"), ("B", "Resume")]
        } else {
            &[("Y", "Leave"), ("R", "Restart"), ("N", "Resume")]
        };
        if !below.is_nan() {
            self.hint_bar(out, screen, scale, below + 8.0 * scale, true, hint);
        }
    }

    /// The open map's hints: pad or keys, zoomable or not, teleporting or
    /// not.
    fn map_hints(&self) -> &'static [(&'static str, &'static str)] {
        let zoom = self.setup.pc.map_zoom != 0;
        let teleport = self.hunt.can_teleport();
        if self.pad_last && !teleport {
            if zoom {
                &[("R-stick", "Pointer"), ("RB", "Close")]
            } else {
                &[("RB", "Close")]
            }
        } else if self.pad_last {
            &[
                ("D-pad / R-stick", "Move"),
                ("RT", "Mark"),
                ("A", "Go"),
                ("RB", "Close"),
            ]
        } else if !zoom {
            if teleport {
                &[
                    ("Mouse", "Move"),
                    ("Click", "Mark"),
                    ("Enter", "Go"),
                    ("Tab", "Close"),
                ]
            } else {
                &[("Tab", "Close")]
            }
        } else if !teleport {
            &[
                ("Wheel", "Zoom"),
                ("Right-drag", "Pan"),
                ("Home", "Full map"),
                ("Tab", "Close"),
            ]
        } else {
            &[
                ("Wheel", "Zoom"),
                ("Right-drag", "Pan"),
                ("Click", "Mark"),
                ("Enter", "Go"),
                ("Tab", "Close"),
            ]
        }
    }

    /// The controls' hints (bottom right), with the keys as bound or the
    /// pad's buttons.
    fn draw_control_hints(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        let k = &self.hunt.room.options.keys;
        let pick = format!("1-6 / {}", keys_name(self.pick_key()));
        let keyboard = [
            ("Tab".to_string(), "Map"),
            (keys::name(k.binoculars), "Binoculars"),
            (pick, "Next gun (hold: choose)"),
            (keys::name(k.change_call), "Next call (hold: choose)"),
            (keys::name(k.jump), "Jump"),
            (keys::name(k.crouch), "Crouch"),
        ];
        let pad = [
            ("RB".to_string(), "Map"),
            ("LB".to_string(), "Binoculars"),
            ("Y".to_string(), "Weapon (hold: choose)"),
            ("X".to_string(), "Call (hold: choose)"),
            ("L stick click".to_string(), "Sprint"),
            ("D-pad down".to_string(), "Next call"),
            ("A".to_string(), "Jump"),
            ("D-pad up".to_string(), "Crouch"),
        ];
        let mut rows: Vec<(String, &str)> = if self.pad_last {
            pad.to_vec()
        } else {
            keyboard.to_vec()
        };
        if self.pad_last && self.hunt.opts.observer {
            rows.retain(|(button, _)| !["X", "Y", "LB", "D-pad down"].contains(&button.as_str()));
        }
        rows.extend(self.light_hints(self.pad_last));
        rows.extend(self.extra_hints(self.pad_last));
        let rows: Vec<(&str, &str)> = rows.iter().map(|(b, a)| (b.as_str(), *a)).collect();
        let y = screen.1 as f32 - 28.0 * scale;
        self.hint_bar(out, screen, scale, y, false, &rows);
    }

    /// A strip of `(button, action)` hints: centred at `y`, or (not
    /// `centre`) at the right edge; buttons gold, actions pale.
    pub(super) fn hint_bar(
        &self,
        out: &mut Vec<Sprite>,
        screen: (u32, u32),
        scale: f32,
        y: f32,
        centre: bool,
        hints: &[(&str, &str)],
    ) {
        let px = 8.0 * scale;
        let gap = 14.0 * scale;
        let space = self.hud.label_width(px, " ");
        let width: f32 = hints
            .iter()
            .map(|(b, a)| self.hud.label_width(px, b) + space + self.hud.label_width(px, a))
            .sum::<f32>()
            + gap * hints.len().saturating_sub(1) as f32;
        // Keep all controller hints readable on phone and Deck screens.
        let available = screen.0 as f32 - 32.0 * scale;
        if width > available && hints.len() > 1 {
            let mut lines = Vec::new();
            let mut first = 0;
            let mut used = 0.0;
            for (i, (button, action)) in hints.iter().enumerate() {
                let item =
                    self.hud.label_width(px, button) + space + self.hud.label_width(px, action);
                let next = used + if i > first { gap } else { 0.0 } + item;
                if next > available && i > first {
                    lines.push(&hints[first..i]);
                    first = i;
                    used = item;
                } else {
                    used = next;
                }
            }
            lines.push(&hints[first..]);
            for (i, line) in lines.iter().enumerate() {
                self.hint_bar(
                    out,
                    screen,
                    scale,
                    y - (lines.len() - 1 - i) as f32 * 24.0 * scale,
                    centre,
                    line,
                );
            }
            return;
        }
        let pad = 8.0 * scale;
        let x0 = if centre {
            (screen.0 as f32 - width) / 2.0
        } else {
            screen.0 as f32 - width - pad - 8.0 * scale
        };
        out.extend(self.hud.rect(
            x0 - pad,
            y - 6.0 * scale,
            width + 2.0 * pad,
            20.0 * scale,
            [0.0, 0.0, 0.0, 0.6],
        ));
        let mut x = x0;
        for (b, a) in hints {
            out.extend(self.hud.label(x, y, px, [0.94, 0.78, 0.27, 1.0], b));
            x += self.hud.label_width(px, b) + space;
            out.extend(self.hud.label(x, y, px, [0.85, 0.85, 0.8, 1.0], a));
            x += self.hud.label_width(px, a) + gap;
        }
    }
}

/// The terminal-look exit panel and its three buttons' rows.
type PanelRects = ((f32, f32, f32, f32), [(f32, f32, f32, f32); 3]);

fn term_exit_rects(screen: (u32, u32), scale: f32) -> PanelRects {
    let (sw, sh) = (screen.0 as f32, screen.1 as f32);
    let (w, h) = (460.0 * scale, 176.0 * scale);
    let (x, y) = ((sw - w) / 2.0, (sh - h) / 2.0);
    let row = |i: usize| {
        (
            x + 12.0 * scale,
            y + (82.0 + i as f32 * 26.0 - 4.0) * scale,
            w - 24.0 * scale,
            24.0 * scale,
        )
    };
    ((x, y, w, h), [row(0), row(1), row(2)])
}
