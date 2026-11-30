//! What the terminal's screens remember between frames about focus and the
//! popups over them. None of it is saved.

use super::gesture::Gesture;
use super::keyboard::Keyboard;
use super::pointer::Page;
use super::*;

#[derive(Default)]
pub(in crate::menu) struct UiState {
    /// The compact sizes are in use (`metrics.rs`).
    pub compact: bool,
    /// The compact options' and the hunter list's first row shown.
    pub opt_first: usize,
    pub records_first: usize,
    /// The pointer moved this frame.
    pub moved: bool,
    /// Taps and drags.
    pub gesture: Gesture<Page>,
    /// The last input was a finger (hints say what a finger does).
    pub finger: bool,
    /// The options tab's focused row.
    pub opt_focus: usize,
    /// The trophies confirmation, open: its focused answer (true: remove).
    pub clear_confirm: Option<bool>,
    /// A prompt screen's focus, once moved from its first answer.
    pub prompt: Option<(Screen, bool)>,
    /// The tranquilizer question's focused answer (0 Half, 1 Full).
    pub tranq_focus: usize,
    /// The pad's focus is on the hunter list's NEW HUNTER entry.
    pub login_new: bool,
    /// The Field Guide's row of filters, focused: the entry's index.
    pub bar: Option<usize>,
    /// The options were operated in the terminal's look (they are saved if
    /// the app is suspended there).
    pub options_open: bool,
    /// The on-screen keyboard, open.
    pub keyboard: Option<Keyboard>,
}
