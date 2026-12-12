//! `hud`: hiding, moving and scaling the parts of the game's own HUD, and
//! the hunt's menu. Changes last until a script undoes them or the scripts
//! unload, through every hunt.

use std::rc::Rc;

use mlua::{IntoLuaMulti, Lua, Table, Variadic};

use crate::host::{HudLook, HudPart};
use crate::runtime::{script_error, Shared};

/// The farthest a part moves from its place (pixels).
const OFFSET: f64 = 100_000.0;

/// The smallest and largest scale of a part.
const SCALE: (f64, f64) = (0.25, 4.0);

impl Shared {
    fn hud_look(&self, name: &str) -> HudLook {
        self.hud.borrow().get(name).copied().unwrap_or_default()
    }

    /// Part `name`'s look from now on.
    fn set_hud_look(&self, name: &str, look: HudLook) -> mlua::Result<()> {
        if look == HudLook::default() {
            self.hud.borrow_mut().remove(name);
        } else {
            self.hud.borrow_mut().insert(name.to_string(), look);
        }
        let name = name.to_string();
        self.host(move |h| h.set_hud(&name, look))
    }

    /// Every part back as the game draws it (the scripts unload).
    pub(crate) fn hud_undo(&self) -> mlua::Result<()> {
        let changed: Vec<String> = std::mem::take(&mut *self.hud.borrow_mut())
            .into_keys()
            .collect();
        for name in changed {
            self.host(move |h| h.set_hud(&name, HudLook::default()))?;
        }
        Ok(())
    }
}

/// The part `name` names (`movable`: one that can be moved and scaled).
fn part(lua: &Lua, sh: &Shared, name: &str, movable: bool) -> mlua::Result<HudPart> {
    let parts = sh.host(|h| h.hud_parts())?;
    let p = parts
        .iter()
        .find(|p| p.name == name)
        .copied()
        .ok_or_else(|| {
            let names: Vec<&str> = parts.iter().map(|p| p.name).collect();
            script_error(
                lua,
                format!("hud: no part {name:?} (the parts: {})", names.join(", ")),
            )
        })?;
    if movable && !p.movable {
        return Err(script_error(
            lua,
            format!("hud: {name:?} cannot be moved or scaled"),
        ));
    }
    Ok(p)
}

/// Shows or hides the parts named (or `"all"`).
fn show(lua: &Lua, sh: &Shared, names: Variadic<String>, shown: bool) -> mlua::Result<()> {
    if names.is_empty() {
        return Err(script_error(lua, "hud: name a part, or \"all\""));
    }
    let mut list = Vec::new();
    for name in names.iter() {
        if name == "all" {
            list.extend(
                sh.host(|h| h.hud_parts())?
                    .iter()
                    .map(|p| p.name.to_string()),
            );
        } else {
            list.push(part(lua, sh, name, false)?.name.to_string());
        }
    }
    for name in list {
        let look = HudLook {
            shown,
            ..sh.hud_look(&name)
        };
        sh.set_hud_look(&name, look)?;
    }
    Ok(())
}

pub(crate) fn install(lua: &Lua, sh: &Rc<Shared>, env: &Table) -> mlua::Result<()> {
    let t = lua.create_table()?;
    let s = Rc::clone(sh);
    t.raw_set(
        "hide",
        lua.create_function(move |lua, names: Variadic<String>| show(lua, &s, names, false))?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "show",
        lua.create_function(move |lua, names: Variadic<String>| show(lua, &s, names, true))?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "shown",
        lua.create_function(move |lua, name: String| {
            let p = part(lua, &s, &name, false)?;
            Ok(s.hud_look(p.name).shown)
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "offset",
        lua.create_function(
            move |lua, (name, dx, dy): (String, Option<f64>, Option<f64>)| {
                let p = part(lua, &s, &name, true)?;
                let mut look = s.hud_look(p.name);
                if let (Some(dx), Some(dy)) = (dx, dy) {
                    if !(dx.is_finite() && dy.is_finite()) {
                        return Err(script_error(lua, "hud.offset takes numbers"));
                    }
                    look.dx = dx.clamp(-OFFSET, OFFSET);
                    look.dy = dy.clamp(-OFFSET, OFFSET);
                    s.set_hud_look(p.name, look)?;
                }
                (look.dx, look.dy).into_lua_multi(lua)
            },
        )?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "scale",
        lua.create_function(move |lua, (name, factor): (String, Option<f64>)| {
            let p = part(lua, &s, &name, true)?;
            let mut look = s.hud_look(p.name);
            if let Some(f) = factor {
                if !f.is_finite() {
                    return Err(script_error(lua, "hud.scale takes a number"));
                }
                look.scale = f.clamp(SCALE.0, SCALE.1);
                s.set_hud_look(p.name, look)?;
            }
            Ok(look.scale)
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "elements",
        lua.create_function(move |lua, ()| {
            let out = lua.create_table()?;
            for (i, p) in s.host(|h| h.hud_parts())?.iter().enumerate() {
                let look = s.hud_look(p.name);
                let e = lua.create_table()?;
                e.raw_set("name", p.name)?;
                e.raw_set("description", p.description)?;
                e.raw_set("movable", p.movable)?;
                e.raw_set("shown", look.shown)?;
                e.raw_set("scale", look.scale)?;
                out.raw_set(i + 1, e)?;
            }
            Ok(out)
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set("reset", lua.create_function(move |_, ()| s.hud_undo())?)?;
    let s = Rc::clone(sh);
    t.raw_set(
        "openMenu",
        lua.create_function(move |_, ()| s.host(|h| h.hunt_menu(Some(true))))?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "closeMenu",
        lua.create_function(move |_, ()| {
            s.host(|h| {
                let was = h.hunt_menu(None);
                h.hunt_menu(Some(false));
                was
            })
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "menuOpen",
        lua.create_function(move |_, ()| s.host(|h| h.hunt_menu(None)))?,
    )?;
    env.raw_set("hud", t)?;
    Ok(())
}
