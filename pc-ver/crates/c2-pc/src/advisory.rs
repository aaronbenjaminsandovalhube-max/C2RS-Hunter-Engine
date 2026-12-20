//! The one-time advisory shown before the PC menus on a phone (Android's
//! `--pc-menu-advisory FILE`): the PC boards were drawn for a mouse, so a
//! touch screen can find them awkward. "OK" closes it for this start;
//! "Don't show again" also writes `FILE`, and the advisory is not shown
//! while that file exists. A tap, the pad's A (Enter) and its D-pad
//! (left / right) work; B (Escape) is OK.

use std::path::PathBuf;

use winit::keyboard::KeyCode;

use crate::gpu::Gpu;
use crate::hud::{Hud, Sprite};
use crate::input::Input;
use crate::scene::{MakeScene, Scene};

/// What the advisory says.
pub const TEXT: &str = "Some users may find the PC menu awkward on touch screens. \
For a smoother touch experience, use the Android menu or DHC OS. \
Controller support is enabled and can make the game easier to play.";

const OK: &str = "OK";
const HIDE: &str = "Don't show again";

/// What a frame's input decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Ok,
    Hide,
}

/// A button's rectangle: x, y, width, height.
type Rect = (f32, f32, f32, f32);

/// The two buttons (OK, Don't show again) for a `w` x `h` screen with text
/// size `px`: side by side near the bottom, tall enough for a finger.
fn buttons(w: f32, h: f32, px: f32) -> [Rect; 2] {
    let (bw, bh) = ((w * 0.4).max(px * 12.0).min(w * 0.45), px * 3.0);
    let gap = w * 0.04;
    let x0 = (w - 2.0 * bw - gap) / 2.0;
    let y = h - bh - h * 0.08;
    [(x0, y, bw, bh), (x0 + bw + gap, y, bw, bh)]
}

fn inside(r: Rect, p: (f32, f32)) -> bool {
    p.0 >= r.0 && p.0 < r.0 + r.2 && p.1 >= r.1 && p.1 < r.1 + r.3
}

/// One frame of input: the new focused button (0 OK, 1 Don't show again) and
/// the choice made, if any. `click`: a tap or click this frame, where.
fn decide(
    focus: usize,
    rects: &[Rect; 2],
    click: Option<(f32, f32)>,
    left: bool,
    right: bool,
    enter: bool,
    escape: bool,
) -> (usize, Option<Choice>) {
    let by = |i: usize| [Choice::Ok, Choice::Hide][i];
    if let Some(p) = click {
        if let Some(i) = rects.iter().position(|r| inside(*r, p)) {
            return (i, Some(by(i)));
        }
    }
    let focus = if left {
        0
    } else if right {
        1
    } else {
        focus
    };
    if enter {
        (focus, Some(by(focus)))
    } else if escape {
        (focus, Some(Choice::Ok))
    } else {
        (focus, None)
    }
}

pub struct Advisory {
    hud: Hud,
    /// Written when the player chooses not to see this again.
    marker: PathBuf,
    next: Option<MakeScene>,
    focus: usize,
    size: (u32, u32),
    chosen: bool,
}

/// `next`, preceded by the advisory unless `marker` exists.
pub fn before(marker: PathBuf, next: MakeScene) -> MakeScene {
    if marker.exists() {
        return next;
    }
    Box::new(move |gpu| {
        Ok(Box::new(Advisory {
            hud: Hud::new(gpu),
            marker,
            next: Some(next),
            focus: 0,
            size: (0, 0),
            chosen: false,
        }) as Box<dyn Scene>)
    })
}

/// 8-pixel font steps keep the glyphs sharp.
fn text_px(h: f32) -> f32 {
    ((h / 24.0 / 8.0).round().max(2.0)) * 8.0
}

impl Scene for Advisory {
    fn title(&self) -> String {
        "c2rs".into()
    }

    fn update(&mut self, _gpu: &Gpu, _dt: f32, input: &Input) {
        if self.chosen || self.size.0 == 0 {
            return;
        }
        let (w, h) = (self.size.0 as f32, self.size.1 as f32);
        let rects = buttons(w, h, text_px(h));
        let click = input.clicked.then_some(input.cursor).flatten();
        let (focus, choice) = decide(
            self.focus,
            &rects,
            click,
            input.pressed(KeyCode::ArrowLeft),
            input.pressed(KeyCode::ArrowRight),
            input.pressed(KeyCode::Enter),
            input.pressed(KeyCode::Escape),
        );
        self.focus = focus;
        if let Some(choice) = choice {
            if choice == Choice::Hide {
                if let Err(e) = std::fs::write(&self.marker, b"") {
                    tracing::warn!("{}: {e}", self.marker.display());
                }
            }
            self.chosen = true;
        }
    }

    fn clear_color(&self) -> [f64; 3] {
        [0.05, 0.06, 0.05]
    }

    fn handles_escape(&self) -> bool {
        true
    }

    fn next(&mut self) -> Option<MakeScene> {
        self.chosen.then(|| self.next.take()).flatten()
    }

    fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, screen: (u32, u32)) {
        self.size = screen;
        let (w, h) = (screen.0 as f32, screen.1 as f32);
        let px = text_px(h);
        let margin = w * 0.08;
        let mut sprites: Vec<Sprite> = Vec::new();
        let mut y = h * 0.1;
        for line in crate::notice::wrap(&self.hud, TEXT, px, w - 2.0 * margin) {
            sprites.extend(self.hud.label(margin, y, px, [0.95, 0.9, 0.75, 1.0], &line));
            y += px * 1.5;
        }
        for (i, (r, name)) in buttons(w, h, px).iter().zip([OK, HIDE]).enumerate() {
            let on = i == self.focus;
            let fill = if on {
                [0.35, 0.3, 0.1, 0.95]
            } else {
                [0.12, 0.14, 0.12, 0.95]
            };
            sprites.extend(self.hud.rect(r.0, r.1, r.2, r.3, fill));
            let edge = if on {
                [0.95, 0.8, 0.3, 1.0]
            } else {
                [0.4, 0.4, 0.4, 1.0]
            };
            let t = (px / 8.0).max(1.0);
            sprites.extend(self.hud.rect(r.0, r.1, r.2, t, edge));
            sprites.extend(self.hud.rect(r.0, r.1 + r.3 - t, r.2, t, edge));
            sprites.extend(self.hud.rect(r.0, r.1, t, r.3, edge));
            sprites.extend(self.hud.rect(r.0 + r.2 - t, r.1, t, r.3, edge));
            let tw = self.hud.label_width(px, name);
            sprites.extend(self.hud.label(
                r.0 + (r.2 - tw) / 2.0,
                r.1 + (r.3 - px) / 2.0,
                px,
                [0.95, 0.9, 0.75, 1.0],
                name,
            ));
        }
        self.hud.draw(gpu, pass, screen, &sprites);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects() -> [Rect; 2] {
        buttons(1280.0, 720.0, text_px(720.0))
    }

    #[test]
    fn a_tap_on_a_button_chooses_it() {
        let r = rects();
        let mid = |r: Rect| (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
        assert_eq!(
            decide(0, &r, Some(mid(r[0])), false, false, false, false).1,
            Some(Choice::Ok)
        );
        assert_eq!(
            decide(0, &r, Some(mid(r[1])), false, false, false, false).1,
            Some(Choice::Hide)
        );
        assert_eq!(
            decide(0, &r, Some((1.0, 1.0)), false, false, false, false).1,
            None
        );
    }

    #[test]
    fn the_pad_moves_the_focus_and_confirms() {
        let r = rects();
        let (f, c) = decide(0, &r, None, false, true, false, false);
        assert_eq!((f, c), (1, None));
        assert_eq!(
            decide(f, &r, None, false, false, true, false).1,
            Some(Choice::Hide)
        );
        assert_eq!(
            decide(0, &r, None, false, false, true, false).1,
            Some(Choice::Ok)
        );
        assert_eq!(
            decide(1, &r, None, false, false, false, true).1,
            Some(Choice::Ok)
        );
    }

    #[test]
    fn the_buttons_are_finger_sized_and_on_screen() {
        for (w, h) in [(1280.0, 720.0), (2400.0, 1080.0), (800.0, 360.0)] {
            let px = text_px(h);
            let r = buttons(w, h, px);
            assert!(r[0].2 + r[1].2 < w && r[0].0 >= 0.0 && r[1].0 + r[1].2 <= w);
            assert!(r[0].1 + r[0].3 <= h);
            // At least ~7% of the short side tall: about 5 mm on a phone.
            assert!(r[0].3 >= h * 0.07, "{w}x{h}: {}", r[0].3);
        }
    }

    #[test]
    fn the_text_is_the_agreed_wording() {
        assert!(TEXT.starts_with("Some users may find the PC menu awkward on touch screens."));
        assert!(TEXT.ends_with("easier to play."));
    }
}
