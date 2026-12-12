//! The pause and exit prompts, and the hint bars: under a prompt, the open
//! map's, or the controls' (a PC setting).

use super::*;

impl HuntView {
    /// The pause and exit prompts and the one hint bar that fits; a
    /// script mod may have moved or hidden the hint bars ("keyhints").
    pub(super) fn draw_prompts(
        &self,
        screen: (u32, u32),
        scale: f32,
        out: &mut Vec<Sprite>,
        parts: &hud_look::Parts,
    ) {
        let bars = |out: &mut Vec<Sprite>| {
            let at = out.len();
            self.draw_bars(screen, scale, out);
            hud_look::place(parts, "keyhints", &self.hud, screen, out, at);
        };
        if self.dhc() {
            // Its screens take the place of the pause and exit prompts.
            self.draw_dhc_overlay(screen, out);
            if !self.hunt.paused && !self.hunt.show_exit() && !self.dialog_open() {
                bars(out);
            }
            return;
        }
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
            let hint = pause_hints(PauseInput {
                pad: self.pad_last,
                // A tap ends the pause with the phone's buttons only.
                tap: self.touch_last && self.kit.is_some(),
                back: self.touch_last && cfg!(target_os = "android"),
                trophy: self.hunt.opts.trophy,
                p_free: !self.key_bound(80),
            });
            self.hint_bar(out, screen, scale, below + 8.0 * scale, true, &hint);
        } else {
            bars(out);
        }
    }

    /// The open map's hint bar, or the controls'.
    fn draw_bars(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        if self.hunt.map_mode {
            let y = screen.1 as f32 - 28.0 * scale;
            self.hint_bar(out, screen, scale, y, true, self.map_hints());
        } else if self.setup.pc.hints != 0
            && !self.hud_hidden()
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

    /// Asking to leave: `EXIT.TGA` and its hints, or the kit's menu.
    fn draw_exit(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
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
            let items: Vec<_> = self
                .hex_entries()
                .into_iter()
                .map(|(label, key, _)| (label, key))
                .collect();
            k.menu(&self.hud, screen, &items, out);
            below = f32::NAN;
        }
        if !below.is_nan() {
            let hint: Vec<_> = self
                .bar_entries()
                .into_iter()
                .map(|(button, action, _)| (button, action))
                .collect();
            self.hint_bar(out, screen, scale, below + 8.0 * scale, true, &hint);
        }
    }

    /// The leave prompt's hints: leave, restart, resume (after a death,
    /// where resume leads; without a menu, the one new hunt).
    fn bar_entries(&self) -> Vec<(&'static str, &'static str, flow::Answer)> {
        flow::bar_entries(
            self.pad_last,
            self.hunt.death.is_some(),
            self.setup.from_menu,
        )
    }

    pub(super) fn hex_entries(&self) -> Vec<(&'static str, &'static str, flow::Answer)> {
        let mut entries = flow::hex_entries(
            self.pad_last,
            self.hunt.death.is_some(),
            self.setup.from_menu,
        );
        // The furthest right: the settings, with the 4 key or the pad's X.
        if self.hex_settings() {
            let key = if self.pad_last { "X" } else { "4" };
            entries.push(("OPTIONS", key, flow::Answer::Settings));
        }
        entries
    }

    /// The phone's menu has its OPTIONS hexagon: the hexagons are shown
    /// (not DHC OS's screens, not `EXIT.TGA`'s prompt) over a live hunter.
    pub(super) fn hex_settings(&self) -> bool {
        self.kit.is_some()
            && self.exit_img.is_none()
            && !self.dhc()
            && self.hunt.death.is_none()
            && self.hunt.show_exit()
    }

    /// The original prompt is up over a dead hunter: the pointer is shown to
    /// click it.
    pub(super) fn dead_prompt(&self) -> bool {
        !self.dhc() && self.hunt.death.is_some() && self.hunt.show_exit() && !self.flow.done
    }

    /// The answer under `at` on the original prompt as drawn: the phone's
    /// hexagons, or (a game with `EXIT.TGA`, or no phone buttons) the hint
    /// bar.
    pub(super) fn prompt_answer_at(&self, at: (f32, f32)) -> Option<flow::Answer> {
        if self.kit.is_some() && self.exit_img.is_none() {
            let order: Vec<_> = self.hex_entries().iter().map(|e| e.2).collect();
            let places = HuntKit::menu_places(self.screen, order.len());
            flow::answer_at(&places, &order, at)
        } else {
            let order: Vec<_> = self.bar_entries().iter().map(|e| e.2).collect();
            flow::answer_at(&self.exit_targets(self.screen), &order, at)
        }
    }

    /// Where the hint bar's entries are, left to right.
    fn exit_targets(&self, screen: (u32, u32)) -> Vec<flow::Target> {
        let scale = (screen.1 as f32 / 480.0).floor().max(1.0);
        let below = self
            .exit_img
            .and_then(|i| self.hud.image(i))
            .map_or(screen.1 as f32 / 2.0, |im| {
                (screen.1 as f32 + im.h as f32 * scale) / 2.0
            });
        let px = 8.0 * scale;
        let space = self.hud.label_width(px, " ");
        let widths: Vec<f32> = self
            .bar_entries()
            .into_iter()
            .map(|(button, action, _)| {
                self.hud.label_width(px, button) + space + self.hud.label_width(px, action)
            })
            .collect();
        flow::exit_targets(screen.0 as f32, below + 8.0 * scale, scale, &widths)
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
        } else if self.touch_last && teleport {
            &[("Tap", "Mark"), ("Relocate", "Go")]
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
        rows.extend(self.breath_hints(self.pad_last, k));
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

/// What the original pause's hints depend on.
#[derive(Debug, Clone, Copy, Default)]
struct PauseInput {
    /// The pad was used last.
    pad: bool,
    /// The last input was a touch, and a tap ends the pause.
    tap: bool,
    /// The last input was a touch on Android, which has a Back control.
    back: bool,
    /// The trophy room.
    trophy: bool,
    /// P is bound to nothing, so it pauses too.
    p_free: bool,
}

/// What each control does while paused. Escape, Select and Android's Back
/// only resume (`Hunt::press_escape`), except in the trophy room, which
/// they leave.
fn pause_hints(i: PauseInput) -> Vec<(&'static str, &'static str)> {
    let leave = "Exit menu";
    if i.tap || i.back {
        let mut hints = Vec::new();
        if i.tap {
            hints.push(("Tap", "Resume"));
        }
        if i.back && i.trophy {
            hints.push(("Back", leave));
        } else if i.back && !i.tap {
            hints.push(("Back", "Resume"));
        }
        return hints;
    }
    let (pause, escape, either) = match (i.pad, i.p_free) {
        (true, _) => ("Start", "Select", "Start / Select"),
        (false, true) => ("P", "Esc", "P / Esc"),
        (false, false) => ("Pause", "Esc", "Pause / Esc"),
    };
    if i.trophy {
        vec![(pause, "Resume"), (escape, leave)]
    } else {
        vec![(either, "Resume")]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pause_hint_says_escape_resumes() {
        let keys = PauseInput {
            p_free: true,
            ..PauseInput::default()
        };
        assert_eq!(pause_hints(keys), [("P / Esc", "Resume")]);
        let bound = PauseInput::default();
        assert_eq!(pause_hints(bound), [("Pause / Esc", "Resume")]);
        let pad = PauseInput { pad: true, ..keys };
        assert_eq!(pause_hints(pad), [("Start / Select", "Resume")]);
        // Only the trophy room is left from its pause.
        let room = PauseInput {
            trophy: true,
            ..keys
        };
        assert_eq!(pause_hints(room), [("P", "Resume"), ("Esc", "Exit menu")]);
        let room = PauseInput { pad: true, ..room };
        assert_eq!(
            pause_hints(room),
            [("Start", "Resume"), ("Select", "Exit menu")]
        );
        // Touch, whatever a pad did before.
        let tap = PauseInput { tap: true, ..pad };
        assert_eq!(pause_hints(tap), [("Tap", "Resume")]);
        let back = PauseInput { back: true, ..keys };
        assert_eq!(pause_hints(back), [("Back", "Resume")]);
        let phone = PauseInput { back: true, ..tap };
        assert_eq!(pause_hints(phone), [("Tap", "Resume")]);
        let room = PauseInput {
            trophy: true,
            ..phone
        };
        assert_eq!(
            pause_hints(room),
            [("Tap", "Resume"), ("Back", "Exit menu")]
        );
    }
}
