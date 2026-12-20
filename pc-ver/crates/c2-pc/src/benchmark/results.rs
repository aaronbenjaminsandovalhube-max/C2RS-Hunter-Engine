//! The results screen: the run's text, any key, click or tap goes back to
//! the menus. On the desktop O opens the folder with the full results.

use std::path::PathBuf;

use winit::keyboard::KeyCode;

use crate::gpu::Gpu;
use crate::hud::Hud;
use crate::input::Input;
use crate::scene::{MakeScene, Scene};

/// Seconds the screen ignores input, so the press that ended a run does not
/// close it.
const GRACE_S: f32 = 0.6;
const BACKDROP: [f32; 4] = [0.0, 0.0, 0.0, 0.8];

pub struct ResultsScene {
    hud: Hud,
    lines: Vec<String>,
    game_dir: PathBuf,
    reg: i32,
    folder: Option<PathBuf>,
    /// The whole summary, what Share sends.
    text: String,
    age: f32,
    done: bool,
    /// Where Share and Done were drawn (taps), when the app can share.
    buttons: Option<[Rect; 2]>,
}

type Rect = (f32, f32, f32, f32);

/// The lines of the summary the screen shows: through the table, not the
/// settings (they are in the saved files).
pub fn screen_lines(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text
        .lines()
        .take_while(|l| !l.starts_with("Video settings"))
        .map(str::to_string)
        .collect();
    // Where the whole run was saved.
    out.extend(
        text.lines()
            .filter(|l| l.starts_with("Full results"))
            .map(str::to_string),
    );
    out
}

impl ResultsScene {
    pub fn new(
        gpu: &Gpu,
        text: &str,
        game_dir: PathBuf,
        reg: i32,
        folder: Option<PathBuf>,
    ) -> Self {
        ResultsScene {
            hud: Hud::new(gpu),
            lines: screen_lines(text),
            text: text.to_string(),
            buttons: None,
            game_dir,
            reg,
            folder,
            age: 0.0,
            done: false,
        }
    }
}

/// Opens `dir` in the system's file browser.
#[cfg(not(target_os = "android"))]
fn open_folder(dir: &std::path::Path) {
    let opener = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Err(e) = std::process::Command::new(opener).arg(dir).spawn() {
        tracing::warn!("benchmark: opening {}: {e}", dir.display());
    }
}

impl Scene for ResultsScene {
    fn title(&self) -> String {
        "c2rs benchmark results".into()
    }

    fn update(&mut self, _gpu: &Gpu, dt: f32, input: &Input) {
        self.age += dt;
        #[cfg(not(target_os = "android"))]
        if let (true, Some(dir)) = (input.pressed(KeyCode::KeyO), &self.folder) {
            open_folder(dir);
        }
        if self.age < GRACE_S {
            return;
        }
        let key = [
            KeyCode::Enter,
            KeyCode::Escape,
            KeyCode::Space,
            KeyCode::NumpadEnter,
        ]
        .into_iter()
        .any(|k| input.pressed(k));
        match (self.buttons, input.cursor) {
            // With Share offered, only a button ends the screen (a stray
            // touch does not).
            (Some([share, done]), cursor) => {
                let inside = |r: Rect| {
                    cursor.is_some_and(|(x, y)| {
                        x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
                    })
                };
                if input.clicked && inside(share) {
                    super::share(&self.text);
                }
                if key || input.pad.any_held() || (input.clicked && inside(done)) {
                    self.done = true;
                }
            }
            (None, _) => {
                if key || input.clicked || input.pad.any_held() {
                    self.done = true;
                }
            }
        }
    }

    fn clear_color(&self) -> [f64; 3] {
        [0.04, 0.05, 0.04]
    }

    fn draw(&mut self, gpu: &Gpu, pass: &mut wgpu::RenderPass<'_>, screen: (u32, u32)) {
        // The biggest letters (whole multiples of 8) that fit the longest
        // line across and the lines down, with a footer.
        let rows = (self.lines.len() + 4) as f32;
        let wide = self
            .lines
            .iter()
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(40) as f32;
        let fit = (screen.1 as f32 / (rows * 1.5)).min(screen.0 as f32 / (wide + 4.0));
        let px = ((fit / 8.0).floor() * 8.0).clamp(8.0, 32.0);
        let gap = px * 1.5;
        let (x, mut y) = (px * 2.0, px * 1.5);
        let mut sprites = Vec::new();
        sprites.extend(self.hud.rect(
            x - px,
            y - px,
            screen.0 as f32 - 2.0 * (x - px),
            gap * (self.lines.len() + 3) as f32,
            BACKDROP,
        ));
        for l in &self.lines {
            sprites.extend(self.hud.label(x, y, px, [0.95, 0.9, 0.75, 1.0], l));
            y += gap;
        }
        y += gap;
        if super::can_share() {
            // Two big touch buttons under the text.
            let (w, h) = (px * 10.0, px * 3.0);
            let y = y + gap;
            let share = (x, y, w, h);
            let done = (x + w + px * 2.0, y, w, h);
            for (r, name) in [(share, "Share"), (done, "Done")] {
                sprites.extend(self.hud.rect(r.0, r.1, r.2, r.3, [0.25, 0.3, 0.22, 1.0]));
                let tw = self.hud.label_width(px, name);
                sprites.extend(self.hud.label(
                    r.0 + (r.2 - tw) / 2.0,
                    r.1 + (r.3 - px) / 2.0,
                    px,
                    [0.95, 0.9, 0.75, 1.0],
                    name,
                ));
            }
            self.buttons = Some([share, done]);
            self.hud.draw(gpu, pass, screen, &sprites);
            return;
        }
        let foot = if cfg!(target_os = "android") {
            "Tap to go back. The results are saved in the app's folder."
        } else if self.folder.is_some() {
            "Any key goes back.  O opens the folder."
        } else {
            "Any key goes back."
        };
        sprites.extend(self.hud.label(x, y, px, [0.7, 0.8, 0.7, 1.0], foot));
        self.hud.draw(gpu, pass, screen, &sprites);
    }

    fn handles_escape(&self) -> bool {
        true
    }

    fn next(&mut self) -> Option<MakeScene> {
        if !self.done {
            return None;
        }
        let (dir, reg) = (self.game_dir.clone(), self.reg);
        Some(Box::new(move |gpu| {
            Ok(Box::new(crate::menu::Menu::new(gpu, &dir, Some(reg))?) as Box<dyn Scene>)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_stops_before_the_settings() {
        let t = "title\nScore 1\n\nrow a\nrow b\n\nVideo settings measured:\n  View range: 1\n\nFull results and screenshots: here\n";
        assert_eq!(
            screen_lines(t),
            [
                "title",
                "Score 1",
                "",
                "row a",
                "row b",
                "",
                "Full results and screenshots: here"
            ]
        );
    }
}
