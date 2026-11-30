//! Why an animal within view was not drawn, in `draw.txt` beside the pack.
//! The app draws nothing for such an animal, and it can still attack. Each
//! animal and reason is written once a hunt.

use std::collections::HashSet;
use std::io::Write;

/// What kept an animal off the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Skip {
    NoModel,
    NoTexture,
    NoPose,
    /// No linear memory for its vertex buffer.
    NoMemory,
}

/// What the log says about the animal.
pub struct Skipped<'a> {
    /// Its slot in the herd, and its species.
    pub index: usize,
    pub ctype: usize,
    pub name: &'a str,
    pub health: i32,
    pub metres: f32,
}

#[derive(Default)]
pub struct DrawLog {
    seen: HashSet<(usize, usize, Skip)>,
}

impl DrawLog {
    pub fn skipped(&mut self, c: Skipped<'_>, why: Skip) {
        if !self.seen.insert((c.index, c.ctype, why)) {
            return;
        }
        let free = unsafe { ctru_sys::linearSpaceFree() } / 1024;
        let path = format!("{}/draw.txt", crate::dir());
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(
                f,
                "not drawn ({why:?}): {} #{} species {}, health {}, {:.0} m, linear free {free}K",
                c.name, c.index, c.ctype, c.health, c.metres
            );
        }
    }
}
