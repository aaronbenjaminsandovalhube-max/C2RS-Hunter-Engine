//! `HUNTDAT/_RES.TXT`: the text script defining weapons, characters and prices.
//!
//! Parsing happens in two layers:
//! - [`ResTxt`] is a lossless-enough generic tree (sections → blocks →
//!   `key = value` entries, and nested `name { ... }` sub-blocks at any
//!   depth, as the Modder's Edition Engine dialect uses) that keeps unknown
//!   keys, so mods that add their own keys survive a parse/merge/write
//!   cycle.
//! - [`ResTxt::to_data`] builds typed [`ResData`] for the engine.
//!
//! Matching the original (`Resources.cpp: LoadResourcesScript`,
//! `ReadWeapons`, `ReadCharacters`), numbers use C `atoi`/`atof` prefix
//! semantics and the file ends at a line beginning with `.`. Deviations
//! (exact key matching instead of `strstr`) are recorded in
//! `docs/DECISIONS.md`.

use crate::error::{FormatError, FormatErrorKind};
use alloc::{format, string::String, string::ToString, vec::Vec};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    /// Raw value text with surrounding whitespace and trailing `//` comment removed.
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Block {
    pub entries: Vec<Entry>,
    /// Nested `name { ... }` blocks (`spawninfo{`, `overwrite area2 {`, an
    /// anonymous `{` has an empty name), in file order.
    pub subs: Vec<Sub>,
}

/// A nested block inside a [`Block`] or [`Section`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sub {
    /// The text before `{`, trimmed (`spawninfo`, `overwrite char0 area1`).
    pub name: String,
    /// How many of the parent's entries come before it (for rewriting in
    /// place).
    pub at: usize,
    pub block: Block,
}

impl Block {
    /// Last entry with this key (case-insensitive) or one of its aliases.
    pub fn get(&self, keys: &[&str]) -> Option<&str> {
        self.entries
            .iter()
            .rev()
            .find(|e| keys.iter().any(|k| e.key.eq_ignore_ascii_case(k)))
            .map(|e| e.value.as_str())
    }

    /// Every entry with this key (case-insensitive), in order (keys that
    /// may repeat, such as `fearCall`).
    pub fn all<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.entries
            .iter()
            .filter(move |e| e.key.eq_ignore_ascii_case(key))
            .map(|e| e.value.as_str())
    }

    /// Sub-blocks named `name` (case-insensitive), in order.
    pub fn subs_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Block> + 'a {
        self.subs
            .iter()
            .filter(move |s| s.name.eq_ignore_ascii_case(name))
            .map(|s| &s.block)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    /// Anonymous `{ ... }` blocks (weapons, characters).
    pub blocks: Vec<Block>,
    /// Bare `key = value` lines directly in the section (prices).
    pub entries: Vec<Entry>,
    /// Named blocks directly in the section (`spawngroup{` in a spawn
    /// table), in order.
    pub subs: Vec<Sub>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResTxt {
    pub sections: Vec<Section>,
    /// Non-fatal oddities (stray lines, unterminated blocks), with line numbers.
    pub warnings: Vec<String>,
}

/// Strips a `//` comment that is not inside a `'quoted'` string.
fn strip_comment(line: &str) -> &str {
    let mut in_quote = false;
    let b = line.as_bytes();
    for i in 0..b.len() {
        match b[i] {
            b'\'' => in_quote = !in_quote,
            b'/' if !in_quote && b.get(i + 1) == Some(&b'/') => return &line[..i],
            _ => {}
        }
    }
    line
}

fn parse_entry(line: &str) -> Option<Entry> {
    let (k, v) = line.split_once('=')?;
    let key = k.trim();
    if key.is_empty() {
        return None;
    }
    Some(Entry {
        key: key.to_string(),
        value: v.trim().to_string(),
    })
}

/// One `{ ... }` body: entries and child bodies, read up to its `}`.
#[derive(Default)]
struct Node {
    entries: Vec<Entry>,
    children: Vec<(String, usize, Node)>,
}

impl Node {
    fn into_block(self) -> Block {
        Block {
            entries: self.entries,
            subs: self
                .children
                .into_iter()
                .map(|(name, at, n)| Sub {
                    name,
                    at,
                    block: n.into_block(),
                })
                .collect(),
        }
    }
}

/// Maximum nested block depth below a section body. Deeper input returns
/// a syntax error before exhausting the parser's stack. This also bounds
/// downstream walkers of parsed trees. The writer uses an explicit stack.
pub const MAX_BLOCK_DEPTH: usize = 64;

/// Reads a body after its `{`. Returns it and whether its `}` was found
/// (`false`: the file ended first, or a `.` line ended it).
fn parse_node<'a>(
    lines: &mut core::iter::Peekable<impl Iterator<Item = (usize, &'a str)>>,
    warnings: &mut Vec<String>,
    depth: usize,
) -> Result<(Node, bool), FormatError> {
    let mut node = Node::default();
    while let Some(&(_, raw)) = lines.peek() {
        let header = strip_comment(raw).trim().strip_suffix('{').map(str::trim);
        if header.is_some_and(|h| {
            matches!(
                h.to_ascii_lowercase().as_str(),
                "common"
                    | "areatable"
                    | "spawntable"
                    | "packtable"
                    | "trophytable"
                    | "weapons"
                    | "characters"
                    | "hunterinfo"
                    | "prices"
                    | "accessories"
            )
        }) {
            // These are never nested blocks. A missing closing brace in a
            // mod must not consume every later section as a child.
            return Ok((node, false));
        }
        let Some((ln, raw)) = lines.next() else { break };
        if raw.starts_with('.') {
            return Ok((node, false));
        }
        let line = strip_comment(raw).trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('}') {
            return Ok((node, true));
        }
        if let Some(name) = line.strip_suffix('{').map(str::trim) {
            let at = node.entries.len();
            if depth >= MAX_BLOCK_DEPTH {
                // The text parser reports positions by line number in the
                // context (it reads `text.lines()`, which has no offsets).
                return Err(FormatError {
                    offset: 0,
                    context: format!("_RES.TXT line {}", ln + 1),
                    kind: FormatErrorKind::Syntax(format!(
                        "blocks nested more than {MAX_BLOCK_DEPTH} deep"
                    )),
                });
            }
            let (child, closed) = parse_node(lines, warnings, depth + 1)?;
            node.children.push((name.to_string(), at, child));
            if !closed {
                return Ok((node, false));
            }
        } else if let Some(e) = parse_entry(line) {
            node.entries.push(e);
        } else {
            warnings.push(format!(
                "line {}: not a `key = value` line: {line:?}",
                ln + 1
            ));
        }
    }
    Ok((node, false))
}

impl ResTxt {
    pub fn parse(text: &str) -> Result<Self, FormatError> {
        let mut out = ResTxt::default();
        let mut lines = text.lines().enumerate().peekable();
        while let Some((ln, raw)) = lines.next() {
            if raw.starts_with('.') {
                break;
            }
            let line = strip_comment(raw).trim();
            if line.is_empty() {
                continue;
            }
            let Some(name) = line.strip_suffix('{').map(str::trim) else {
                out.warnings.push(format!(
                    "line {}: ignored outside any section: {line:?}",
                    ln + 1
                ));
                continue;
            };
            if name.is_empty() {
                // Some modded engines add blocks of their own here. The
                // original (`LoadResourcesScript`) only looks for lines
                // containing "weapons" / "characters" and skips the rest,
                // so this is kept (for rewriting) as an unnamed section that
                // `to_data` ignores.
                out.warnings.push(format!(
                    "line {}: block outside a section (ignored, as the original does)",
                    ln + 1
                ));
            }
            let (node, closed) = parse_node(&mut lines, &mut out.warnings, 0)?;
            let mut section = Section {
                name: name.to_string(),
                blocks: Vec::new(),
                entries: node.entries,
                subs: Vec::new(),
            };
            for (n, at, child) in node.children {
                if n.is_empty() {
                    section.blocks.push(child.into_block());
                } else {
                    section.subs.push(Sub {
                        name: n,
                        at,
                        block: child.into_block(),
                    });
                }
            }
            if !closed {
                out.warnings.push(format!(
                    "section {:?} not closed before next section or end of file",
                    section.name
                ));
            }
            out.sections.push(section);
        }
        Ok(out)
    }

    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name))
    }

    /// Serialises back to the original style (CRLF, one entry per line,
    /// terminated by `.`).
    pub fn write(&self) -> String {
        let mut s = String::new();
        for sec in &self.sections {
            if sec.name.is_empty() {
                s.push_str("{\r\n");
            } else {
                s.push_str(&format!("{} {{\r\n", sec.name));
            }
            for b in &sec.blocks {
                s.push_str("{\r\n");
                write_body(&mut s, b, 1);
                s.push_str("}\r\n\r\n");
            }
            write_body_parts(&mut s, &sec.entries, &sec.subs, 1);
            s.push_str("}\r\n\r\n");
        }
        s.push_str(".\r\n");
        s
    }

    pub fn to_data(&self) -> ResData {
        let blocks = |name| {
            self.section(name)
                .map(|s| s.blocks.as_slice())
                .unwrap_or_default()
        };
        let weapons = blocks("weapons")
            .iter()
            .map(WeaponDef::from_block)
            .collect();
        let characters = blocks("characters")
            .iter()
            .map(CharacterDef::from_block)
            .collect();
        let prices = self.section("prices").map(Prices::from_section);
        ResData {
            weapons,
            characters,
            prices,
        }
    }
}

/// A block's entries with its sub-blocks in their places, indented.
/// One block as an entry to paste into a section (`{` ... `}`).
pub fn write_block(b: &Block) -> String {
    let mut s = String::from("{\r\n");
    write_body(&mut s, b, 1);
    s.push_str("}\r\n");
    s
}

fn write_body(s: &mut String, b: &Block, depth: usize) {
    write_body_parts(s, &b.entries, &b.subs, depth);
}

// An explicit stack avoids recursive writing (and cloning section subtrees).
// Children retain their file order; positions past the entry list go at its end.
fn write_body_parts(s: &mut String, entries: &[Entry], subs: &[Sub], depth: usize) {
    struct Frame<'a> {
        entries: &'a [Entry],
        subs: core::iter::Peekable<core::slice::Iter<'a, Sub>>,
        at: usize,
        depth: usize,
    }
    let mut stack = Vec::new();
    stack.push(Frame {
        entries,
        subs: subs.iter().peekable(),
        at: 0,
        depth,
    });
    while let Some(frame) = stack.last_mut() {
        let pad = " ".repeat(frame.depth);
        if let Some(sub) = frame
            .subs
            .next_if(|sub| sub.at.min(frame.entries.len()) <= frame.at)
        {
            s.push_str(&format!("{pad}{} {{\r\n", sub.name));
            let depth = frame.depth + 1;
            stack.push(Frame {
                entries: &sub.block.entries,
                subs: sub.block.subs.iter().peekable(),
                at: 0,
                depth,
            });
        } else if let Some(e) = frame.entries.get(frame.at) {
            s.push_str(&format!("{pad}{} = {}\r\n", e.key, e.value));
            frame.at += 1;
        } else {
            stack.pop();
            if let Some(parent) = stack.last() {
                s.push_str(&format!("{}}}\r\n", " ".repeat(parent.depth)));
            }
        }
    }
}

/// C `atoi`: optional whitespace and sign, then leading digits; 0 if none.
pub fn c_atoi(s: &str) -> i32 {
    let s = s.trim_start();
    let (neg, digits) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let mut v: i64 = 0;
    for b in digits.bytes().take_while(u8::is_ascii_digit) {
        v = (v * 10 + i64::from(b - b'0')).min(i64::from(i32::MAX) + 1);
    }
    let v = if neg { -v } else { v };
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// C `atof`: the longest leading decimal float; 0.0 if none.
pub fn c_atof(s: &str) -> f32 {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut end = 0;
    if matches!(b.first(), Some(b'-' | b'+')) {
        end = 1;
    }
    let mut seen_dot = false;
    let mut seen_digit = false;
    while let Some(&c) = b.get(end) {
        match c {
            b'0'..=b'9' => seen_digit = true,
            b'.' if !seen_dot => seen_dot = true,
            _ => break,
        }
        end += 1;
    }
    if seen_digit && matches!(b.get(end), Some(b'e' | b'E')) {
        let mut e = end + 1;
        if matches!(b.get(e), Some(b'-' | b'+')) {
            e += 1;
        }
        if b.get(e).is_some_and(u8::is_ascii_digit) {
            end = e + b[e..].iter().take_while(|c| c.is_ascii_digit()).count();
        }
    }
    s[..end].parse().unwrap_or(0.0)
}

/// A `'quoted'` string value; unquoted text is accepted as-is.
fn quoted(v: &str) -> String {
    let v = v.trim();
    match (v.find('\''), v.rfind('\'')) {
        (Some(a), Some(b)) if b > a => v[a + 1..b].to_string(),
        (Some(a), _) => v[a + 1..].to_string(),
        _ => v.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct WeaponDef {
    pub name: Option<String>,
    pub file: Option<String>,
    pub pic: Option<String>,
    pub power: Option<f32>,
    pub prec: Option<f32>,
    pub loud: Option<f32>,
    pub rate: Option<f32>,
    pub shots: Option<i32>,
    pub reload: Option<i32>,
    /// Pellets per shot as written; the original stores `trace - 1`.
    pub trace: Option<i32>,
    /// The original reads it as a whole number (on or off); the Modder's
    /// Edition as the scope's zoom (`atof`).
    pub optic: Option<f32>,
    pub fall: Option<i32>,
    /// Keys the original engine does not read (kept for mods).
    pub extra: Vec<Entry>,
}

const WEAPON_KEYS: &[&str] = &[
    "name", "file", "pic", "power", "prec", "loud", "rate", "shots", "reload", "trace", "optic",
    "fall",
];

impl WeaponDef {
    pub fn from_block(b: &Block) -> Self {
        Self {
            name: b.get(&["name"]).map(quoted),
            file: b.get(&["file"]).map(quoted),
            pic: b.get(&["pic"]).map(quoted),
            power: b.get(&["power"]).map(c_atof),
            prec: b.get(&["prec"]).map(c_atof),
            loud: b.get(&["loud"]).map(c_atof),
            rate: b.get(&["rate"]).map(c_atof),
            shots: b.get(&["shots"]).map(c_atoi),
            reload: b.get(&["reload"]).map(c_atoi),
            trace: b.get(&["trace"]).map(c_atoi),
            optic: b.get(&["optic"]).map(c_atof),
            fall: b.get(&["fall"]).map(c_atoi),
            extra: extra(b, WEAPON_KEYS),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CharacterDef {
    pub name: Option<String>,
    pub file: Option<String>,
    pub pic: Option<String>,
    pub ai: Option<i32>,
    pub health: Option<i32>,
    pub mass: Option<f32>,
    pub length: Option<f32>,
    pub radius: Option<f32>,
    pub basescore: Option<i32>,
    pub smell: Option<f32>,
    /// Also read from `hearK` (the original's `strstr("hear")` matches it).
    pub hear: Option<f32>,
    /// Also read from `lookK`.
    pub look: Option<f32>,
    pub shipdelta: Option<f32>,
    pub scale0: Option<i32>,
    pub scale_a: Option<i32>,
    /// The original sets this whenever a `danger` line exists, whatever its value.
    pub danger: bool,
    pub extra: Vec<Entry>,
}

const CHARACTER_KEYS: &[&str] = &[
    "name",
    "file",
    "pic",
    "ai",
    "health",
    "mass",
    "length",
    "radius",
    "basescore",
    "smell",
    "smellK",
    "hear",
    "hearK",
    "look",
    "lookK",
    "shipdelta",
    "scale0",
    "scaleA",
    "danger",
];

impl CharacterDef {
    pub fn from_block(b: &Block) -> Self {
        Self {
            name: b.get(&["name"]).map(quoted),
            file: b.get(&["file"]).map(quoted),
            pic: b.get(&["pic"]).map(quoted),
            ai: b.get(&["ai"]).map(c_atoi),
            health: b.get(&["health"]).map(c_atoi),
            mass: b.get(&["mass"]).map(c_atof),
            length: b.get(&["length"]).map(c_atof),
            radius: b.get(&["radius"]).map(c_atof),
            basescore: b.get(&["basescore"]).map(c_atoi),
            // The original reads `strstr(line, "smell")` (`Resources.cpp`
            // ReadCharacters), which `smellK` also matches; the Modder's
            // Edition reads `smellK` (`Resources.cpp` ReadCharacterLine).
            smell: b.get(&["smell", "smellK"]).map(c_atof),
            hear: b.get(&["hear", "hearK"]).map(c_atof),
            look: b.get(&["look", "lookK"]).map(c_atof),
            shipdelta: b.get(&["shipdelta"]).map(c_atof),
            scale0: b.get(&["scale0"]).map(c_atoi),
            scale_a: b.get(&["scaleA"]).map(c_atoi),
            danger: b.get(&["danger"]).is_some(),
            extra: extra(b, CHARACTER_KEYS),
        }
    }
}

/// The `prices { }` section. Not read by the released source (its menu code
/// is missing), but present in every retail and mod `_RES.TXT`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Prices {
    pub start: Option<i32>,
    pub area: Vec<i32>,
    pub dino: Vec<i32>,
    pub weapon: Vec<i32>,
    /// Spelled `acces` in the data files.
    pub accessory: Vec<i32>,
    pub extra: Vec<Entry>,
}

impl Prices {
    fn from_section(s: &Section) -> Self {
        let mut p = Prices::default();
        for e in &s.entries {
            let v = c_atoi(&e.value);
            match e.key.to_ascii_lowercase().as_str() {
                "start" => p.start = Some(v),
                "area" => p.area.push(v),
                "dino" => p.dino.push(v),
                "weapon" => p.weapon.push(v),
                "acces" => p.accessory.push(v),
                _ => p.extra.push(e.clone()),
            }
        }
        p
    }
}

fn extra(b: &Block, known: &[&str]) -> Vec<Entry> {
    b.entries
        .iter()
        .filter(|e| !known.iter().any(|k| e.key.eq_ignore_ascii_case(k)))
        .cloned()
        .collect()
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ResData {
    pub weapons: Vec<WeaponDef>,
    pub characters: Vec<CharacterDef>,
    pub prices: Option<Prices>,
}

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use crate::error::FormatErrorKind;
    use alloc::vec;

    #[test]
    fn missing_table_brace_does_not_swallow_characters_and_weapons() {
        let text = "packtable {\n packgroup {\n packmin = 2\n }\nweapons {\n{\n name = 'Gun'\n}\n}\ncharacters {\n{\n name = 'Visitor'\n ai = 13\n overwrite char0 {\n radar = TRUE\n }\n}\n}\n";
        let res = ResTxt::parse(text).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(res.sections.len(), 3);
        assert_eq!(res.sections[0].subs.len(), 1);
        assert_eq!(res.sections[1].blocks.len(), 1);
        assert_eq!(res.sections[2].blocks[0].get(&["ai"]), Some("13"));
        assert_eq!(res.sections[2].blocks[0].subs[0].name, "overwrite char0");
        assert_eq!(res.warnings.len(), 1);
        let roundtrip = ResTxt::parse(&res.write()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(roundtrip.sections, res.sections);
        assert!(roundtrip.warnings.is_empty());
    }

    #[test]
    fn deeply_nested_braces_are_an_error_not_a_stack_overflow() {
        // ~100 KB of nested `{` lines (audit F1): before the cap this
        // overflowed the stack and aborted the process, which no error
        // handling could catch.
        let text = format!("weapons {{\n{}\n.\n", "{\n".repeat(100_000));
        let Err(err) = ResTxt::parse(&text) else {
            panic!("deep nesting must be rejected, not parsed");
        };
        assert!(matches!(err.kind, FormatErrorKind::Syntax(_)), "{err}");
        assert!(err.context.contains("line "), "{err}");
    }

    #[test]
    fn nesting_at_the_cap_still_parses_and_round_trips() {
        let depth = MAX_BLOCK_DEPTH;
        let mut text = String::from("weapons {\n");
        text.push_str(&"{\n".repeat(depth));
        text.push_str("name = 'Gun'\n");
        text.push_str(&"}\n".repeat(depth));
        text.push_str("}\n.\n");
        let res = ResTxt::parse(&text).unwrap_or_else(|e| panic!("{e}"));
        // Anonymous `{` children of a section body land in `blocks`.
        let mut b = &res.sections[0].blocks[0];
        for _ in 1..depth {
            b = &b.subs[0].block;
        }
        assert_eq!(b.get(&["name"]), Some("'Gun'"));
        let roundtrip = ResTxt::parse(&res.write()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(roundtrip.sections, res.sections);
    }

    #[test]
    fn one_level_past_the_cap_is_rejected() {
        let text = format!(
            "weapons {{\n{}{} }}\n",
            "{\n".repeat(MAX_BLOCK_DEPTH + 1),
            "}\n".repeat(MAX_BLOCK_DEPTH + 1)
        );
        assert!(ResTxt::parse(&text).is_err());
    }

    #[test]
    fn writer_preserves_deep_programmatically_built_trees() {
        let mut block = Block::default();
        for _ in 0..256 {
            block = Block {
                entries: Vec::new(),
                subs: vec![Sub {
                    name: "nested".into(),
                    at: 0,
                    block,
                }],
            };
        }
        assert_eq!(write_block(&block).matches("nested {").count(), 256);
    }

    #[test]
    fn sub_block_past_the_entry_list_is_written_not_dropped() {
        // Audit F10: merge code can build a sub-block whose `at` index is
        // past the parent's entries; write_body() used to drop it.
        let b = Block {
            entries: vec![Entry {
                key: "a".into(),
                value: "1".into(),
            }],
            subs: vec![Sub {
                name: "subname".into(),
                at: 5,
                block: Block {
                    entries: vec![Entry {
                        key: "b".into(),
                        value: "2".into(),
                    }],
                    subs: Vec::new(),
                },
            }],
        };
        let written = write_block(&b);
        let parsed = ResTxt::parse(&written).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(parsed.sections[0].entries[0].key, "a");
        assert_eq!(parsed.sections[0].subs[0].name, "subname");
        assert_eq!(parsed.sections[0].subs[0].block.get(&["b"]), Some("2"));
    }
}

#[cfg(test)]
mod sense_key_tests {
    use super::*;

    fn character(lines: &str) -> CharacterDef {
        let res = ResTxt::parse(&alloc::format!("characters {{\n{{\n{lines}\n}}\n}}\n"))
            .unwrap_or_else(|e| panic!("{e}"));
        res.to_data()
            .characters
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("no character"))
    }

    /// The dialect writes `smellK` (and our Ice Age / Triassic / standalone
    /// conversions rename `smell` to it); both engines read it.
    #[test]
    fn smell_reads_both_spellings_and_the_last_wins() {
        assert_eq!(character(" smellK = 0.8").smell, Some(0.8));
        assert_eq!(character(" smell = 0.4").smell, Some(0.4));
        assert_eq!(character(" smell = 0.4\n smellK = 0.9").smell, Some(0.9));
        assert_eq!(character(" smellK = 0.9\n smell = 0.4").smell, Some(0.4));
        assert_eq!(character(" name = 'X'").smell, None);
        // Read, so not kept again as an unknown key.
        assert!(character(" smellK = 0.8").extra.is_empty());
        // The other senses already took both spellings.
        let c = character(" hearK = 0.3\n lookK = 0.7");
        assert_eq!((c.hear, c.look), (Some(0.3), Some(0.7)));
    }
}
