//! A step budget for the Lua pattern functions.
//!
//! `string.find`, `match`, `gmatch` and `gsub` run in one call into C, which
//! the instruction-count watchdog cannot interrupt, and a pattern such as
//! `a*a*a*a*b` backtracks for ever on a long run of `a`. Each of the four is
//! wrapped: a Rust copy of Lua's matcher first runs the same search with a
//! step counter, and the call is refused when the budget is spent. A search
//! that fits is run by the original function, so results are unchanged, and
//! it takes no more steps than the probe did. A pattern the probe finds
//! malformed (or too deep) is left to the original function to report.

use mlua::{Function, Lua, MultiValue, Table, Value};

/// Matcher steps one call may take (tens of milliseconds).
pub const STEP_BUDGET: u64 = 20_000_000;

/// Most nested captures and recursion, as in Lua.
const MAX_CAPTURES: usize = 32;
const MAX_DEPTH: u32 = 200;
const ESC: u8 = b'%';
/// Characters that make a pattern more than plain text.
const SPECIALS: &[u8] = b"^$*+?.([%-";

enum Stop {
    /// The budget is spent.
    Budget,
    /// Malformed or too complex: the original function reports it.
    Skip,
}

type Probe<T> = Result<T, Stop>;

#[derive(Clone, Copy)]
struct Capture {
    start: usize,
    /// `None` while open, `Some(None)` for a position capture.
    len: Option<Option<usize>>,
}

struct Matcher<'a> {
    src: &'a [u8],
    pat: &'a [u8],
    caps: Vec<Capture>,
    steps: u64,
    depth: u32,
}

fn class(c: u8, cl: u8) -> bool {
    let res = match cl.to_ascii_lowercase() {
        b'a' => c.is_ascii_alphabetic(),
        b'c' => c.is_ascii_control(),
        b'd' => c.is_ascii_digit(),
        b'g' => c.is_ascii_graphic(),
        b'l' => c.is_ascii_lowercase(),
        b'p' => c.is_ascii_punctuation(),
        b's' => c == b' ' || (9..=13).contains(&c),
        b'u' => c.is_ascii_uppercase(),
        b'w' => c.is_ascii_alphanumeric(),
        b'x' => c.is_ascii_hexdigit(),
        _ => return cl == c,
    };
    res == !cl.is_ascii_uppercase()
}

impl<'a> Matcher<'a> {
    fn new(src: &'a [u8], pat: &'a [u8]) -> Self {
        Self {
            src,
            pat,
            caps: Vec::new(),
            steps: 0,
            depth: 0,
        }
    }

    fn step(&mut self) -> Probe<()> {
        self.steps += 1;
        if self.steps > STEP_BUDGET {
            return Err(Stop::Budget);
        }
        Ok(())
    }

    fn at(&self, p: usize) -> u8 {
        self.pat.get(p).copied().unwrap_or(0)
    }

    /// The end of the single-character class at `p`.
    fn class_end(&self, mut p: usize) -> Probe<usize> {
        if p >= self.pat.len() {
            return Err(Stop::Skip);
        }
        let c = self.pat[p];
        p += 1;
        if c == ESC {
            return if p < self.pat.len() {
                Ok(p + 1)
            } else {
                Err(Stop::Skip)
            };
        }
        if c == b'[' {
            if self.at(p) == b'^' {
                p += 1;
            }
            loop {
                if p >= self.pat.len() {
                    return Err(Stop::Skip);
                }
                let c = self.pat[p];
                p += 1;
                if c == ESC && p < self.pat.len() {
                    p += 1;
                }
                if self.at(p) == b']' {
                    return Ok(p + 1);
                }
            }
        }
        Ok(p)
    }

    /// Whether `c` is in the set `[...]` that starts at `p` and whose `]`
    /// is at `ec`.
    fn in_set(&self, c: u8, mut p: usize, ec: usize) -> bool {
        let mut sig = true;
        if self.at(p + 1) == b'^' {
            sig = false;
            p += 1;
        }
        p += 1;
        while p < ec {
            if self.pat[p] == ESC {
                p += 1;
                if class(c, self.at(p)) {
                    return sig;
                }
            } else if self.at(p + 1) == b'-' && p + 2 < ec {
                p += 2;
                if self.pat[p - 2] <= c && c <= self.pat[p] {
                    return sig;
                }
            } else if self.pat[p] == c {
                return sig;
            }
            p += 1;
        }
        !sig
    }

    fn single(&self, s: usize, p: usize, ep: usize) -> bool {
        let Some(&c) = self.src.get(s) else {
            return false;
        };
        match self.pat[p] {
            b'.' => true,
            ESC => class(c, self.at(p + 1)),
            b'[' => self.in_set(c, p, ep - 1),
            x => x == c,
        }
    }

    fn balance(&mut self, mut s: usize, p: usize) -> Probe<Option<usize>> {
        if p + 1 >= self.pat.len() {
            return Err(Stop::Skip);
        }
        if self.src.get(s) != Some(&self.pat[p]) {
            return Ok(None);
        }
        let (b, e) = (self.pat[p], self.pat[p + 1]);
        let mut depth = 1;
        s += 1;
        while s < self.src.len() {
            self.step()?;
            let c = self.src[s];
            if c == e {
                depth -= 1;
                if depth == 0 {
                    return Ok(Some(s + 1));
                }
            } else if c == b {
                depth += 1;
            }
            s += 1;
        }
        Ok(None)
    }

    fn max_expand(&mut self, s: usize, p: usize, ep: usize) -> Probe<Option<usize>> {
        let mut i = 0;
        while self.single(s + i, p, ep) {
            self.step()?;
            i += 1;
        }
        loop {
            self.step()?;
            if let Some(r) = self.run(s + i, ep + 1)? {
                return Ok(Some(r));
            }
            if i == 0 {
                return Ok(None);
            }
            i -= 1;
        }
    }

    fn min_expand(&mut self, mut s: usize, p: usize, ep: usize) -> Probe<Option<usize>> {
        loop {
            self.step()?;
            if let Some(r) = self.run(s, ep + 1)? {
                return Ok(Some(r));
            }
            if !self.single(s, p, ep) {
                return Ok(None);
            }
            s += 1;
        }
    }

    fn capture(&mut self, s: usize, p: usize, position: bool) -> Probe<Option<usize>> {
        if self.caps.len() >= MAX_CAPTURES {
            return Err(Stop::Skip);
        }
        let len = if position { Some(None) } else { None };
        self.caps.push(Capture { start: s, len });
        let r = self.run(s, p)?;
        if r.is_none() {
            self.caps.pop();
        }
        Ok(r)
    }

    fn close(&mut self, s: usize, p: usize) -> Probe<Option<usize>> {
        let l = self
            .caps
            .iter()
            .rposition(|c| c.len.is_none())
            .ok_or(Stop::Skip)?;
        self.caps[l].len = Some(Some(s - self.caps[l].start));
        let r = self.run(s, p)?;
        if r.is_none() {
            self.caps[l].len = None;
        }
        Ok(r)
    }

    fn back_reference(&self, s: usize, d: u8) -> Probe<Option<usize>> {
        let l = usize::from(d.wrapping_sub(b'1'));
        let Some(Capture { start, len }) = self.caps.get(l).copied() else {
            return Err(Stop::Skip);
        };
        let len = match len {
            None => return Err(Stop::Skip),
            Some(None) => return Ok(None),
            Some(Some(n)) => n,
        };
        let same =
            self.src.len() - s >= len && self.src[start..start + len] == self.src[s..s + len];
        Ok(same.then_some(s + len))
    }

    /// The end of a match of the pattern from `p` at `s`.
    fn run(&mut self, s: usize, p: usize) -> Probe<Option<usize>> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Stop::Skip);
        }
        let r = self.run_inner(s, p);
        self.depth -= 1;
        r
    }

    fn run_inner(&mut self, mut s: usize, mut p: usize) -> Probe<Option<usize>> {
        loop {
            self.step()?;
            if p >= self.pat.len() {
                return Ok(Some(s));
            }
            match self.pat[p] {
                b'(' => {
                    return if self.at(p + 1) == b')' {
                        self.capture(s, p + 2, true)
                    } else {
                        self.capture(s, p + 1, false)
                    };
                }
                b')' => return self.close(s, p + 1),
                b'$' if p + 1 == self.pat.len() => {
                    return Ok((s == self.src.len()).then_some(s));
                }
                ESC if self.at(p + 1) == b'b' => match self.balance(s, p + 2)? {
                    Some(e) => {
                        s = e;
                        p += 4;
                        continue;
                    }
                    None => return Ok(None),
                },
                ESC if self.at(p + 1) == b'f' => {
                    p += 2;
                    if self.at(p) != b'[' {
                        return Err(Stop::Skip);
                    }
                    let ep = self.class_end(p)?;
                    let prev = if s == 0 { 0 } else { self.src[s - 1] };
                    let cur = self.src.get(s).copied().unwrap_or(0);
                    if !self.in_set(prev, p, ep - 1) && self.in_set(cur, p, ep - 1) {
                        p = ep;
                        continue;
                    }
                    return Ok(None);
                }
                ESC if self.at(p + 1).is_ascii_digit() => {
                    match self.back_reference(s, self.at(p + 1))? {
                        Some(e) => {
                            s = e;
                            p += 2;
                            continue;
                        }
                        None => return Ok(None),
                    }
                }
                _ => {}
            }
            let ep = self.class_end(p)?;
            let epc = self.at(ep);
            if !self.single(s, p, ep) {
                if matches!(epc, b'*' | b'?' | b'-') {
                    p = ep + 1;
                    continue;
                }
                return Ok(None);
            }
            match epc {
                b'?' => {
                    if let Some(r) = self.run(s + 1, ep + 1)? {
                        return Ok(Some(r));
                    }
                    p = ep + 1;
                }
                b'+' => return self.max_expand(s + 1, p, ep),
                b'*' => return self.max_expand(s, p, ep),
                b'-' => return self.min_expand(s, p, ep),
                _ => {
                    s += 1;
                    p = ep;
                }
            }
        }
    }

    /// One attempt at `s`, with fresh captures.
    fn try_at(&mut self, s: usize, p: usize) -> Probe<Option<usize>> {
        self.caps.clear();
        self.run(s, p)
    }
}

/// Which function's search to mirror.
#[derive(Clone, Copy)]
enum Kind {
    /// `find` and `match`: stop at the first match.
    First,
    /// `gmatch`: every match; `^` is an ordinary character.
    Each,
    /// `gsub`: every match, `^` anchors.
    Replace,
}

/// Runs the search the function would make.
fn probe(kind: Kind, src: &[u8], pat: &[u8], init: usize) -> Probe<()> {
    let anchored = !matches!(kind, Kind::Each) && pat.first() == Some(&b'^');
    let start = usize::from(anchored);
    let mut m = Matcher::new(src, pat);
    let mut s = init;
    let mut last = None;
    while s <= src.len() {
        let e = m.try_at(s, start)?;
        match (kind, e) {
            (Kind::First, Some(_)) => break,
            (Kind::First, None) => s += 1,
            (_, Some(e)) if Some(e) != last => {
                s = e;
                last = Some(e);
            }
            _ => s += 1,
        }
        if anchored {
            break;
        }
    }
    Ok(())
}

/// The 0-based start Lua gives an `init` argument (`None`: past the end).
fn init_of(arg: Option<&Value>, len: usize) -> Option<usize> {
    let n = match arg {
        Some(Value::Integer(n)) => *n,
        Some(Value::Number(n)) => *n as i64,
        _ => 1,
    };
    let back = n.unsigned_abs() as usize;
    let from = if n > 0 {
        n as usize
    } else if n == 0 || back > len {
        1
    } else {
        len - back + 1
    };
    (from <= len + 1).then(|| from - 1)
}

/// Replaces `string.find`, `match`, `gmatch` and `gsub` in the state's
/// `string` table (the one the string methods use and every mod's copy is
/// made from) with budgeted wrappers.
pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let string: Table = lua.globals().raw_get("string")?;
    for (name, kind) in [
        ("find", Kind::First),
        ("match", Kind::First),
        ("gmatch", Kind::Each),
        ("gsub", Kind::Replace),
    ] {
        let orig: Function = string.raw_get(name)?;
        let wrapper = lua.create_function(move |lua, args: MultiValue| {
            let (subject, pattern) = (args.front(), args.get(1));
            if let (Some(Value::String(s)), Some(Value::String(p))) = (subject, pattern) {
                let (s, p) = (s.as_bytes(), p.as_bytes());
                let plain =
                    name == "find" && args.get(3).is_some_and(|v| v.as_boolean() == Some(true));
                let init_arg = if matches!(kind, Kind::Replace) {
                    None
                } else {
                    args.get(2)
                };
                if !plain && p.iter().any(|c| SPECIALS.contains(c)) {
                    if let Some(init) = init_of(init_arg, s.len()) {
                        if let Err(Stop::Budget) = probe(kind, &s, &p, init) {
                            return Err(crate::runtime::script_error(
                                lua,
                                format!(
                                    "string.{name}: the pattern needs too much work on this text"
                                ),
                            ));
                        }
                    }
                }
            }
            orig.call::<MultiValue>(args)
        })?;
        string.raw_set(name, wrapper)?;
    }
    Ok(())
}
