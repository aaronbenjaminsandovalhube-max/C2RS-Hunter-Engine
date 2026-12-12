//! `keys`: binding keys and a controller's buttons, what is held, the
//! mouse, and the player's keys for the game's actions. The game fires
//! the `key` event ([`crate::Runtime::key`]); `keys.bind` listens to it
//! for one key.

use std::rc::Rc;

use mlua::{Function, IntoLuaMulti, Lua, Table, Value};

use crate::runtime::{script_error, Shared};

/// `keys.bind`'s options: a priority, or `{priority = n}` (`touch` is
/// for phones' on-screen buttons, which this edition has none of).
fn priority(lua: &Lua, options: &Value) -> mlua::Result<i64> {
    Ok(match options {
        Value::Nil => 0,
        Value::Integer(n) => *n,
        Value::Number(n) if n.is_finite() => *n as i64,
        Value::Table(t) => match t.raw_get::<Value>("priority")? {
            Value::Integer(n) => n,
            Value::Number(n) if n.is_finite() => n as i64,
            _ => 0,
        },
        other => {
            return Err(script_error(
                lua,
                format!(
                    "keys.bind's options are a priority or a table, not a {}",
                    other.type_name()
                ),
            ))
        }
    })
}

pub(crate) fn install(lua: &Lua, sh: &Rc<Shared>, m: usize, env: &Table) -> mlua::Result<()> {
    let t = lua.create_table()?;
    let s = Rc::clone(sh);
    t.raw_set(
        "bind",
        lua.create_function(move |lua, (key, f, options): (String, Function, Value)| {
            let priority = priority(lua, &options)?;
            let want = key.to_lowercase();
            // Called for every key event: this key going down. The game
            // does not see the key unless `f` returns false.
            let handler = lua.create_function(move |_, e: Table| {
                let down = e.raw_get::<Value>("down")? == Value::Boolean(true);
                let key: Option<String> = e.raw_get("key")?;
                if down && key.is_some_and(|k| k.to_lowercase() == want) {
                    let r: Value = f.call(e.clone())?;
                    if r != Value::Boolean(false) {
                        e.raw_set("cancelled", true)?;
                    }
                }
                Ok(())
            })?;
            Ok(s.listen(m, "key", handler, priority, false))
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "down",
        lua.create_function(move |_, key: String| s.host(move |h| h.key_down(&key)))?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "mouse",
        lua.create_function(move |lua, ()| s.host(|h| h.mouse())?.into_lua_multi(lua))?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "binding",
        lua.create_function(move |lua, action: String| {
            s.host(move |h| h.binding(&action))?.into_lua_multi(lua)
        })?,
    )?;
    env.raw_set("keys", t)?;
    Ok(())
}
