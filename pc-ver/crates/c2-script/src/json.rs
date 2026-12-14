//! JSON for scripts and `mod.json`: comments (`//`, `/* */`) and trailing
//! commas allowed when reading, as in the HD edition; object keys sorted
//! when writing, so the same value always gives the same text.

use serde_json::Value;

/// The most JSON text a script's value may give, and a script may give to
/// read: 16 MB, as a mod's files. The depth limit alone does not bound it:
/// a table that holds another twice, 25 times over, is 25 small tables but
/// 33 million values to write, all of it outside Lua's memory.
pub const MAX_TEXT: usize = 16 << 20;

/// The error of a value whose text would pass [`MAX_TEXT`].
pub const TOO_LARGE: &str = "larger than 16 MB";

/// Reads JSON text, allowing comments and trailing commas.
pub fn parse(text: &str) -> Result<Value, String> {
    serde_json::from_str(&strict(text)).map_err(|e| e.to_string())
}

/// `text` without comments and trailing commas. Strings are kept as they
/// are; a removed comment leaves a space, so line and column numbers in
/// errors stay close.
fn strict(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if c == '\\' {
                if let Some(n) = chars.next() {
                    out.push(n);
                }
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_string = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                    }
                    if last == '*' && n == '/' {
                        break;
                    }
                    last = n;
                }
                out.push(' ');
            }
            _ => out.push(c),
        }
    }
    // Trailing commas: a `,` whose next non-space character closes.
    let bytes: Vec<char> = out.chars().collect();
    let mut kept = String::with_capacity(out.len());
    let mut in_string = false;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            kept.push(c);
            if c == '\\' {
                if let Some(&n) = bytes.get(i + 1) {
                    kept.push(n);
                    i += 1;
                }
            } else if c == '"' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
            kept.push(c);
        } else if c == ',' {
            let next = bytes[i + 1..].iter().find(|c| !c.is_whitespace());
            if !matches!(next, Some(']' | '}')) {
                kept.push(c);
            }
        } else {
            kept.push(c);
        }
        i += 1;
    }
    kept
}

#[cfg(feature = "runtime")]
mod lua;
#[cfg(feature = "runtime")]
pub use lua::{encode, from_lua, to_lua};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_and_trailing_commas() {
        let v = parse("{\n // a note\n \"a\": [1, 2,], /* b */ \"s\": \"x // y, ]\",\n}")
            .unwrap_or_default();
        assert_eq!(v["a"], serde_json::json!([1, 2]));
        assert_eq!(v["s"], "x // y, ]");
        assert!(parse("{broken").is_err());
    }
}
