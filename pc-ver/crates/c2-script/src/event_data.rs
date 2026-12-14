//! The data of an event, copied for each listener.
//!
//! Every listener of an event gets a table of its own, holding only plain
//! values (booleans, numbers, text, functions, the game's handles) and
//! tables of them. What it leaves on the table (a metatable on a field's
//! table, say) never reaches the next mod: a read there would run the
//! first mod's code in the second mod's call, and the second would be
//! stopped and blamed. After the call the listener's table is checked and
//! copied back into the event's, which the game and the next listener read.

use std::collections::HashMap;
use std::ffi::c_void;

use mlua::{Lua, Table, Value};

/// Most values (keys, values and tables) one copy follows.
const MAX_VALUES: usize = 100_000;
/// Deepest nesting one copy follows.
const MAX_DEPTH: usize = 64;

struct Copy<'a> {
    lua: &'a Lua,
    /// Source table to its copy: shared tables stay shared, cycles close.
    seen: HashMap<*const c_void, Table>,
    left: usize,
}

impl Copy<'_> {
    fn value(&mut self, v: &Value, depth: usize) -> Result<Value, String> {
        self.left = self
            .left
            .checked_sub(1)
            .ok_or("the event data is too large")?;
        let Value::Table(t) = v else {
            return Ok(v.clone());
        };
        if let Some(done) = self.seen.get(&t.to_pointer()) {
            return Ok(Value::Table(done.clone()));
        }
        if depth >= MAX_DEPTH {
            return Err("the event data is nested too deep".into());
        }
        if t.metatable().is_some() {
            return Err("the event data cannot hold a table with a metatable".into());
        }
        let copy = self.lua.create_table().map_err(|e| e.to_string())?;
        self.seen.insert(t.to_pointer(), copy.clone());
        self.fill(t, &copy, depth + 1)?;
        Ok(Value::Table(copy))
    }

    fn fill(&mut self, from: &Table, into: &Table, depth: usize) -> Result<(), String> {
        for (k, v) in self.fields(from, depth)? {
            into.raw_set(k, v).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// The copies of the fields of `from`.
    fn fields(&mut self, from: &Table, depth: usize) -> Result<Vec<(Value, Value)>, String> {
        let mut out = Vec::new();
        for pair in from.pairs::<Value, Value>() {
            let (k, v) = pair.map_err(|e| e.to_string())?;
            out.push((self.value(&k, depth)?, self.value(&v, depth)?));
        }
        Ok(out)
    }
}

/// A copy of event table `e` for a listener: the same plain fields, in a
/// table of its own with `meta` as its metatable. An error says why the
/// data cannot be copied.
pub(crate) fn for_listener(lua: &Lua, e: &Table, meta: &Table) -> Result<Table, String> {
    let lua_copy = lua.create_table().map_err(|e| e.to_string())?;
    let mut copy = Copy {
        lua,
        seen: HashMap::from([(e.to_pointer(), lua_copy.clone())]),
        left: MAX_VALUES,
    };
    copy.fill(e, &lua_copy, 0)?;
    lua_copy
        .set_metatable(Some(meta.clone()))
        .map_err(|e| e.to_string())?;
    Ok(lua_copy)
}

/// Puts what a listener left on its table `mine` into the event's `e`: the
/// fields are replaced by checked copies, so the next listener (and the
/// game) read plain values. Nothing changes if the data is refused.
pub(crate) fn take_back(lua: &Lua, e: &Table, mine: &Table) -> Result<(), String> {
    let mut copy = Copy {
        lua,
        seen: HashMap::from([(mine.to_pointer(), e.clone())]),
        left: MAX_VALUES,
    };
    let fields = copy.fields(mine, 0)?;
    let keys: Vec<Value> = e
        .pairs::<Value, Value>()
        .filter_map(|p| p.ok().map(|(k, _)| k))
        .collect();
    for k in keys {
        e.raw_set(k, Value::Nil).map_err(|e| e.to_string())?;
    }
    for (k, v) in fields {
        e.raw_set(k, v).map_err(|e| e.to_string())?;
    }
    Ok(())
}
