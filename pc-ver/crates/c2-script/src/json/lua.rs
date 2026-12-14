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
    let mut left = Budget {
        text: MAX_TEXT,
        nodes: MAX_NODES,
    };
    value(v, 0, &mut left)
}

/// The most values (`serde_json::Value`, 32 bytes each) one write builds
/// before its text exists: the text budget alone allows 2 bytes a value
/// (`1,`), 8 million values of 32 bytes and their tables, a quarter of a
/// gigabyte, and a table doubled 20 times is 2 million values of a few
/// bytes each of text.
const MAX_NODES: usize = 1 << 20;

/// What a value may still take: bytes of text, and values.
struct Budget {
    text: usize,
    nodes: usize,
}

/// Takes `n` bytes of the text left to write.
fn spend(left: &mut Budget, n: usize) -> Result<(), String> {
    left.text = left.text.checked_sub(n).ok_or(TOO_LARGE)?;
    Ok(())
}

fn value(v: &LuaValue, depth: usize, left: &mut Budget) -> Result<Value, String> {
    left.nodes = left.nodes.checked_sub(1).ok_or(TOO_LARGE)?;
    // A lower bound of the bytes its text takes (a number's one digit), and
    // the comma after it: the capped writer enforces the real limit.
    spend(
        left,
        1 + match v {
            LuaValue::String(s) => s.as_bytes().len() + 2,
            LuaValue::Table(_) => 2,
            _ => 0,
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

/// The pairs of `t`; more than `max` of them (each is a value to build) is
/// [`TOO_LARGE`], found before the rest are collected.
fn entries(t: &Table, max: usize) -> Result<Vec<(LuaValue, LuaValue)>, String> {
    let mut entries = Vec::new();
    for pair in t.pairs::<LuaValue, LuaValue>() {
        if entries.len() >= max {
            return Err(TOO_LARGE.into());
        }
        entries.push(pair.map_err(|e| e.to_string())?);
    }
    Ok(entries)
}

fn table(t: &Table, depth: usize, left: &mut Budget) -> Result<Value, String> {
    let mut entries = entries(t, left.nodes)?;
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

/// A buffer that takes at most [`MAX_TEXT`] bytes, so a value whose text
/// passes it stops being written instead of being built whole first.
#[derive(Default)]
struct Capped(Vec<u8>);

impl std::io::Write for Capped {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.0.len() + buf.len() > MAX_TEXT {
            return Err(std::io::Error::other(TOO_LARGE));
        }
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// `json.encode`. A text longer than [`MAX_TEXT`] is [`TOO_LARGE`].
pub fn encode(v: &LuaValue, pretty: bool) -> Result<String, String> {
    let json = from_lua(v)?;
    let mut out = Capped::default();
    if pretty {
        serde_json::to_writer_pretty(&mut out, &json)
    } else {
        serde_json::to_writer(&mut out, &json)
    }
    .map_err(|e| {
        if e.is_io() {
            TOO_LARGE.to_string()
        } else {
            e.to_string()
        }
    })?;
    String::from_utf8(out.0).map_err(|e| e.to_string())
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

    #[test]
    fn a_doubled_table_is_refused_quickly() -> mlua::Result<()> {
        let lua = Lua::new();
        let started = std::time::Instant::now();
        // 2 million values in 20 small tables.
        let t: LuaValue = lua
            .load("local t = 'x' for i = 1, 20 do t = {t, t} end return t")
            .eval()?;
        for pretty in [false, true] {
            assert_eq!(encode(&t, pretty), Err(TOO_LARGE.to_string()));
        }
        // Few values with long text: the capped writer, not the budget,
        // is what stops a pretty text that grows past the limit.
        let wide: LuaValue = lua
            .load("local a = {} for i = 1, 90000 do a[i] = {{{{{{{{{{}}}}}}}}}} end return a")
            .eval()?;
        assert!(from_lua(&wide).is_ok(), "within the budgets");
        assert_eq!(encode(&wide, true), Err(TOO_LARGE.to_string()));
        assert!(encode(&wide, false).is_ok());
        // A debug build takes about 9 s here alone, so this bound only
        // catches a hang or a blow-up, not a slow run.
        assert!(started.elapsed().as_secs() < 60);
        Ok(())
    }

    #[test]
    fn a_wide_table_is_not_collected_past_the_budget() -> mlua::Result<()> {
        let lua = Lua::new();
        let t: Table = lua
            .load("local t = {} for i = 1, 3000 do t[i] = i end return t")
            .eval()?;
        assert_eq!(entries(&t, 3000).map(|e| e.len()), Ok(3000));
        assert_eq!(entries(&t, 2999).map(|e| e.len()), Err(TOO_LARGE.into()));
        // More values than the budget allows: refused.
        let wide: LuaValue = lua
            .load("local t = {} for i = 1, 1100000 do t[i] = 1 end return t")
            .eval()?;
        assert_eq!(encode(&wide, false), Err(TOO_LARGE.to_string()));
        Ok(())
    }

    #[test]
    fn a_table_of_many_numbers_is_saved() -> mlua::Result<()> {
        let lua = Lua::new();
        // About 5 MB of text, under the 16 MB limit.
        let t: LuaValue = lua
            .load("local t = {} for i = 1, 700000 do t[i] = i end return t")
            .eval()?;
        let text = encode(&t, false).expect("700000 integers fit");
        assert!(text.len() < MAX_TEXT && text.len() > 4_000_000);
        // Numbers with long text still hit the real limit.
        let floats: LuaValue = lua
            .load("local t = {} for i = 1, 1000000 do t[i] = i / 7 end return t")
            .eval()?;
        assert_eq!(encode(&floats, false), Err(TOO_LARGE.to_string()));
        Ok(())
    }
}
