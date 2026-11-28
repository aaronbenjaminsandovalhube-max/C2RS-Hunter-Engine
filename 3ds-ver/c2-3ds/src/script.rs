//! The test script (`autotest.txt`): its format, read strictly, and what
//! each frame carries out. Nothing here touches the console, so `c2-cook`
//! builds it on the host and tests it.
//!
//! Script lines, each taking effect after the previous one's frames:
//! ```text
//! wait 120            # do nothing for 120 frames
//! hold up+r 60        # hold keys: a b x y l r zl zr start select
//!                     #   up down left right (D-Pad), press = first frame only
//! press a             # one frame
//! shot NAME           # save shots/NAME.tga (letters, digits, - and _)
//! cam X Z ALPHA BETA  # put the hunter there (world units, radians), paused
//! tap X Y             # tap the bottom screen at pixel (X, Y)
//! animals 60 [CELLS]  # in a hunt: 60 animals, or 60 within CELLS of you
//! prof NAME           # in a hunt: frame times since the last command
//! bench [20,40,60] [S] # in a hunt: the herd alone, S seconds per count
//! quit
//! ```
//! `animals`, `prof` and `bench` write to `bench.txt` (`bench.rs`).
//!
//! `#` starts a comment. Anything else that is not one of these lines (an
//! unknown command or key, a missing, extra or unreadable argument) refuses
//! the whole script: a run that skipped it would look as if it had passed.

/// A button a script can name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    A,
    B,
    X,
    Y,
    L,
    R,
    Zl,
    Zr,
    Start,
    Select,
    Up,
    Down,
    Left,
    Right,
}

const BUTTONS: [(&str, Button); 14] = [
    ("a", Button::A),
    ("b", Button::B),
    ("x", Button::X),
    ("y", Button::Y),
    ("l", Button::L),
    ("r", Button::R),
    ("zl", Button::Zl),
    ("zr", Button::Zr),
    ("start", Button::Start),
    ("select", Button::Select),
    ("up", Button::Up),
    ("down", Button::Down),
    ("left", Button::Left),
    ("right", Button::Right),
];

/// A measurement command ([`Script::bench`]) or a `bench::Sequence` step.
#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Animals(usize, Option<f32>),
    Prof(String),
    Herd(Vec<usize>, u32),
    /// Only starts the frame figures over.
    Reset,
    Done,
}

#[derive(Debug, PartialEq)]
enum Step {
    Wait,
    Hold(Vec<Button>),
    Press(Vec<Button>),
    Shot(String),
    /// Put the hunter at world (x, z) looking (alpha, beta) and pause.
    Cam([f32; 4]),
    Tap(f32, f32),
    Bench(Cmd),
    Quit,
}

/// Why a script was refused.
#[derive(Debug, PartialEq)]
pub struct Error {
    /// 1-based; 0 for the script as a whole.
    pub line: usize,
    pub message: String,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self.line {
            0 => write!(f, "{}", self.message),
            n => write!(f, "line {n}: {}", self.message),
        }
    }
}

#[derive(Debug)]
pub struct Script {
    /// Each step with the frame it starts on and how many it lasts.
    steps: Vec<(u32, u32, Step)>,
}

fn frames(s: &str) -> Result<u32, String> {
    match s.parse() {
        Ok(n) if n > 0 => Ok(n),
        _ => Err(format!("'{s}' is not a number of frames (1 or more)")),
    }
}

fn keys(s: &str) -> Result<Vec<Button>, String> {
    s.split('+')
        .map(|n| {
            BUTTONS
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(n))
                .map(|&(_, b)| b)
                .ok_or_else(|| format!("unknown key '{n}'"))
        })
        .collect()
}

fn number(s: &str) -> Result<f32, String> {
    match s.parse::<f32>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(format!("'{s}' is not a number")),
    }
}

fn count(s: &str) -> Result<usize, String> {
    s.parse()
        .map_err(|_| format!("'{s}' is not a number of animals"))
}

/// A file or bench line name: nothing that could leave the app's folder.
fn name(s: &str) -> Result<String, String> {
    s.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        .then(|| s.to_string())
        .ok_or_else(|| format!("'{s}': a name has letters, digits, - and _ only"))
}

/// A pixel of the 320x240 bottom screen.
fn pixel(s: &str, size: f32) -> Result<f32, String> {
    let v = number(s)?;
    (0.0..size)
        .contains(&v)
        .then_some(v)
        .ok_or_else(|| format!("'{s}' is off the bottom screen"))
}

/// One command's step and the frames it takes.
fn step(cmd: &str, args: &[&str]) -> Result<(Step, u32), String> {
    Ok(match (cmd, args) {
        ("wait", [n]) => (Step::Wait, frames(n)?),
        ("hold", [k, n]) => (Step::Hold(keys(k)?), frames(n)?),
        ("press", [k]) => (Step::Press(keys(k)?), 2),
        ("shot", [n]) => (Step::Shot(name(n)?), 1),
        ("cam", [x, z, a, b]) => (
            Step::Cam([number(x)?, number(z)?, number(a)?, number(b)?]),
            1,
        ),
        ("tap", [x, y]) => (Step::Tap(pixel(x, 320.0)?, pixel(y, 240.0)?), 2),
        ("animals", [n]) => (Step::Bench(Cmd::Animals(count(n)?, None)), 1),
        ("animals", [n, cells]) => {
            let near = number(cells)?;
            if near <= 0.0 {
                return Err(format!("'{cells}' is not a distance in cells"));
            }
            (Step::Bench(Cmd::Animals(count(n)?, Some(near))), 1)
        }
        ("prof", [n]) => (Step::Bench(Cmd::Prof(name(n)?)), 1),
        ("bench", [] | [_] | [_, _]) => {
            let counts = args
                .first()
                .unwrap_or(&"20,40,60")
                .split(',')
                .map(count)
                .collect::<Result<_, _>>()?;
            let secs = match args.get(1) {
                Some(s) => s
                    .parse()
                    .ok()
                    .filter(|&n| n > 0)
                    .ok_or_else(|| format!("'{s}' is not a number of seconds"))?,
                None => 60,
            };
            (Step::Bench(Cmd::Herd(counts, secs)), 1)
        }
        ("quit", []) => (Step::Quit, 1),
        (
            "wait" | "hold" | "press" | "shot" | "cam" | "tap" | "animals" | "prof" | "bench"
            | "quit",
            _,
        ) => return Err(format!("'{cmd}': wrong number of arguments")),
        _ => return Err(format!("unknown command '{cmd}'")),
    })
}

impl Script {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let mut steps = Vec::new();
        let mut at = 0u32;
        for (i, line) in text.lines().enumerate() {
            let fail = |message| Error {
                line: i + 1,
                message,
            };
            let line = line.split('#').next().unwrap_or("");
            let mut words = line.split_whitespace();
            let Some(cmd) = words.next() else {
                continue;
            };
            let args: Vec<&str> = words.collect();
            let (s, len) = step(cmd, &args).map_err(fail)?;
            steps.push((at, len, s));
            at = at
                .checked_add(len)
                .ok_or_else(|| fail("the script is too long".to_string()))?;
        }
        if steps.is_empty() {
            return Err(Error {
                line: 0,
                message: "no commands".to_string(),
            });
        }
        Ok(Self { steps })
    }

    fn current(&self, frame: u32) -> Option<&(u32, u32, Step)> {
        self.steps.iter().rev().find(|(at, ..)| *at <= frame)
    }

    /// The step that starts on `frame`.
    fn starting(&self, frame: u32) -> Option<&Step> {
        match self.current(frame) {
            Some((at, _, s)) if *at == frame => Some(s),
            _ => None,
        }
    }

    /// (held, pressed this frame).
    pub fn keys(&self, frame: u32) -> (&[Button], &[Button]) {
        match self.current(frame) {
            Some((at, len, Step::Hold(k))) if frame - at < *len => {
                (k, if frame == *at { k } else { &[] })
            }
            Some((at, _, Step::Press(k))) if frame == *at => (k, k),
            _ => (&[], &[]),
        }
    }

    pub fn shot(&self, frame: u32) -> Option<&str> {
        match self.starting(frame) {
            Some(Step::Shot(n)) => Some(n),
            _ => None,
        }
    }

    pub fn cam(&self, frame: u32) -> Option<[f32; 4]> {
        match self.starting(frame) {
            Some(Step::Cam(c)) => Some(*c),
            _ => None,
        }
    }

    pub fn tap(&self, frame: u32) -> Option<(f32, f32)> {
        match self.starting(frame) {
            Some(Step::Tap(x, y)) => Some((*x, *y)),
            _ => None,
        }
    }

    pub fn bench(&self, frame: u32) -> Option<&Cmd> {
        match self.starting(frame) {
            Some(Step::Bench(c)) => Some(c),
            _ => None,
        }
    }

    pub fn done(&self, frame: u32) -> bool {
        matches!(self.current(frame), Some((.., Step::Quit)))
    }
}

#[cfg(test)]
#[path = "script_tests.rs"]
mod tests;
