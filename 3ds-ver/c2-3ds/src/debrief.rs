//! The DHC OS screens over a hunt (the setting on): the field menu, the
//! evacuation countdown and the end-of-hunt recaps. The state, the words and
//! the saving are shared (`c2_core::dhc::hunt_end::console`); here the 3DS's
//! buttons and touch screen feed them and `scene` lays them out. With the
//! setting off none of this runs.

use c2_core::area::TimeOfDay;
use c2_core::dhc::hunt_end::console::{Console, Input, Step};
use c2_core::dhc::hunt_end::{countdown, Targets};
use c2_core::game::Ending;
use c2_vfs::Vfs;
use ctru::prelude::KeyPad;

use crate::hunt::Game;
use crate::save::Card;

pub mod scene;

/// A frame's input from the 3DS.
pub struct Frame {
    pub held: KeyPad,
    pub down: KeyPad,
    /// The Circle Pad, as the console gives it.
    pub circle: (i16, i16),
    /// Where the finger is on the bottom screen.
    pub touch: Option<(f32, f32)>,
    /// A tap on the bottom screen ended this frame.
    pub tapped: bool,
    pub dt: f32,
}

/// One hunt's screens.
pub struct Debrief {
    console: Console,
    stick: scene::Stick,
}

impl Debrief {
    pub fn new(vfs: &Vfs, game: &Game) -> Self {
        Debrief {
            console: Console::new(game.books(vfs), scene::ROWS),
            stick: scene::Stick::default(),
        }
    }

    pub fn blocks_hunt(&self) -> bool {
        self.console.blocks_hunt()
    }

    /// Before the ticks: the open screen takes the input.
    pub fn frame(&mut self, game: &mut Game, f: &Frame) -> Option<Step> {
        let down = |k| f.down.contains(k);
        let mut keys = scene::Keys {
            a: down(KeyPad::A),
            b: down(KeyPad::B),
            y: down(KeyPad::Y),
            l: down(KeyPad::L),
            r: down(KeyPad::R),
            start: down(KeyPad::START),
            select: down(KeyPad::SELECT),
            up: down(KeyPad::DPAD_UP),
            down: down(KeyPad::DPAD_DOWN),
            left: down(KeyPad::DPAD_LEFT),
            right: down(KeyPad::DPAD_RIGHT),
        };
        let stick = |v: i16| (f32::from(v) / 150.0).clamp(-1.0, 1.0);
        self.stick
            .press(stick(f.circle.0), stick(f.circle.1), &mut keys);
        let buttons = KeyPad::A
            | KeyPad::B
            | KeyPad::X
            | KeyPad::Y
            | KeyPad::L
            | KeyPad::R
            | KeyPad::ZL
            | KeyPad::ZR
            | KeyPad::START
            | KeyPad::SELECT
            | KeyPad::DPAD_UP
            | KeyPad::DPAD_DOWN
            | KeyPad::DPAD_LEFT
            | KeyPad::DPAD_RIGHT;
        let input = Input {
            ms: (f.dt.min(0.1) * 1000.0) as u32,
            held: f.held.intersects(buttons) || f.touch.is_some(),
            buttons: scene::buttons(keys, f.held.contains(KeyPad::L)),
            touch: f.touch,
            skip: keys.a || f.tapped,
        };
        let targets = self.targets(game);
        self.console
            .frame(&mut game.hunt, &mut Card, &input, &targets)
    }

    /// After the ticks: the screens follow the hunt.
    pub fn after_ticks(&mut self, game: &mut Game) -> Option<Step> {
        self.console.after_ticks(&mut game.hunt, &mut Card)
    }

    fn targets(&self, game: &Game) -> Targets {
        let screens = self.console.screens();
        screens.dialog().map_or_else(Targets::default, |d| {
            scene::targets(d.page(), &screens.buttons(&game.hunt))
        })
    }

    /// The open screen's drawing (`None`: no screen is open).
    pub fn scene(&self, game: &Game) -> Option<scene::Scene> {
        let screens = self.console.screens();
        let d = screens.dialog()?;
        let buttons = screens.buttons(&game.hunt);
        let time = match game.setup.time {
            TimeOfDay::Dusk => "DAWN",
            TimeOfDay::Day => "DAY",
            TimeOfDay::Night => "NIGHT",
        };
        Some(scene::scene(&scene::View {
            page: d.page(),
            focus: d.focused(&buttons),
            buttons: &buttons,
            text: screens.text(&game.hunt),
            recap: self.console.recap(),
            first: d.first_row(scene::ROWS),
            bright: d.blink_bright(),
            time,
        }))
    }

    /// The countdown to leaving, while no screen is open.
    pub fn banner(&self, game: &Game) -> Option<Vec<scene::Item>> {
        if self.console.screens().dialog().is_some() {
            return None;
        }
        countdown(&game.hunt).map(|c| scene::banner(&c))
    }

    /// The line for the menu after the hunt.
    pub fn note(&self, game: &Game) -> String {
        if self.console.dropped() {
            return "The hunt was not saved.".into();
        }
        match self.console.ending() {
            Some(Ending::Escaped) => format!("Saved. Score {}", game.hunt.room.score),
            Some(Ending::Died) if game.hunt.survival.is_some() => {
                format!("Survived to wave {}", game.hunt.wave())
            }
            Some(Ending::Died) => "You died. Nothing was saved.".into(),
            Some(Ending::Forfeited) => "Hunt forfeited. Nothing was saved.".into(),
            Some(Ending::Abandoned) | None => String::new(),
        }
    }
}

impl Drop for Debrief {
    /// One more try at anything that could not be written, however the hunt
    /// is closed; what still can't be is kept for the app's close (`save`).
    fn drop(&mut self) {
        self.console.retry(&mut Card);
        if let Some(unsaved) = self.console.take_unsaved() {
            crate::save::keep(unsaved);
        }
    }
}
