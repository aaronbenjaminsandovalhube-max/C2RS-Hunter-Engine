//! JSON values to and from Lua values (the `runtime` feature).

use mlua::{Lua, Table, Value as LuaValue};
use serde_json::{Map, Number, Value};

use super::{MAX_TEXT, TOO_LARGE};

/// Deepest nesting `encode` follows (deeper is taken for a cycle).
const MAX_DEPTH: usize = 128;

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
/// text. Functions, userdata, NaN and cycles cannot be written, nor a value
/// whose text would pass [`MAX_TEXT`].
pub fn from_lua(v: &LuaValue) -> Result<Value, String> {
    let mut left = MAX_TEXT;
    value(v, 0, &mut left)
}

/// Takes `n` bytes of the text left to write (`left`).
fn spend(left: &mut usize, n: usize) -> Result<(), String> {
    *left = left.checked_sub(n).ok_or(TOO_LARGE)?;
    Ok(())
}

fn value(v: &LuaValue, depth: usize, left: &mut usize) -> Result<Value, String> {
    // At least the bytes its text takes (a number's at most).
    spend(
        left,
        match v {
            LuaValue::String(s) => s.as_bytes().len() + 2,
            LuaValue::Table(_) => 2,
            _ => 24,
        },
    )?;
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
            table(t, depth + 1, left)?
        }
        other => return Err(format!("cannot write a {} as JSON", other.type_name())),
    })
}

fn table(t: &Table, depth: usize, left: &mut usize) -> Result<Value, String> {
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
            .map(|(_, v)| value(v, depth, left))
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
        spend(left, key.len() + 3)?;
        keyed.push((key, value(v, depth, left)?));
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
