//! The DHC OS menus driven by controller, touch and keyboard, over a
//! made-up game. A real [`Menu`] is fed the way the app loops feed it (pad
//! buttons through `c2_pad` and the menus' pad keys, fingers as Android
//! reports them), so every test needs a GPU adapter; nothing is shown on a
//! screen.

use std::path::{Path, PathBuf};
use std::process::Command;

use c2_core::dhc::terminal::{Action, Screen as TScreen};
use c2_core::dhc::Tab;
use c2_pad::Button;
use winit::event::TouchPhase;

use super::*;
use crate::pad_cursor::PadCursor;
use crate::scene::Scene;

mod compact;
mod hunt;
mod pad;
mod touch;

/// Names the scratch folder in the child process of a test.
const CHILD: &str = "C2_TEST_MENU_SETTINGS";

/// The made-up game's animals (more than one screen of setup rows).
const ANIMALS: usize = 30;

/// 30 animals, 4 weapons and 3 areas.
fn game(root: &Path) -> PathBuf {
    let huntdat = root.join("game/HUNTDAT");
    std::fs::create_dir_all(huntdat.join("AREAS")).unwrap();
    let characters: String = (0..ANIMALS)
        .map(|i| {
            format!(
                "{{\n name = 'Animal {i:02}'\n ai = {}\n price = {}\n}}\n",
                10 + i,
                1 + i
            )
        })
        .collect();
    let weapons: String = ["Pistol", "Shotgun", "Rifle", "Crossbow"]
        .iter()
        .map(|n| format!("{{\n name = '{n}'\n price = 1\n}}\n"))
        .collect();
    let res = format!(
        "weapons {{\n{weapons}}}\ncharacters {{\n{characters}}}\n\
         prices {{\n area = 0\n area = 0\n area = 0\n}}\n"
    );
    std::fs::write(huntdat.join("_RES.TXT"), res).unwrap();
    // The first island lists all its animals but the last by name: a survey
    // longer than its panel, each line a link.
    let issued: String = (0..ANIMALS - 1)
        .map(|i| format!("animal Animal {i:02}\n"))
        .collect();
    std::fs::write(huntdat.join("_DHC.TXT"), format!("island area1\n{issued}")).unwrap();
    for area in ["AREA1.MAP", "AREA2.MAP", "AREA3.MAP"] {
        std::fs::write(huntdat.join("AREAS").join(area), []).unwrap();
    }
    root.join("game")
}

/// A menu and the input devices that drive it.
struct Rig {
    gpu: Gpu,
    target: crate::gpu::Target,
    m: Menu,
    cursor: PadCursor,
    pads: c2_pad::Pads,
    input: Input,
}

impl Rig {
    /// A menu over the made-up game, no hunter yet, the DHC OS look on.
    fn new(root: &Path) -> Rig {
        let (gpu, target) = Gpu::offscreen((800, 600)).unwrap();
        let game = game(root);
        let mut m = Menu::new(&gpu, &game, None).unwrap();
        m.pc = PcSettings {
            dhc_terminal: 1,
            dhc_beeps: 0,
            ..PcSettings::default()
        };
        m.offer_animals();
        Rig {
            cursor: PadCursor::new(&gpu),
            pads: c2_pad::Pads::new(),
            input: Input::default(),
            gpu,
            target,
            m,
        }
    }

    /// The settings opened over a hunt (`Menu::open_settings`) in the
    /// terminal's look (`terminal`) or the original board's, for a hunter
    /// whose save is not on disk.
    fn over_hunt(root: &Path, terminal: bool) -> Rig {
        let (gpu, target) = Gpu::offscreen((800, 600)).unwrap();
        let room = c2_core::profile::new_player("Alpha", 0, 100);
        let pc = PcSettings {
            dhc_terminal: i32::from(terminal),
            dhc_beeps: 0,
            ..PcSettings::default()
        };
        let m = Menu::open_settings(&gpu, &game(root), &room, pc).unwrap();
        let mut r = Rig {
            cursor: PadCursor::new(&gpu),
            pads: c2_pad::Pads::new(),
            input: Input::default(),
            gpu,
            target,
            m,
        };
        r.frame();
        r
    }

    /// Signs a new hunter in, on the terminal's main menu.
    fn signed_in(root: &Path) -> Rig {
        let mut r = Rig::new(root);
        r.hunter("Alpha");
        r.main_menu();
        r
    }

    fn hunter(&mut self, name: &str) {
        self.m.name = name.into();
        self.m.accept_waiver();
        // Past the boot log.
        if let Some(v) = &mut self.m.term {
            if v.term.screen == TScreen::Boot {
                v.term.act(Action::Skip);
            }
        }
    }

    /// The terminal's main menu, past the boot log.
    fn main_menu(&mut self) {
        self.m.enter_terminal();
        let t = &mut self.m.term.as_mut().unwrap().term;
        if t.screen == TScreen::Boot {
            t.act(Action::Skip);
        }
        if t.screen != TScreen::Main {
            t.act(Action::Back);
        }
        assert_eq!(t.screen, TScreen::Main);
        self.frame();
    }

    /// The options screen's tab `tab`.
    fn options(&mut self, tab: usize) {
        self.m.screen = Screen::Options;
        self.m.term_opt_tab = tab;
        self.frame();
    }

    /// The plain hunt setup's tab.
    fn setup(&mut self, tab: Tab) {
        self.main_menu();
        let t = &mut self.m.term.as_mut().unwrap().term;
        t.act(Action::Pick(0));
        t.act(Action::Tab(tab));
        self.frame();
    }

    /// The field manual's index.
    fn index(&mut self) {
        self.main_menu();
        let t = &mut self.m.term.as_mut().unwrap().term;
        let at = t
            .main_items()
            .iter()
            .position(|&i| i == c2_core::dhc::terminal::MainItem::Manual)
            .unwrap();
        t.act(Action::Pick(at));
        assert_eq!(t.screen, TScreen::Specimens);
        self.frame();
    }

    /// The Advanced DHC OS UI's stage `stage`.
    fn prep(&mut self, stage: c2_core::dhc::prep::Stage) {
        self.m.pc.dhc_advanced = 1;
        self.main_menu();
        let v = self.m.term.as_mut().unwrap();
        v.term.act(Action::Pick(0));
        v.prep.enter(&mut v.term);
        while v.prep.stage != stage {
            let from = v.prep.stage;
            v.prep
                .act(&mut v.term, c2_core::dhc::prep::PrepAction::Commit);
            assert_ne!(v.prep.stage, from, "stuck before {stage:?}");
        }
        for _ in 0..40 {
            self.frame();
        }
    }

    fn term(&self) -> &c2_core::dhc::terminal::Terminal {
        &self.m.term.as_ref().unwrap().term
    }

    /// One frame, in the app loops' order.
    fn frame(&mut self) {
        self.step(0.016);
    }

    fn step(&mut self, dt: f32) {
        self.input.pad = self.pads.poll().pc_layout();
        if self.input.pad.active() {
            self.input.touch_mode = false;
        }
        self.m.before_update(&mut self.input);
        self.cursor.apply(&mut self.input, (800, 600), dt);
        self.m.update(&self.gpu, dt, &self.input);
        self.input.end_frame();
        self.cursor.after_frame(&mut self.input);
    }

    /// A pad button pressed and let go.
    fn pad(&mut self, b: Button) {
        self.pads.button(b, true);
        self.frame();
        self.pads.button(b, false);
        self.frame();
    }

    fn pad_times(&mut self, b: Button, n: usize) {
        for _ in 0..n {
            self.pad(b);
        }
    }

    /// A keyboard key pressed and let go.
    fn key(&mut self, k: KeyCode) {
        self.input.key(k, true);
        self.frame();
        self.input.key(k, false);
        self.frame();
    }

    /// A finger as Android reports it: the touch, and the first finger as
    /// the mouse (`Input::touch_as_mouse`).
    fn finger(&mut self, id: u64, phase: TouchPhase, at: (f32, f32)) {
        self.input.touch(id, phase, at);
        if id != 1 {
            return;
        }
        self.input.cursor = Some(at);
        let down = matches!(phase, TouchPhase::Started | TouchPhase::Moved);
        self.input.mouse_down = down;
        self.input.dragging = down;
        self.input.clicked |= phase == TouchPhase::Started;
    }

    fn tap(&mut self, at: (f32, f32)) {
        self.finger(1, TouchPhase::Started, at);
        self.frame();
        self.finger(1, TouchPhase::Ended, at);
        self.frame();
    }

    /// A finger from `a` to `b` over several frames.
    fn drag(&mut self, a: (f32, f32), b: (f32, f32)) {
        const STEPS: usize = 10;
        self.finger(1, TouchPhase::Started, a);
        self.frame();
        for k in 1..=STEPS {
            let f = k as f32 / STEPS as f32;
            let at = (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
            self.finger(1, TouchPhase::Moved, at);
            self.frame();
        }
        self.finger(1, TouchPhase::Ended, b);
        self.frame();
    }

    /// The left mouse button pressed and let go at `at`.
    fn click(&mut self, at: (f32, f32)) {
        self.input.cursor = Some(at);
        self.input.clicked = true;
        self.input.mouse_down = true;
        self.frame();
        self.input.mouse_down = false;
        self.frame();
    }

    /// The text on screen, one string per line of glyphs (top to bottom,
    /// shadows left out). Words are told apart by the gap between them.
    fn text(&mut self) -> Vec<String> {
        let sprites = self.m.compose();
        let mut glyphs: Vec<(i32, f32, f32, char)> = sprites
            .iter()
            .filter(|s| s.color != SHADOW)
            .filter_map(|s| {
                let c = self.m.hud.glyph_char(s)?;
                let [w, h] = s.size?;
                Some((s.y.round() as i32, s.x, w.max(h / 8.0), c))
            })
            .collect();
        glyphs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut lines: Vec<(i32, f32, String)> = Vec::new();
        for (y, x, w, c) in glyphs {
            match lines.last_mut() {
                Some((ly, end, s)) if *ly == y => {
                    // A space advances four of the font's eight units.
                    if x - *end > 3.0 {
                        s.push(' ');
                    }
                    s.push(c);
                    *end = x + w;
                }
                _ => lines.push((y, x + w, c.to_string())),
            }
        }
        lines.into_iter().map(|(_, _, s)| s).collect()
    }

    fn shows(&mut self, part: &str) -> bool {
        self.text().iter().any(|l| l.contains(part))
    }

    /// Writes the screen as drawn to `NAME.png` in the folder
    /// `C2_MENU_SHOTS` names (nothing without it), for looking at layouts.
    fn snapshot(&mut self, name: &str) {
        let Some(dir) = std::env::var_os("C2_MENU_SHOTS") else {
            return;
        };
        let crate::gpu::Target::Offscreen { texture } = &self.target else {
            return;
        };
        let view = texture.create_view(&Default::default());
        let frame = crate::gpu::Frame::new(&self.gpu, (800, 600));
        crate::scene::render(&self.gpu, &mut self.m, &view, &frame);
        let rgba = self.gpu.read_rgba(texture).unwrap();
        let png = crate::png::encode_rgba(800, 600, &rgba);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(Path::new(&dir).join(format!("{name}.png")), png).unwrap();
    }

    /// Scrolls the tab shown until the options row `name` is on it (the
    /// board's game panel, or the terminal's compact tab).
    fn scroll_to(&mut self, name: &str) {
        for _ in 0..60 {
            let shown = self.m.option_rows().into_iter().any(|(o, _)| {
                matches!(o, Opt::PcToggle(n, _) | Opt::PcSlider(n, _)
                    | Opt::Toggle(n, _, _) | Opt::Slider(n, _) if n == name)
            });
            if shown {
                return;
            }
            self.m.game_scroll.first += 1;
            self.m.ui.opt_first += 1;
            self.frame();
        }
    }

    /// The options row named `name`, on the tab shown.
    fn option_row(&self, name: &str) -> Rect {
        self.m
            .option_rows()
            .into_iter()
            .find_map(|(o, r)| match o {
                Opt::Slider(n, _)
                | Opt::Toggle(n, _, _)
                | Opt::PcSlider(n, _)
                | Opt::PcToggle(n, _)
                    if n == name =>
                {
                    Some(r)
                }
                Opt::ClearTrophies if name == "clear" => Some(r),
                Opt::GetFromPc if name == "get from pc" => Some(r),
                Opt::Benchmark(crate::benchmark::Pass::Fast) if name == "benchmark fast" => Some(r),
                Opt::Benchmark(crate::benchmark::Pass::Full) if name == "benchmark full" => Some(r),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no row {name:?} shown"))
    }

    fn save(&self) -> &Save {
        self.m.me().unwrap()
    }
}

fn middle(r: Rect) -> (f32, f32) {
    (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0)
}

/// Runs `body` in a child process whose user data folder is a scratch one
/// (the data folder is process-wide).
fn in_child(test: &str, body: fn(&Path)) {
    if let Some(root) = std::env::var_os(CHILD) {
        body(Path::new(&root));
        std::fs::write(Path::new(&root).join("child-ran"), []).unwrap();
        return;
    }
    let (_, test) = test.split_once("::").unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/test-menu-settings")
        .join(format!("{}-{}", std::process::id(), test.replace(':', "_")));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "--include-ignored", "--nocapture", test])
        .env(CHILD, &root)
        .env("XDG_DATA_HOME", root.join("user"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("APPDATA", root.join("user"))
        .env("HOME", root.join("user"))
        .status()
        .unwrap();
    assert!(status.success(), "{test} failed");
    assert!(
        root.join("child-ran").exists(),
        "the child test did not run"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

/// A test over a [`Menu`], in a child process.
macro_rules! menu_test {
    ($(#[$doc:meta])* fn $name:ident($root:ident) $body:block) => {
        $(#[$doc])*
        #[test]
        #[ignore = "requires an available wgpu adapter"]
        fn $name() {
            fn body($root: &std::path::Path) $body
            super::in_child(concat!(module_path!(), "::", stringify!($name)), body);
        }
    };
}
pub(super) use menu_test;
