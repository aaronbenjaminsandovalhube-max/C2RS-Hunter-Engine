//! The host's player panel in the hunt: mute, kick and ban (`multiplayer` feature).
//!
//! F6 (or a tap on the PLAYERS button in touch mode) opens it. PageUp and PageDown pick a
//! player and F7, F8 and F9 mute, kick and ban them, or tap a row's buttons. Kicking and
//! banning ask twice.

use c2_multiplayer::moderation::ModAction;
use winit::keyboard::KeyCode;

use super::session_hud::{GOLD_TEXT, WHITE};
use super::*;

/// Rectangles `[x, y, w, h]` of one panel row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct RowRects {
    pub row: [f32; 4],
    pub mute: [f32; 4],
    pub kick: [f32; 4],
    pub ban: [f32; 4],
}

/// Where the panel's parts sit on `screen` for `rows` players, at `scale`.
pub(super) fn panel_rects(
    screen: (u32, u32),
    scale: f32,
    rows: usize,
) -> (Vec<RowRects>, [f32; 4]) {
    let line = 20.0 * scale;
    let w = (440.0 * scale).min(screen.0 as f32 - 16.0 * scale);
    let x = (screen.0 as f32 - w) * 0.5;
    let y = screen.1 as f32 * 0.2 + 22.0 * scale;
    let bw = 52.0 * scale;
    let gap = 4.0 * scale;
    let out = (0..rows)
        .map(|i| {
            let ry = y + (i as f32 + 1.5) * line;
            let b = |k: f32| [x + w - (k + 1.0) * (bw + gap), ry, bw, line - 2.0 * scale];
            RowRects {
                row: [x, ry, w, line - 2.0 * scale],
                ban: b(0.0),
                kick: b(1.0),
                mute: b(2.0),
            }
        })
        .collect();
    let button = [
        (screen.0 as f32 - 74.0 * scale) * 0.5,
        4.0 * scale,
        74.0 * scale,
        16.0 * scale,
    ];
    (out, button)
}

fn inside(p: (f32, f32), r: [f32; 4]) -> bool {
    p.0 >= r[0] && p.0 <= r[0] + r[2] && p.1 >= r[1] && p.1 <= r[1] + r[3]
}

/// What a tap at `p` asks for among `rects` (row, action by kind), if anything.
pub(super) fn tap_target(rects: &[RowRects], p: (f32, f32)) -> Option<(usize, Option<char>)> {
    rects.iter().enumerate().find_map(|(i, r)| {
        let kind = [(r.mute, 'm'), (r.kick, 'k'), (r.ban, 'b')]
            .into_iter()
            .find(|(b, _)| inside(p, *b))
            .map(|(_, k)| k);
        (kind.is_some() || inside(p, r.row)).then_some((i, kind))
    })
}

impl HuntView {
    fn scale_for(&self) -> f32 {
        (self.screen.1 as f32 / 480.0).floor().max(1.0)
    }

    /// F6, the PLAYERS button, the panel's keys and taps.
    pub(super) fn admin_keys(&mut self, input: &Input) {
        let Some(obs) = self.observer.as_ref().filter(|o| o.is_host()) else {
            self.mp_hud.admin.open = false;
            return;
        };
        let rows = obs.moderation_rows();
        let (rects, button) = panel_rects(self.screen, self.scale_for(), rows.len());
        let mut toggled = input.pressed(KeyCode::F6);
        let admin = &mut self.mp_hud.admin;
        let mut act: Option<(usize, char)> = None;
        for &p in &input.taps {
            if input.touch_mode && inside(p, button) {
                toggled = true;
            } else if admin.open {
                if let Some((i, kind)) = tap_target(&rects, p) {
                    admin.set_row(i);
                    act = kind.map(|k| (i, k));
                }
            }
        }
        if toggled {
            admin.toggle();
        }
        if !admin.open {
            return;
        }
        if input.pressed(KeyCode::PageDown) {
            admin.select(1, rows.len());
        }
        if input.pressed(KeyCode::PageUp) {
            admin.select(-1, rows.len());
        }
        for (key, k) in [(KeyCode::F7, 'm'), (KeyCode::F8, 'k'), (KeyCode::F9, 'b')] {
            if input.pressed(key) {
                act = Some((admin.row(rows.len()), k));
            }
        }
        let Some((i, kind)) = act else { return };
        let Some(&(player, ..)) = rows.get(i) else {
            return;
        };
        let action = match kind {
            'm' => ModAction::ToggleMute(player),
            'k' => ModAction::Kick(player),
            _ => ModAction::Ban(player),
        };
        let Some(go) = admin.request(action) else {
            self.message = Some((
                format!(
                    "Press again to {}",
                    if kind == 'k' { "kick" } else { "ban" }
                ),
                3.0,
            ));
            return;
        };
        let text = match self.observer.as_mut().map(|o| o.moderate(go)) {
            Some(Ok(line)) => line,
            Some(Err(e)) => format!("Failed: {e}"),
            None => return,
        };
        self.message = Some((text, 4.0));
    }

    /// The button and the panel.
    pub(super) fn draw_admin(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        let Some(obs) = self.observer.as_ref().filter(|o| o.is_host()) else {
            return;
        };
        let rows = obs.moderation_rows();
        let (rects, button) = panel_rects(screen, scale, rows.len());
        let admin = &self.mp_hud.admin;
        if self.touch_last && !admin.open {
            out.extend(self.hud.rect(
                button[0],
                button[1],
                button[2],
                button[3],
                [0.0, 0.0, 0.0, 0.55],
            ));
            out.extend(self.hud.label(
                button[0] + 6.0 * scale,
                button[1] + 4.0 * scale,
                9.0 * scale,
                [0.92; 4],
                "PLAYERS",
            ));
        }
        if !admin.open {
            return;
        }
        let top = screen.1 as f32 * 0.2 + 22.0 * scale;
        let w = rects.first().map_or(300.0 * scale, |r| r.row[2]);
        let x = rects.first().map_or(8.0 * scale, |r| r.row[0]);
        let h = (rows.len().max(1) as f32 + 2.0) * 20.0 * scale;
        out.extend(self.hud.rect(x, top, w, h, [0.0, 0.0, 0.0, 0.75]));
        out.extend(self.hud.label(
            x + 8.0 * scale,
            top + 5.0 * scale,
            10.0 * scale,
            GOLD_TEXT,
            "PLAYERS (F6 close, PgUp/PgDn, F7 mute, F8 kick, F9 ban)",
        ));
        if rows.is_empty() {
            out.extend(self.hud.label(
                x + 8.0 * scale,
                top + 30.0 * scale,
                9.0 * scale,
                [0.7; 4],
                "No other players",
            ));
        }
        let sel = admin.row(rows.len());
        for (i, ((player, name, muted), r)) in rows.iter().zip(&rects).enumerate() {
            if i == sel {
                out.extend(self.hud.rect(
                    r.row[0],
                    r.row[1],
                    r.row[2],
                    r.row[3],
                    [0.3, 0.3, 0.1, 0.6],
                ));
            }
            out.extend(self.hud.label(
                r.row[0] + 6.0 * scale,
                r.row[1] + 5.0 * scale,
                9.0 * scale,
                WHITE,
                name,
            ));
            for (rect, label, kind) in [
                (
                    r.mute,
                    if *muted { "UNMUTE" } else { "MUTE" },
                    ModAction::ToggleMute(*player),
                ),
                (r.kick, "KICK", ModAction::Kick(*player)),
                (r.ban, "BAN", ModAction::Ban(*player)),
            ] {
                let asked = admin.pending() == Some(kind);
                let fill = if asked {
                    [0.7, 0.2, 0.15, 0.9]
                } else {
                    [0.2, 0.2, 0.2, 0.85]
                };
                out.extend(self.hud.rect(rect[0], rect[1], rect[2], rect[3], fill));
                let text = if asked { "SURE?" } else { label };
                let tw = self.hud.label_width(8.0 * scale, text);
                out.extend(self.hud.label(
                    rect[0] + (rect[2] - tw) * 0.5,
                    rect[1] + 6.0 * scale,
                    8.0 * scale,
                    WHITE,
                    text,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taps_find_the_row_and_the_button() {
        let (rects, button) = panel_rects((1280, 720), 1.0, 3);
        let mid = |r: [f32; 4]| (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        assert_eq!(tap_target(&rects, mid(rects[1].kick)), Some((1, Some('k'))));
        assert_eq!(tap_target(&rects, mid(rects[2].ban)), Some((2, Some('b'))));
        assert_eq!(tap_target(&rects, mid(rects[0].mute)), Some((0, Some('m'))));
        let name = (rects[0].row[0] + 4.0, rects[0].row[1] + 4.0);
        assert_eq!(tap_target(&rects, name), Some((0, None)));
        assert_eq!(tap_target(&rects, (2.0, 2.0)), None);
        assert!(
            button[1] < rects[0].row[1],
            "the button sits above the panel"
        );
    }

    #[test]
    fn the_buttons_stay_on_a_narrow_screen() {
        let (rects, _) = panel_rects((640, 360), 1.0, 1);
        assert!(rects[0].mute[0] >= rects[0].row[0]);
        assert!(rects[0].ban[0] + rects[0].ban[2] <= 640.0);
    }
}
