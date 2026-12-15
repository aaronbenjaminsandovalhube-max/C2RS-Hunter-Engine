//! The trophy room's keys and prompts, and trophy plaques.

use super::*;
use crate::settings::KILL_PLAQUE;
use c2_formats::sav::TrophyItem;

/// What the trophy room asks before doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ask {
    Remove,
    Lock,
}

/// What a key, a pad button or a tap asks of the trophy room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Act {
    /// The next free stand, to the left or the right.
    Move(i32),
    Remove,
    Lock,
    Yes,
    No,
}

/// The pad's answer to the trophy room: the D-pad moves the trophy, X
/// removes, Y locks; with a question up, A is yes and B no.
pub(super) fn pad_act(pad: &c2_pad::Frame, asking: bool) -> Option<Act> {
    use c2_pad::Action as P;
    if asking {
        return if pad.pressed(P::Run) {
            Some(Act::Yes)
        } else if pad.pressed(P::Jump) {
            Some(Act::No)
        } else {
            None
        };
    }
    if pad.pressed(P::Reload) {
        Some(Act::Move(-1))
    } else if pad.pressed(P::Rack) {
        Some(Act::Move(1))
    } else if pad.pressed(P::NextWeapon) {
        Some(Act::Remove)
    } else if pad.pressed(P::Call) {
        Some(Act::Lock)
    } else {
        None
    }
}

/// Where the trophy room's buttons go: `(x, y, w, h, act)` in screen
/// pixels, one row at the top, each as wide as its label needs and tall
/// enough for a finger (about 11% of the screen's height, which is over
/// 40 dp on a phone held sideways).
pub(super) fn button_row(
    screen: (u32, u32),
    scale: f32,
    widths: &[(Act, f32)],
) -> Vec<(f32, f32, f32, f32, Act)> {
    let (sw, sh) = (screen.0 as f32, screen.1 as f32);
    let h = (20.0 * scale).max(sh * 0.11);
    let gap = 6.0 * scale;
    let n = widths.len().max(1) as f32;
    let mut ws: Vec<f32> = widths
        .iter()
        .map(|&(_, w)| (w + 16.0 * scale).max(sh * 0.2))
        .collect();
    let total = ws.iter().sum::<f32>() + gap * (n - 1.0);
    let room = sw * 0.96;
    if total > room {
        let k = (room - gap * (n - 1.0)) / ws.iter().sum::<f32>();
        ws.iter_mut().for_each(|w| *w *= k);
    }
    let mut x = (sw - ws.iter().sum::<f32>() - gap * (n - 1.0)) / 2.0;
    let y = 40.0 * scale;
    widths
        .iter()
        .zip(ws)
        .map(|(&(act, _), w)| {
            let r = (x, y, w, h, act);
            x += w + gap;
            r
        })
        .collect()
}

impl HuntView {
    /// The trophy room: `[` / `]` or the D-pad move the trophy shown to the
    /// next free stand that way, R (X) removes it, L (Y) locks or unlocks
    /// it, both asked first: Y / N (A / B). The buttons at the top take
    /// taps and clicks.
    pub(super) fn trophy_keys(&mut self, input: &Input) {
        let asking = self.ask.is_some();
        let key = |k| input.pressed(k);
        let mut act = pad_act(&input.pad, asking);
        if asking {
            if key(KeyCode::KeyY) {
                act = Some(Act::Yes);
            } else if key(KeyCode::KeyN) || key(KeyCode::Escape) {
                act = Some(Act::No);
            }
        } else if key(KeyCode::KeyR) {
            act = Some(Act::Remove);
        } else if key(KeyCode::KeyL) {
            act = Some(Act::Lock);
        } else if key(KeyCode::BracketLeft) {
            act = Some(Act::Move(-1));
        } else if key(KeyCode::BracketRight) {
            act = Some(Act::Move(1));
        }
        let taps = input.taps.iter().copied();
        let click = (input.clicked && !input.grabbed && !input.touching())
            .then_some(input.cursor)
            .flatten();
        let buttons = self.trophy_buttons(self.screen);
        for at in taps.chain(click) {
            if let Some(&(.., a)) = buttons
                .iter()
                .find(|&&(x, y, w, h, _)| at.0 >= x && at.0 <= x + w && at.1 >= y && at.1 <= y + h)
            {
                act = Some(a);
            }
        }
        if let Some(a) = act {
            self.trophy_do(a);
        }
    }

    /// Does what the trophy room was asked.
    fn trophy_do(&mut self, act: Act) {
        if let Some(ask) = self.ask {
            match act {
                Act::Yes => {
                    match ask {
                        Ask::Remove => self.hunt.remove_current_trophy(),
                        Ask::Lock => {
                            let _ = self.hunt.toggle_lock_current();
                        }
                    }
                    self.ask = None;
                }
                Act::No => self.ask = None,
                _ => {}
            }
            return;
        }
        let Some(slot) = self.hunt.trophy_body else {
            return;
        };
        let locked = self.hunt.room.bodies.get(slot).is_some_and(|b| b.locked());
        match act {
            Act::Remove if locked => {
                self.message = Some(("Locked: unlock it first".into(), 3.0));
            }
            Act::Remove => self.ask = Some(Ask::Remove),
            Act::Lock => self.ask = Some(Ask::Lock),
            Act::Move(dir) => {
                if !self.hunt.move_current_trophy(self.view.area(), dir) {
                    self.message = Some(("No free stand that way".into(), 2.0));
                }
            }
            Act::Yes | Act::No => {}
        }
    }

    /// The buttons' labels name the keys, or the pad's buttons after a pad
    /// was used.
    fn trophy_labels(&self) -> Vec<(Act, &'static str)> {
        if self.ask.is_some() {
            return if self.pad_last {
                vec![(Act::Yes, "A  Yes"), (Act::No, "B  No")]
            } else {
                vec![(Act::Yes, "Y  Yes"), (Act::No, "N  No")]
            };
        }
        if self.hunt.trophy_body.is_none() {
            return Vec::new();
        }
        if self.pad_last {
            vec![
                (Act::Move(-1), "Left  Move"),
                (Act::Move(1), "Right  Move"),
                (Act::Remove, "X  Remove"),
                (Act::Lock, "Y  Lock"),
            ]
        } else {
            vec![
                (Act::Move(-1), "[  Move"),
                (Act::Move(1), "]  Move"),
                (Act::Remove, "R  Remove"),
                (Act::Lock, "L  Lock"),
            ]
        }
    }

    /// The buttons now shown, with their places.
    fn trophy_buttons(&self, screen: (u32, u32)) -> Vec<(f32, f32, f32, f32, Act)> {
        if !self.hunt.opts.trophy {
            return Vec::new();
        }
        let scale = (screen.1 as f32 / 480.0).floor().max(1.0);
        let px = 8.0 * scale;
        let widths: Vec<_> = self
            .trophy_labels()
            .into_iter()
            .map(|(a, t)| (a, self.hud.label_width(px, t)))
            .collect();
        button_row(screen, scale, &widths)
    }

    /// The record the plaque shows: the trophy's (the room's, or a kill's
    /// when the setting is the plaque), or a kill's that left no trophy.
    pub(super) fn shown_plaque(&self) -> Option<TrophyItem> {
        if let Some(slot) = self.hunt.trophy_body {
            let in_hunt = !self.hunt.opts.trophy;
            if !in_hunt || self.setup.pc.kill_card == KILL_PLAQUE {
                return self.hunt.room.bodies.get(slot).copied();
            }
            return None;
        }
        self.kill_plaque.as_ref().map(|(b, ..)| *b)
    }

    /// A trophy's plaque: its lines of label and value.
    pub(super) fn plaque_lines(&self, b: &TrophyItem) -> Vec<Vec<(&'static str, String)>> {
        let info = self
            .hunt
            .herd
            .species
            .get(b.ctype.max(0) as usize)
            .map(|s| &s.info);
        let (name, mass, length) = info.map_or((String::new(), 0.0, 0.0), |i| {
            (i.name.clone(), i.mass, i.length)
        });
        let weapon = self
            .weapon_infos
            .get(b.weapon.max(0) as usize)
            .map_or("", |w| w.name.as_str());
        let us = self.hunt.room.options.sys != 0;
        let (sc, date, time) = (b.scale, b.date, b.time);
        let (weight, len, range) = if us {
            (
                format!("{:.2}t", mass * sc * sc / 0.907),
                format!("{:.2}ft", length * sc / 0.3),
                format!("{:.1}ft", b.range / 0.3),
            )
        } else {
            (
                format!("{:.2}T", mass * sc * sc),
                format!("{:.2}m", length * sc),
                format!("{:.1}m", b.range),
            )
        };
        let (d, m, y) = (date & 255, (date >> 10) & 255, date >> 20);
        let date = if us {
            format!("{m}.{d}.{y}")
        } else {
            format!("{d}.{m}.{y}")
        };
        let time = format!("{}:{:02}", (time >> 10) & 255, time & 255);
        let lock = if b.locked() { "  (locked)" } else { "" };
        let area = crate::save::area_title(&self.setup.game_dir, b.area());
        vec![
            vec![("Name: ", name + lock)],
            vec![("Weight: ", weight + " "), ("Length: ", len)],
            vec![
                ("Weapon: ", format!("{weapon}    ")),
                ("Score: ", b.score.to_string()),
            ],
            vec![("Range: ", range + "  "), ("Area: ", area)],
            vec![("Date: ", date + "   "), ("Time: ", time)],
        ]
    }

    /// `DrawTrophyText`: the trophy's record on its plaque.
    pub(super) fn plaque_text(&self, b: &TrophyItem, x0: f32, y0: f32, scale: f32) -> Vec<Sprite> {
        let lines = self.plaque_lines(b);
        let (grey, yellow) = ([0.75, 0.75, 0.75, 1.0], [0.75, 0.75, 0.0, 1.0]);
        let px = 8.0 * scale;
        let mut out = Vec::new();
        for (i, parts) in lines.iter().enumerate() {
            let y = y0 + (18.0 + 16.0 * i as f32) * scale;
            let mut x = x0 + 16.0 * scale;
            for (label, value) in parts.iter() {
                for (t, c) in [(*label, grey), (value.as_str(), yellow)] {
                    out.extend(
                        self.hud
                            .label(x + scale, y + scale, px, [0.0, 0.0, 0.0, 1.0], t),
                    );
                    out.extend(self.hud.label(x, y, px, c, t));
                    x += self.hud.label_width(px, t);
                }
            }
        }
        out
    }

    /// The trophy room's "Esc to exit" banner, top centre.
    pub(super) fn draw_trophy_banner(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        if !self.hunt.opts.trophy {
            return;
        }
        if let Some((id, w)) = self
            .trophy_exit_img
            .and_then(|i| self.hud.image(i).map(|im| (i, im.w as f32)))
        {
            let x = (screen.0 as f32 - w * scale) / 2.0;
            out.push(Sprite::new(id, x, 2.0 * scale, scale));
        }
    }

    /// The plaque of the trophy shown: the game's picture with its record,
    /// or the kit's.
    pub(super) fn draw_plaque(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        let Some(item) = self.shown_plaque() else {
            return;
        };
        if self.dhc() {
            if let Some(rect) = self.plaque_rect(screen, scale) {
                self.draw_dhc_plaque(&item, rect, scale, out);
            }
        } else if let Some((id, w, h)) = self
            .plaque_img
            .and_then(|i| self.hud.image(i).map(|im| (i, im.w as f32, im.h as f32)))
        {
            let y = screen.1 as f32 - (h + 12.0) * scale;
            let x = if self.hunt.opts.trophy {
                screen.0 as f32 - (w + 16.0) * scale
            } else {
                (screen.0 as f32 - w * scale) / 2.0
            };
            out.push(Sprite::new(id, x, y, scale));
            out.extend(self.plaque_text(&item, x, y, scale));
        } else if let Some(k) = &self.kit {
            let lines = self.plaque_lines(&item);
            k.plaque(&self.hud, screen, self.hunt.opts.trophy, &lines, out);
        }
        self.draw_stamp(out);
    }

    /// The red "Tranquilized" stamp across a tranquilized kill's plaque.
    fn draw_stamp(&self, out: &mut Vec<Sprite>) {
        let (Some(id), Some([x, y, w, h]), true) = (
            self.stamp_img,
            self.hunt_plaque_rect(),
            self.plaque_stamped(),
        ) else {
            return;
        };
        let Some(im) = self.hud.image(id) else {
            return;
        };
        let sw = w * 0.85;
        let sh = sw * im.h as f32 / im.w as f32;
        out.push(Sprite {
            size: Some([sw, sh]),
            color: [1.0, 1.0, 1.0, 0.45],
            ..Sprite::new(id, x + (w - sw) / 2.0, y + (h - sh) / 2.0, 1.0)
        });
    }

    /// The trophy room's question over its buttons.
    pub(super) fn draw_trophy_prompt(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        if !self.hunt.opts.trophy {
            return;
        }
        let px = 8.0 * scale;
        let buttons = self.trophy_buttons(screen);
        let labels = self.trophy_labels();
        for (&(x, y, w, h, act), (_, t)) in buttons.iter().zip(&labels) {
            let yes = act == Act::Yes;
            let fill = if yes { 0.55 } else { 0.7 };
            out.extend(self.hud.rect(x, y, w, h, [0.0, 0.0, 0.0, fill]));
            let tw = self.hud.label_width(px, t);
            let c = if self.ask.is_some() {
                [0.95, 0.85, 0.2, 1.0]
            } else {
                [0.85, 0.85, 0.85, 1.0]
            };
            out.extend(
                self.hud
                    .label(x + (w - tw) / 2.0, y + (h - px) / 2.0, px, c, t),
            );
        }
        let (Some(ask), Some(&(x, y, ..))) = (self.ask, buttons.first()) else {
            return;
        };
        let locked = self
            .hunt
            .trophy_body
            .and_then(|s| self.hunt.room.bodies.get(s))
            .is_some_and(|b| b.locked());
        let q = match ask {
            Ask::Remove => "Remove this trophy?",
            Ask::Lock if locked => "Unlock this trophy?",
            Ask::Lock => "Lock this trophy (it can't be removed)?",
        };
        let tw = self.hud.label_width(px, q);
        let at = (x + 0.0).min(screen.0 as f32 - tw - 8.0 * scale).max(0.0);
        let h = buttons.first().map_or(0.0, |b| b.3);
        out.extend(self.hud.rect(
            at,
            y + h + 4.0 * scale,
            tw + 16.0 * scale,
            20.0 * scale,
            [0.0, 0.0, 0.0, 0.7],
        ));
        out.extend(self.hud.label(
            at + 8.0 * scale,
            y + h + 10.0 * scale,
            px,
            [0.95, 0.85, 0.2, 1.0],
            q,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_pad::Action as P;

    fn pressed(a: P) -> c2_pad::Frame {
        let mut f = c2_pad::Frame::default();
        f.press(a);
        f
    }

    #[test]
    fn the_pad_moves_removes_and_locks_then_answers() {
        assert_eq!(pad_act(&pressed(P::Reload), false), Some(Act::Move(-1)));
        assert_eq!(pad_act(&pressed(P::Rack), false), Some(Act::Move(1)));
        assert_eq!(pad_act(&pressed(P::NextWeapon), false), Some(Act::Remove));
        assert_eq!(pad_act(&pressed(P::Call), false), Some(Act::Lock));
        // With a question up only A and B count: the D-pad cannot move.
        assert_eq!(pad_act(&pressed(P::Run), true), Some(Act::Yes));
        assert_eq!(pad_act(&pressed(P::Jump), true), Some(Act::No));
        assert_eq!(pad_act(&pressed(P::Rack), true), None);
        assert_eq!(pad_act(&pressed(P::Run), false), None);
    }

    #[test]
    fn buttons_are_finger_sized_apart_and_on_screen() {
        let labels = [
            (Act::Move(-1), 70.0),
            (Act::Move(1), 70.0),
            (Act::Remove, 90.0),
            (Act::Lock, 70.0),
        ];
        // A phone held sideways, and a desktop window.
        for screen in [(1280u32, 540u32), (1920, 1080), (640, 360)] {
            let scale = (screen.1 as f32 / 480.0).floor().max(1.0);
            let row = button_row(screen, scale, &labels);
            assert_eq!(row.len(), 4);
            for (i, &(x, _, w, h, _)) in row.iter().enumerate() {
                assert!(x >= 0.0 && x + w <= screen.0 as f32, "{screen:?}");
                assert!(h >= screen.1 as f32 * 0.11 - 0.01, "{screen:?}");
                if let Some(&(nx, ..)) = row.get(i + 1) {
                    assert!(x + w <= nx, "{screen:?} overlap");
                }
            }
        }
    }
}
