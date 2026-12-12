//! The API's `Color`: `"#rgb"`, `"#rrggbb"`, `"#rrggbbaa"`, a name, or a
//! table `{r = 1, g = 0.5, b = 0, a = 1}` / `{1, 0.5, 0, 1}`, values 0-1.

use mlua::{Lua, Table, Value};

/// Red, green, blue and alpha, 0 to 1.
pub(crate) type Rgba = [f64; 4];

const NAMES: &[(&str, Rgba)] = &[
    ("white", [1.0, 1.0, 1.0, 1.0]),
    ("black", [0.0, 0.0, 0.0, 1.0]),
    ("red", [1.0, 0.0, 0.0, 1.0]),
    ("green", [0.0, 1.0, 0.0, 1.0]),
    ("blue", [0.0, 0.0, 1.0, 1.0]),
    ("yellow", [1.0, 1.0, 0.0, 1.0]),
    ("orange", [1.0, 0.5, 0.0, 1.0]),
    ("gray", [0.5, 0.5, 0.5, 1.0]),
    ("cyan", [0.0, 1.0, 1.0, 1.0]),
    ("magenta", [1.0, 0.0, 1.0, 1.0]),
    ("transparent", [0.0, 0.0, 0.0, 0.0]),
];

/// A colour from a script; `None` for anything that is not one.
pub(crate) fn read(v: &Value) -> Option<Rgba> {
    match v {
        Value::String(s) => text(&s.to_str().ok()?),
        Value::Table(t) => table(t),
        _ => None,
    }
}

fn text(s: &str) -> Option<Rgba> {
    let s = s.trim().to_ascii_lowercase();
    if let Some((_, c)) = NAMES.iter().find(|(n, _)| *n == s) {
        return Some(*c);
    }
    let hex = s.strip_prefix('#')?;
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let digit = |i: usize| u8::from_str_radix(&hex[i..=i], 16).ok().map(f64::from);
    let pair = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(f64::from);
    match hex.len() {
        3 => Some([digit(0)? / 15.0, digit(1)? / 15.0, digit(2)? / 15.0, 1.0]),
        6 | 8 => Some([
            pair(0)? / 255.0,
            pair(2)? / 255.0,
            pair(4)? / 255.0,
            if hex.len() == 8 {
                pair(6)? / 255.0
            } else {
                1.0
            },
        ]),
        _ => None,
    }
}

fn table(t: &Table) -> Option<Rgba> {
    let get = |key: &str, i: i64, default: Option<f64>| -> Option<f64> {
        let v = t
            .raw_get::<Option<f64>>(key)
            .ok()
            .flatten()
            .or_else(|| t.raw_get::<Option<f64>>(i).ok().flatten())
            .or(default)?;
        Some(v.clamp(0.0, 1.0))
    };
    Some([
        get("r", 1, None)?,
        get("g", 2, None)?,
        get("b", 3, None)?,
        get("a", 4, Some(1.0))?,
    ])
}

/// `{r, g, b, a}` for a script.
pub(crate) fn to_table(lua: &Lua, c: Rgba) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    for (k, v) in ["r", "g", "b", "a"].into_iter().zip(c) {
        t.raw_set(k, v)?;
    }
    Ok(t)
}

/// `"#rrggbb"`.
pub(crate) fn hex(c: [f64; 3]) -> String {
    let b = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", b(c[0]), b(c[1]), b(c[2]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_read_as_the_api_writes_them() {
        assert_eq!(text("#f00"), Some([1.0, 0.0, 0.0, 1.0]));
        assert_eq!(text("#00ff0080").map(|c| c[3]), Some(128.0 / 255.0));
        assert_eq!(text("Orange"), Some([1.0, 0.5, 0.0, 1.0]));
        assert_eq!(text("#12"), None);
        assert_eq!(hex([1.0, 0.5, 0.0]), "#ff8000");
        let lua = Lua::new();
        let t: Table = lua.load("return {0.5, 1, 0}").eval().unwrap();
        assert_eq!(read(&Value::Table(t)), Some([0.5, 1.0, 0.0, 1.0]));
        let t: Table = lua
            .load("return {r = 2, g = 0, b = 0, a = 0.5}")
            .eval()
            .unwrap();
        assert_eq!(read(&Value::Table(t)), Some([1.0, 0.0, 0.0, 0.5]));
    }
}
