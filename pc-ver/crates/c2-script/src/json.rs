//! JSON for scripts and `mod.json`: comments (`//`, `/* */`) and trailing
//! commas allowed when reading, as in the HD edition; object keys sorted
//! when writing, so the same value always gives the same text.

use mlua::{Lua, Table, Value as LuaValue};
use serde_json::{Map, Number, Value};

/// Deepest nesting `encode` follows (deeper is taken for a cycle).
const MAX_DEPTH: usize = 128;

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

/// A JSON value as a Lua value (`null` is `nil`).
pub fn to_lua(lua: &Lua, v: &Value) -> mlua::Result<LuaValue> {
    Ok(match v {
        Value::Null => LuaValue::Nil,
        Value::Bool(b) => LuaValue::Boolean(*b),
        Value::Number(n) => match n.as_i64() {
            Some(i) => LuaValue::Integer(i),
            None => LuaValue::Number(n.as_f64().unwrap_or(0.0)),
        },
        Value::String(s) => LuaValue::String(lua.create_string(s)?),
        Value::Array(a) => {
            let t = lua.create_table_with_capacity(a.len(), 0)?;
            for (i, v) in a.iter().enumerate() {
                t.raw_set(i + 1, to_lua(lua, v)?)?;
            }
            LuaValue::Table(t)
        }
        Value::Object(o) => {
            let t = lua.create_table_with_capacity(0, o.len())?;
            for (k, v) in o {
                t.raw_set(k.as_str(), to_lua(lua, v)?)?;
            }
            LuaValue::Table(t)
        }
    })
}

/// A Lua value as JSON. A table whose keys are exactly 1..n is an array
/// (an empty table too); any other table is an object with its keys as
/// text. Functions, userdata, NaN and cycles cannot be written.
pub fn from_lua(v: &LuaValue) -> Result<Value, String> {
    value(v, 0)
}

fn value(v: &LuaValue, depth: usize) -> Result<Value, String> {
    Ok(match v {
        LuaValue::Nil => Value::Null,
        LuaValue::Boolean(b) => Value::Bool(*b),
        LuaValue::Integer(i) => Value::Number((*i).into()),
        LuaValue::Number(f) => {
            Value::Number(Number::from_f64(*f).ok_or_else(|| format!("cannot write {f} as JSON"))?)
        }
        LuaValue::String(s) => Value::String(s.to_string_lossy()),
        LuaValue::Table(t) => {
            if depth >= MAX_DEPTH {
                return Err("tables nested too deep (or a table inside itself)".into());
            }
            table(t, depth + 1)?
        }
        other => return Err(format!("cannot write a {} as JSON", other.type_name())),
    })
}

fn table(t: &Table, depth: usize) -> Result<Value, String> {
    let mut entries: Vec<(LuaValue, LuaValue)> = Vec::new();
    for pair in t.pairs::<LuaValue, LuaValue>() {
        entries.push(pair.map_err(|e| e.to_string())?);
    }
    let n = entries.len();
    let is_array = entries.iter().all(|(k, _)| match k {
        LuaValue::Integer(i) => *i >= 1 && (*i as usize) <= n,
        _ => false,
    });
    if is_array {
        entries.sort_by_key(|(k, _)| match k {
            LuaValue::Integer(i) => *i,
            _ => 0,
        });
        return entries
            .iter()
            .map(|(_, v)| value(v, depth))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array);
    }
    let mut keyed = Vec::with_capacity(n);
    for (k, v) in &entries {
        let key = match k {
            LuaValue::String(s) => s.to_string_lossy(),
            LuaValue::Integer(i) => i.to_string(),
            LuaValue::Number(f) => f.to_string(),
            LuaValue::Boolean(b) => b.to_string(),
            other => return Err(format!("cannot write a {} key as JSON", other.type_name())),
        };
        keyed.push((key, value(v, depth)?));
    }
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    let mut map = Map::new();
    for (k, v) in keyed {
        map.insert(k, v);
    }
    Ok(Value::Object(map))
}

/// `json.encode`.
pub fn encode(v: &LuaValue, pretty: bool) -> Result<String, String> {
    let json = from_lua(v)?;
    if pretty {
        serde_json::to_string_pretty(&json)
    } else {
        serde_json::to_string(&json)
    }
    .map_err(|e| e.to_string())
}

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

    #[test]
    fn keys_are_sorted() -> mlua::Result<()> {
        let lua = Lua::new();
        let t: LuaValue = lua
            .load("return {b = 1, a = {true, false, 'x'}, c = {}}")
            .eval()?;
        assert_eq!(
            encode(&t, false),
            Ok(r#"{"a":[true,false,"x"],"b":1,"c":[]}"#.to_string())
        );
        let cycle: LuaValue = lua.load("local t = {} t.t = t return t").eval()?;
        assert!(encode(&cycle, false).is_err());
        Ok(())
    }
}
