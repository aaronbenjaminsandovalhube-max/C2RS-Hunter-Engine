//! The DHC OS screens on a console (3DS, Wii U): each frame's input, and
//! finishing the hunt, saving it once and what follows. The platform writes
//! the files ([`Store`]), lays the screens out ([`Targets`]) and draws them.
//!
//! A frame is [`Console::frame`] with the input, the hunt's ticks, then
//! [`Console::after_ticks`]. While [`Console::blocks_hunt`] the controls are
//! not the hunt's, and a [`frozen`] hunt is not ticked.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use super::{Buttons, Command, Due, HuntScreens, RecapText, Targets, Touch};
use crate::game::{Ending, Hunt, HuntEnd, HuntRecord, HuntSummary, Outcome};
use c2_formats::sav::Save;

/// A console's writes. Errors are the line the screen shows.
pub trait Store {
    /// Writes the save of a hunt left alive (`survival`: of a survival).
    fn save_room(&mut self, room: &Save, survival: bool) -> Result<(), String>;
    /// Whether [`save_room`](Self::save_room) writes a survival's save, as
    /// its recap says.
    fn keeps_survival(&self) -> bool {
        true
    }
    /// Adds a finished hunt's lines to the record.
    fn add_record(&mut self, lines: &HuntRecord) -> Result<(), String>;
}

/// What the record calls the hunt's map, area and weapons.
#[derive(Debug, Clone, Default)]
pub struct Books {
    /// The map's file stem (`AREA1`).
    pub map: String,
    /// The area's name.
    pub area: String,
    /// The names of the hunt's weapons, by their index in the hunt.
    pub weapons: Vec<String>,
}

/// What the platform does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// A new hunt like this one, from the save.
    Restart,
    /// To the menu.
    Menu,
}

/// A frame's input.
#[derive(Debug, Clone, Default)]
pub struct Input {
    /// The frame's length.
    pub ms: u32,
    /// Some button or finger is down (sticks don't count).
    pub held: bool,
    pub buttons: Buttons,
    /// Where the finger is, in [`Targets`]' coordinates.
    pub touch: Option<(f32, f32)>,
    /// Asked during the death camera for the recap at once.
    pub skip: bool,
}

/// What follows once a finished hunt is saved.
#[derive(Debug)]
enum After {
    Recap(Box<HuntSummary>),
    Restart,
    Leave,
}

/// What a finished hunt still has to write.
#[derive(Debug, Default)]
pub struct Unsaved {
    /// The save of a hunt left alive, and whether it was a survival.
    pub room: Option<(Box<Save>, bool)>,
    pub record: Option<HuntRecord>,
}

/// One hunt's screens on a console: make a new one for each hunt.
#[derive(Debug)]
pub struct Console {
    books: Books,
    screens: HuntScreens,
    touch: Touch,
    unsaved: Unsaved,
    /// What a failed save holds back.
    after: Option<After>,
    /// The recap shown, in words.
    recap: Option<Box<RecapText>>,
    ending: Option<Ending>,
    dropped: bool,
    /// The controls stay the screens' until everything is up.
    release_wait: bool,
    over: bool,
}

/// Whether the hunt stands still: finished, with no death camera running.
pub fn frozen(hunt: &Hunt) -> bool {
    hunt.finished() && hunt.death.is_none()
}

impl Console {
    /// `rows`: the rows of a recap's list the platform's screen shows. A
    /// press still held from what started the hunt is not the hunt's.
    pub fn new(books: Books, rows: usize) -> Self {
        // A console always has a touch screen at hand, so the live menu
        // always offers Pause and its rows never move under a finger.
        let screens = HuntScreens {
            rows,
            touch: true,
            ..HuntScreens::default()
        };
        Console {
            books,
            screens,
            touch: Touch::default(),
            unsaved: Unsaved::default(),
            after: None,
            recap: None,
            ending: None,
            dropped: false,
            release_wait: true,
            over: false,
        }
    }

    /// The same for the next hunt like this one.
    pub fn next_hunt(&mut self) {
        *self = Console::new(core::mem::take(&mut self.books), self.screens.rows);
    }

    pub fn screens(&self) -> &HuntScreens {
        &self.screens
    }

    /// The open recap's words.
    pub fn recap(&self) -> Option<&RecapText> {
        self.recap.as_deref()
    }

    /// Whether the controls are not the hunt's: a screen is open, or a press
    /// that answered one is still down.
    pub fn blocks_hunt(&self) -> bool {
        self.release_wait || self.screens.dialog().is_some()
    }

    /// How the finished hunt ended.
    pub fn ending(&self) -> Option<Ending> {
        self.ending
    }

    /// Whether the player threw the unsaved hunt away.
    pub fn dropped(&self) -> bool {
        self.dropped
    }

    /// Before the ticks: the open screen takes the input.
    pub fn frame(
        &mut self,
        hunt: &mut Hunt,
        store: &mut dyn Store,
        input: &Input,
        targets: &Targets,
    ) -> Option<Step> {
        if self.over {
            return None;
        }
        let Some(page) = self.screens.dialog().map(|d| d.page()) else {
            self.touch.reset();
            self.touch.frame(input.touch, targets, false);
            self.release_wait &= input.held;
            if input.skip && hunt.death.is_some() && !hunt.finished() {
                hunt.exit_prompt = true;
            }
            return None;
        };
        let kind = core::mem::discriminant(page);
        let mut navs = input.buttons.navs(page);
        if input.buttons.pause && super::field(page) {
            hunt.toggle_pause();
        }
        self.release_wait = true;
        self.screens.step(input.ms, input.held);
        let armed = self.screens.dialog().is_some_and(|d| d.armed());
        navs.extend(self.touch.frame(input.touch, targets, armed));
        for nav in navs {
            if let Some(command) = self.screens.input(nav, hunt) {
                self.touch.reset();
                return self.command(command, hunt, store);
            }
            // The next screen starts with the next frame's input.
            let now = self.screens.dialog();
            if now.map(|d| core::mem::discriminant(d.page())) != Some(kind) {
                self.touch.reset();
                break;
            }
        }
        None
    }

    /// After the ticks: the screens follow the hunt, which is finished and
    /// saved before its recap shows.
    pub fn after_ticks(&mut self, hunt: &mut Hunt, store: &mut dyn Store) -> Option<Step> {
        if self.over {
            return None;
        }
        let due = self.screens.watch(hunt)?;
        let summary = self.finish(hunt)?;
        let after = match due {
            Due::Recap => After::Recap(Box::new(summary)),
            Due::Leave => After::Leave,
        };
        self.conclude(after, store)
    }

    /// One more try at anything that could not be written, as the app closes.
    pub fn retry(&mut self, store: &mut dyn Store) {
        // Nothing is left to tell: the app is closing.
        let _ = self.save(store);
    }

    /// What could not be written, for the platform to keep as the screens
    /// close (none: all of it is written, or the player gave it up).
    pub fn take_unsaved(&mut self) -> Option<Unsaved> {
        let unsaved = core::mem::take(&mut self.unsaved);
        (unsaved.room.is_some() || unsaved.record.is_some()).then_some(unsaved)
    }

    /// Finishes the hunt, if it isn't finished, and queues what it keeps:
    /// the record's lines and, left alive, the save.
    fn finish(&mut self, hunt: &mut Hunt) -> Option<HuntSummary> {
        let completed = hunt.outcome() == Some(Outcome::Exited);
        let survival = hunt.survival.is_some();
        let weapons = &self.books.weapons;
        let weapon = |i: usize| weapons.get(i).cloned().unwrap_or_default();
        let done = hunt.finish(&HuntEnd {
            completed,
            map: &self.books.map,
            area: &self.books.area,
            weapon: &weapon,
            best_score: 0,
        })?;
        // A mission whose trophies are off keeps the room as it was.
        if completed && hunt.saves_room() {
            self.unsaved.room = Some((Box::new(hunt.room.clone()), survival));
        }
        self.unsaved.record = done.record;
        self.ending = Some(done.summary.ending);
        Some(done.summary)
    }

    /// Writes what is queued: the save first, then the record. What fails
    /// stays queued, and nothing written is written again.
    fn save(&mut self, store: &mut dyn Store) -> Result<(), String> {
        if let Some((room, survival)) = &self.unsaved.room {
            store.save_room(room, *survival)?;
            self.unsaved.room = None;
        }
        if let Some(lines) = &self.unsaved.record {
            store.add_record(lines)?;
            self.unsaved.record = None;
        }
        Ok(())
    }

    fn command(
        &mut self,
        command: Command,
        hunt: &mut Hunt,
        store: &mut dyn Store,
    ) -> Option<Step> {
        match command {
            Command::Restart => {
                self.finish(hunt);
                self.conclude(After::Restart, store)
            }
            Command::Exit => Some(self.end(Step::Menu)),
            // A console offers no settings screen (`HuntScreens::settings`).
            Command::Settings => None,
            Command::SaveAgain => {
                let after = self.after.take()?;
                self.conclude(after, store)
            }
            Command::DropSave => {
                let after = self.after.take()?;
                self.unsaved = Unsaved::default();
                self.dropped = true;
                Some(self.end(match after {
                    After::Restart => Step::Restart,
                    _ => Step::Menu,
                }))
            }
        }
    }

    /// Saves, then goes on to `after`; a failed save is shown and holds it
    /// back, so nothing leaves the screen unsaved without being asked.
    fn conclude(&mut self, after: After, store: &mut dyn Store) -> Option<Step> {
        if let Err(reason) = self.save(store) {
            let restarts = matches!(after, After::Restart);
            self.after = Some(after);
            self.recap = None;
            self.screens.save_failed(reason, restarts);
            return None;
        }
        match after {
            After::Recap(summary) => {
                let words = summary.recap_keeping(store.keeps_survival());
                self.recap = Some(Box::new(words));
                self.screens.show_recap(*summary, false);
                None
            }
            After::Restart => Some(self.end(Step::Restart)),
            After::Leave => Some(self.end(Step::Menu)),
        }
    }

    fn end(&mut self, step: Step) -> Step {
        self.over = true;
        step
    }
}
