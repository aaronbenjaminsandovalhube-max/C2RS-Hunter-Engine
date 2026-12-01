//! The end of a hunt with DHC OS off: what the leave prompt's buttons do
//! and what ends the hunt. Nothing here touches the console, so `c2-cook`
//! builds it on the host and tests it.

use c2_core::game::{Hunt, Outcome};

/// A and B at the leave prompt. They answer only a prompt that was asked
/// for (START), so the prompt a death raises by itself takes neither.
pub fn answer(hunt: &mut Hunt, confirm: bool, cancel: bool) {
    if hunt.exit_prompt {
        if confirm {
            hunt.confirm_exit();
        }
        if cancel {
            hunt.exit_prompt = false;
        }
    }
}

/// Why a hunt is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// Y or X at the prompt: the same hunt again, this one unsaved.
    Restart,
    /// Left alive: saved, back to the menu.
    Left,
    /// A survival's death (or its end after confirming while dead).
    Survival,
    /// Died: nothing saved, back to the menu.
    Died,
}

/// Whether this frame ends the hunt (`restart`: Y or X pressed).
pub fn end(hunt: &Hunt, restart: bool) -> Option<End> {
    if restart && hunt.show_exit() && !hunt.opts.trophy {
        return Some(End::Restart);
    }
    Some(match hunt.outcome()? {
        Outcome::Exited => End::Left,
        Outcome::Died if hunt.survival.is_some() => End::Survival,
        Outcome::Died => End::Died,
    })
}
