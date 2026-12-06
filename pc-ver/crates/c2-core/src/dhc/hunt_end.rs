//! The DHC OS screens over a hunt: the field menu (its pause), the
//! questions it asks, the recap at a hunt's end and a save that failed.
//! This is their shared state, the same on every platform. A platform calls
//! [`HuntScreens::watch`] after its ticks, finishes and saves the hunt when
//! asked ([`Due`]), draws the open [`Dialog`] (`menu`, `recap`) and turns
//! its input into [`Nav`]s; what is left for it to do comes back as a
//! [`Command`]. No rendering, no I/O.
//!
//! The original screens are not these: with DHC OS off a platform keeps its
//! prompts and the hunt's own timing (`Hunt::outcome`). The consoles drive
//! all of this through [`console::Console`].

use alloc::boxed::Box;
use alloc::string::String;

use crate::game::{Hunt, HuntSummary};

pub mod console;
mod menu;
mod recap;
mod touch;

pub use menu::{countdown, Button, Countdown, Text};
pub use recap::{RecapRow, RecapText};
pub use touch::{field, Buttons, Targets, Touch};

/// A dialog takes no answer for this long after it opens.
pub const ARM_MS: u32 = 600;
/// The blinking line's bright and dim phases (one blink a second).
pub const BLINK_MS: u32 = 500;
/// The line at the bottom of a death's recap.
pub const VITALS_OFFLINE: &str = "connection failed, vitals offline";

/// A question asked before something is thrown away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    Restart,
    Forfeit,
}

/// What a dialog shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Page {
    /// The field menu. The hunt runs under it unless paused.
    Menu,
    Confirm(Question),
    /// The hunt is over and saved. `exit_game`: there is no menu to go to.
    Recap {
        summary: Box<HuntSummary>,
        exit_game: bool,
    },
    /// The hunt could not be saved. `restarts`: a new hunt was asked for.
    SaveFailed {
        reason: String,
        restarts: bool,
    },
    /// Whether to throw away the unsaved hunt.
    ConfirmDrop {
        reason: String,
        restarts: bool,
    },
}

/// A dialog's buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Resume,
    Pause,
    Leave,
    Forfeit,
    Restart,
    KeepHunting,
    ConfirmRestart,
    ConfirmForfeit,
    Retry,
    TryAgain,
    Exit,
    SaveAgain,
    DropSave,
    KeepTrying,
    ConfirmDrop,
    /// The platform's settings screen ([`HuntScreens::settings`]).
    Settings,
}

/// A platform's input, as the dialogs take it. Moving the focus and
/// scrolling work at once; the rest only once the dialog is armed
/// ([`Dialog::armed`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    Next,
    Previous,
    /// The pointer is over this button.
    Focus(Choice),
    /// Rows of the recap's list.
    Scroll(i32),
    /// The focused button.
    Activate,
    /// A tap or click released on a button.
    Press(Choice),
    /// Close or go back.
    Back,
    /// The leave key (the field menu).
    Leave,
    /// The retry key: restart, retry or try again.
    Again,
}

/// What the platform does for an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Finish and save the hunt if it isn't finished, then start a new one.
    Restart,
    /// To the menu (or out of the game).
    Exit,
    /// Write what could not be written.
    SaveAgain,
    /// Give up on the unsaved hunt and go on.
    DropSave,
    /// Open the platform's settings over the menu, which stays.
    Settings,
}

/// The hunt is to be finished and saved now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    /// Then show its recap.
    Recap,
    /// Then leave: an observer's hunt and the trophy room have none.
    Leave,
}

/// An open dialog.
#[derive(Debug, Clone, PartialEq)]
pub struct Dialog {
    page: Page,
    focus: Option<Choice>,
    age_ms: u32,
    /// Every button and finger has been up since it opened.
    released: bool,
    scroll: usize,
}

impl Dialog {
    fn new(page: Page) -> Self {
        Dialog {
            page,
            focus: None,
            age_ms: 0,
            released: false,
            scroll: 0,
        }
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    /// Whether it takes answers: open for [`ARM_MS`], and nothing still held
    /// from before.
    pub fn armed(&self) -> bool {
        self.released && self.age_ms >= ARM_MS
    }

    /// The blinking line's phase: bright, else dim (never hidden).
    pub fn blink_bright(&self) -> bool {
        (self.age_ms / BLINK_MS).is_multiple_of(2)
    }

    /// The focused one of `buttons` (the first, the safe one, until moved).
    pub fn focused(&self, buttons: &[Button]) -> usize {
        buttons
            .iter()
            .position(|b| Some(b.choice) == self.focus)
            .unwrap_or(0)
    }

    /// The first row of the recap's list shown, `visible` rows fitting.
    pub fn first_row(&self, visible: usize) -> usize {
        match &self.page {
            Page::Recap { summary, .. } => {
                self.scroll.min(summary.kills.len().saturating_sub(visible))
            }
            _ => 0,
        }
    }
}

/// The DHC OS screens of one hunt: make a new one for each hunt.
#[derive(Debug, Clone, Default)]
pub struct HuntScreens {
    dialog: Option<Dialog>,
    death_seen: bool,
    /// The last input was a touch: the live menu offers Pause.
    pub touch: bool,
    /// The recap's list rows that fit on the platform's screen.
    pub rows: usize,
    /// The platform has a settings screen: the field menu offers SETTINGS
    /// (and asks for [`Command::Settings`]). Off by default.
    pub settings: bool,
}

/// Whether the field menu belongs over the hunt: asked for (the exit prompt
/// or the pause) while the hunter lives and the hunt goes on.
fn menu_open(hunt: &Hunt) -> bool {
    hunt.death.is_none() && hunt.outcome().is_none() && (hunt.paused || hunt.exit_prompt)
}

impl HuntScreens {
    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    /// `ms` pass; `held`: some button, key or finger is down.
    pub fn step(&mut self, ms: u32, held: bool) {
        if let Some(d) = &mut self.dialog {
            d.age_ms = d.age_ms.saturating_add(ms);
            d.released |= !held;
        }
    }

    /// Follows the hunt after its ticks: opens and closes the field menu,
    /// and says when the hunt is to be finished. A death closes the menu and
    /// runs as any other until its prompt is due (or asked for); the recap
    /// then stays until answered, whatever `Hunt::outcome` says.
    pub fn watch(&mut self, hunt: &mut Hunt) -> Option<Due> {
        // A finished hunt's dialog is the platform's to change.
        if hunt.finished() {
            return None;
        }
        if hunt.death.is_some() && !self.death_seen {
            self.death_seen = true;
            hunt.resume();
            self.dialog = None;
        }
        let recap = !hunt.opts.observer && !hunt.opts.trophy;
        let due = match hunt.outcome() {
            Some(_) if recap => Some(Due::Recap),
            Some(_) => Some(Due::Leave),
            None => (recap && hunt.death.is_some() && hunt.show_exit()).then_some(Due::Recap),
        };
        if due.is_some() || !menu_open(hunt) {
            self.dialog = None;
        } else if self.dialog.is_none() {
            self.dialog = Some(Dialog::new(Page::Menu));
        }
        due
    }

    /// Shows the finished hunt's recap.
    pub fn show_recap(&mut self, summary: HuntSummary, exit_game: bool) {
        self.dialog = Some(Dialog::new(Page::Recap {
            summary: Box::new(summary),
            exit_game,
        }));
    }

    /// Shows that the hunt could not be saved.
    pub fn save_failed(&mut self, reason: String, restarts: bool) {
        self.dialog = Some(Dialog::new(Page::SaveFailed { reason, restarts }));
    }

    /// Closes the dialog.
    pub fn close(&mut self) {
        self.dialog = None;
    }

    /// Takes one input for the open dialog.
    pub fn input(&mut self, nav: Nav, hunt: &mut Hunt) -> Option<Command> {
        let buttons = self.buttons(hunt);
        let rows = self.rows;
        let d = self.dialog.as_mut()?;
        let n = buttons.len();
        if n == 0 {
            return None;
        }
        let at = d.focused(&buttons);
        let list = matches!(d.page, Page::Recap { .. });
        let scroll = |d: &mut Dialog, by: i32| {
            let from = d.first_row(rows) as i32;
            d.scroll = (from + by).max(0) as usize;
            d.scroll = d.first_row(rows);
        };
        let choice = match nav {
            // Up and down scroll a recap's list; left and right pick there.
            Nav::Up | Nav::Down if list => {
                scroll(d, if nav == Nav::Up { -1 } else { 1 });
                return None;
            }
            Nav::Scroll(by) => {
                scroll(d, by);
                return None;
            }
            Nav::Up | Nav::Left | Nav::Previous => {
                d.focus = Some(buttons[(at + n - 1) % n].choice);
                return None;
            }
            Nav::Down | Nav::Right | Nav::Next => {
                d.focus = Some(buttons[(at + 1) % n].choice);
                return None;
            }
            Nav::Focus(c) => {
                if buttons.iter().any(|b| b.choice == c) {
                    d.focus = Some(c);
                }
                return None;
            }
            Nav::Activate => Some(buttons[at].choice),
            Nav::Press(c) => Some(c),
            Nav::Back => Some(match d.page {
                Page::Menu => Choice::Resume,
                Page::Confirm(_) => Choice::KeepHunting,
                Page::Recap { .. } => Choice::Exit,
                Page::SaveFailed { .. } => Choice::DropSave,
                Page::ConfirmDrop { .. } => Choice::KeepTrying,
            }),
            Nav::Leave => buttons
                .iter()
                .map(|b| b.choice)
                .find(|c| matches!(c, Choice::Leave | Choice::Forfeit)),
            Nav::Again => buttons
                .iter()
                .map(|b| b.choice)
                .find(|c| matches!(c, Choice::Restart | Choice::Retry | Choice::TryAgain)),
        }?;
        if !d.armed() || !buttons.iter().any(|b| b.choice == choice) {
            return None;
        }
        self.answer(choice, hunt)
    }

    fn answer(&mut self, choice: Choice, hunt: &mut Hunt) -> Option<Command> {
        let page = self.dialog.as_ref()?.page.clone();
        let mut open = |page| self.dialog = Some(Dialog::new(page));
        match choice {
            Choice::Resume => {
                hunt.resume();
                self.dialog = None;
            }
            // The menu stays, now paused.
            Choice::Pause => hunt.toggle_pause(),
            Choice::Leave | Choice::ConfirmForfeit => {
                hunt.leave_now();
                self.dialog = None;
            }
            Choice::Restart => open(Page::Confirm(Question::Restart)),
            Choice::Forfeit => open(Page::Confirm(Question::Forfeit)),
            Choice::KeepHunting => open(Page::Menu),
            Choice::ConfirmRestart | Choice::Retry | Choice::TryAgain => {
                return Some(Command::Restart);
            }
            Choice::Exit => return Some(Command::Exit),
            Choice::SaveAgain => return Some(Command::SaveAgain),
            Choice::DropSave => {
                if let Page::SaveFailed { reason, restarts } = page {
                    open(Page::ConfirmDrop { reason, restarts });
                }
            }
            Choice::KeepTrying => {
                if let Page::ConfirmDrop { reason, restarts } = page {
                    open(Page::SaveFailed { reason, restarts });
                }
            }
            Choice::ConfirmDrop => return Some(Command::DropSave),
            Choice::Settings => return Some(Command::Settings),
        }
        None
    }
}
