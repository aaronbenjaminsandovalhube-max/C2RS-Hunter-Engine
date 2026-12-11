//! The hunt's API: `player`, `world`, and the Creature and SpeciesHandle
//! handles.

use std::rc::Rc;

use mlua::{
    AnyUserData, Lua, MetaMethod, MultiValue, Table, UserData, UserDataMethods, Value, Variadic,
};

use crate::host::{CreatureChange, CreatureInfo, PlayerChange, SpeciesInfo};
use crate::runtime::{script_error, Kill, Shared};

pub(crate) fn install(lua: &Lua, sh: &Rc<Shared>, env: &Table) -> mlua::Result<()> {
    env.raw_set("player", player(lua, sh)?)?;
    env.raw_set("world", world(lua, sh)?)?;
    Ok(())
}

fn shared(lua: &Lua) -> mlua::Result<Rc<Shared>> {
    lua.app_data_ref::<Rc<Shared>>()
        .map(|s| Rc::clone(&s))
        .ok_or_else(|| mlua::Error::runtime("no scripts"))
}

fn none() -> MultiValue {
    MultiValue::new()
}

fn three(lua: &Lua, v: Option<[f64; 3]>) -> mlua::Result<MultiValue> {
    use mlua::IntoLuaMulti;
    match v {
        Some([x, y, z]) => (x, y, z).into_lua_multi(lua),
        None => Ok(MultiValue::from_vec(vec![Value::Nil])),
    }
}

/// Yaw from one point to another: 0 along -z, 90 along +x.
fn yaw_to(x1: f64, z1: f64, x2: f64, z2: f64) -> f64 {
    (x2 - x1).atan2(z1 - z2).to_degrees().rem_euclid(360.0)
}

fn forward(yaw: f64) -> (f64, f64) {
    let r = yaw.to_radians();
    (r.sin(), -r.cos())
}

fn player(lua: &Lua, sh: &Rc<Shared>) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    macro_rules! read {
        ($name:literal, |$p:ident| $e:expr, $default:expr) => {{
            let s = Rc::clone(sh);
            t.raw_set(
                $name,
                lua.create_function(move |_, ()| {
                    s.host(|h| h.player().map(|$p| $e).unwrap_or($default))
                })?,
            )?;
        }};
    }
    read!("exists", |_p| true, false);
    read!("alive", |p| p.alive, false);
    read!("weapon", |p| p.weapon, -1);
    read!("yaw", |p| Some(p.yaw), None);
    read!("pitch", |p| Some(p.pitch), None);
    read!("health", |p| Some(p.health), None);
    read!("swimming", |p| p.swimming, false);
    read!("underwater", |p| p.underwater, false);
    read!("inWater", |p| p.in_water, false);
    let s = Rc::clone(sh);
    t.raw_set(
        "pos",
        lua.create_function(move |lua, ()| three(lua, s.host(|h| h.player().map(|p| p.pos))?))?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "eye",
        lua.create_function(move |lua, ()| three(lua, s.host(|h| h.player().map(|p| p.eye))?))?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "forward",
        lua.create_function(move |lua, ()| {
            use mlua::IntoLuaMulti;
            match s.host(|h| h.player())? {
                Some(p) => forward(p.yaw).into_lua_multi(lua),
                None => Ok(none()),
            }
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "maxHealth",
        lua.create_function(move |lua, set: Option<f64>| {
            if set.is_some() {
                return Err(script_error(
                    lua,
                    "player.maxHealth(n): changing it is not available in this edition yet",
                ));
            }
            s.host(|h| h.player().map_or(128.0, |p| p.max_health))
        })?,
    )?;
    let set = |name: &str, f: fn(f64) -> PlayerChange| -> mlua::Result<()> {
        let s = Rc::clone(sh);
        t.raw_set(
            name,
            lua.create_function(move |_, v: f64| s.host(move |h| h.set_player(f(v))).map(|_| ()))?,
        )
    };
    set("setYaw", PlayerChange::Yaw)?;
    set("setPitch", |v| PlayerChange::Pitch(v.clamp(-89.0, 89.0)))?;
    set("setHealth", PlayerChange::Health)?;
    let s = Rc::clone(sh);
    t.raw_set(
        "setPos",
        lua.create_function(move |lua, v: Variadic<f64>| {
            let change = match v.as_slice() {
                [x, z] => PlayerChange::Pos {
                    x: *x,
                    y: None,
                    z: *z,
                },
                [x, y, z, ..] => PlayerChange::Pos {
                    x: *x,
                    y: Some(*y),
                    z: *z,
                },
                _ => {
                    return Err(script_error(
                        lua,
                        "player.setPos(x, y, z) or player.setPos(x, z)",
                    ))
                }
            };
            s.host(move |h| h.set_player(change)).map(|_| ())
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "teleport",
        lua.create_function(move |_, (x, z): (f64, f64)| {
            s.host(move |h| h.set_player(PlayerChange::Pos { x, y: None, z }))
                .map(|_| ())
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "ammo",
        lua.create_function(move |lua, slot: Option<i64>| {
            use mlua::IntoLuaMulti;
            let p = s.host(|h| h.player())?;
            let ammo = p.and_then(|p| {
                let slot = slot.unwrap_or(p.weapon);
                usize::try_from(slot)
                    .ok()
                    .and_then(|i| p.ammo.get(i).copied().flatten())
            });
            match ammo {
                Some((left, loaded)) => (left, loaded).into_lua_multi(lua),
                None => Ok(none()),
            }
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "credits",
        lua.create_function(move |_, ()| s.host(|h| h.credits()))?,
    )?;
    Ok(t)
}

/// Which creatures `world.creatures`, `world.nearest` and `world.count`
/// take.
#[derive(Default)]
struct Filter {
    /// `Some(None)`: a species was named that the game does not have.
    species: Option<Option<usize>>,
    radius: Option<f64>,
    at: Option<(f64, f64)>,
    team: Option<i64>,
    dead: bool,
    all: bool,
}

impl Filter {
    fn read(v: Value, species: &[SpeciesInfo]) -> mlua::Result<Self> {
        Ok(match v {
            Value::Nil => Self::default(),
            Value::Table(t) => {
                let x: Option<f64> = t.get("x")?;
                let z: Option<f64> = t.get("z")?;
                Self {
                    species: match t.get::<Value>("species")? {
                        Value::Nil => None,
                        s => Some(resolve(&s, species)),
                    },
                    radius: t.get("radius")?,
                    at: x.zip(z),
                    team: t.get("team")?,
                    dead: t.get::<Option<bool>>("dead")?.unwrap_or(false),
                    all: t.get::<Option<bool>>("all")?.unwrap_or(false),
                }
            }
            other => Self {
                species: Some(resolve(&other, species)),
                ..Self::default()
            },
        })
    }

    /// The matching creatures, nearest first (from `at`, else `hunter`).
    fn apply(&self, list: Vec<CreatureInfo>, hunter: Option<(f64, f64)>) -> Vec<CreatureInfo> {
        let from = self.at.or(hunter);
        let dist = |c: &CreatureInfo| from.map(|(x, z)| (c.pos[0] - x).hypot(c.pos[2] - z));
        let mut out: Vec<(Option<f64>, CreatureInfo)> = list
            .into_iter()
            .filter(|c| self.all || c.alive != self.dead)
            .filter(|c| self.species.is_none_or(|s| s == Some(c.species)))
            .filter(|_| self.team.is_none_or(|t| t == 0))
            .map(|c| (dist(&c), c))
            .filter(|(d, _)| match (self.radius, d) {
                (Some(r), Some(d)) => *d <= r,
                _ => true,
            })
            .collect();
        if from.is_some() {
            out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        }
        out.into_iter().map(|(_, c)| c).collect()
    }
}

/// A species named by id (namespaced or bare, any case), name, type
/// number or handle.
fn resolve(v: &Value, species: &[SpeciesInfo]) -> Option<usize> {
    match v {
        Value::Integer(n) => species.iter().position(|s| s.kind == *n),
        Value::Number(n) => species.iter().position(|s| s.kind as f64 == *n),
        Value::String(s) => {
            let want = s.to_string_lossy().to_ascii_lowercase();
            species
                .iter()
                .position(|s| s.id.eq_ignore_ascii_case(&want))
                .or_else(|| {
                    species.iter().position(|s| {
                        s.id.rsplit(':')
                            .next()
                            .is_some_and(|b| b.eq_ignore_ascii_case(&want))
                    })
                })
                .or_else(|| {
                    species
                        .iter()
                        .position(|s| s.name.eq_ignore_ascii_case(&want))
                })
        }
        Value::UserData(u) => u.borrow::<SpeciesRef>().ok().map(|s| s.0),
        _ => None,
    }
}

fn world(lua: &Lua, sh: &Rc<Shared>) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    let s = Rc::clone(sh);
    t.raw_set(
        "spawn",
        lua.create_function(
            move |lua, (species, x, z, yaw): (Value, f64, f64, Option<f64>)| {
                spawn(lua, &s, species, move |h| {
                    let yaw = yaw.or_else(|| h.player().map(|p| yaw_to(x, z, p.pos[0], p.pos[2])));
                    Some((x, z, yaw.unwrap_or(0.0)))
                })
            },
        )?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "spawnNear",
        lua.create_function(move |lua, (species, distance): (Value, Option<f64>)| {
            let d = distance.unwrap_or(1500.0);
            spawn(lua, &s, species, move |h| {
                let p = h.player()?;
                let (fx, fz) = forward(p.yaw);
                let (x, z) = (p.pos[0] + fx * d, p.pos[2] + fz * d);
                Some((x, z, yaw_to(x, z, p.pos[0], p.pos[2])))
            })
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "inFront",
        lua.create_function(move |lua, distance: Option<f64>| {
            let d = distance.unwrap_or(1000.0);
            let at = s.host(move |h| {
                let p = h.player()?;
                let (fx, fz) = forward(p.yaw);
                let (x, z) = (p.pos[0] + fx * d, p.pos[2] + fz * d);
                Some([x, h.ground(x, z)?, z])
            })?;
            three(lua, at)
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "creatures",
        lua.create_function(move |lua, filter: Value| {
            let found = find(&s, filter)?;
            lua.create_sequence_from(
                found
                    .iter()
                    .map(|c| handle(lua, &s, c.id))
                    .collect::<mlua::Result<Vec<_>>>()?,
            )
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "nearest",
        lua.create_function(move |lua, filter: Value| {
            find(&s, filter)?
                .first()
                .map(|c| handle(lua, &s, c.id))
                .transpose()
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "count",
        lua.create_function(move |_, filter: Value| Ok(find(&s, filter)?.len()))?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "get",
        lua.create_function(move |lua, index: i64| {
            let id = s.host(move |h| {
                let i = usize::try_from(index).ok()?;
                h.creatures().get(i).map(|c| c.id)
            })?;
            id.map(|id| handle(lua, &s, id)).transpose()
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "byId",
        lua.create_function(move |lua, id: i64| {
            let Ok(id) = u32::try_from(id) else {
                return Ok(None);
            };
            let exists = s.host(move |h| h.creature(id).is_some())?;
            exists.then(|| handle(lua, &s, id)).transpose()
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "killAll",
        lua.create_function(move |lua, ()| {
            let living: Vec<u32> = s.host(|h| {
                h.creatures()
                    .iter()
                    .filter(|c| c.alive)
                    .map(|c| c.id)
                    .collect()
            })?;
            for id in living {
                kill(lua, &s, id)?;
            }
            Ok(())
        })?,
    )?;
    for (name, dead) in [("removeAll", false), ("clearBodies", true)] {
        let s = Rc::clone(sh);
        t.raw_set(
            name,
            lua.create_function(move |_, ()| {
                s.host(move |h| {
                    let ids: Vec<u32> = h
                        .creatures()
                        .iter()
                        .filter(|c| c.alive != dead)
                        .map(|c| c.id)
                        .collect();
                    for id in ids {
                        h.change_creature(id, CreatureChange::Remove);
                    }
                })
            })?,
        )?;
    }
    let s = Rc::clone(sh);
    t.raw_set(
        "ground",
        lua.create_function(move |_, (x, z): (f64, f64)| s.host(move |h| h.ground(x, z)))?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "water",
        lua.create_function(move |_, (x, z): (f64, f64)| s.host(move |h| h.water(x, z)))?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "slope",
        lua.create_function(move |_, (x, z): (f64, f64)| {
            s.host(move |h| {
                let d = 128.0;
                let dx = h.ground(x + d, z)? - h.ground(x - d, z)?;
                let dz = h.ground(x, z + d)? - h.ground(x, z - d)?;
                Some(dx.hypot(dz) / (2.0 * d))
            })
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "nearWater",
        lua.create_function(move |_, (x, z, radius): (f64, f64, Option<f64>)| {
            let r = radius.unwrap_or(1024.0).max(0.0);
            s.host(move |h| {
                let steps = (r / 256.0).ceil() as i64;
                (-steps..=steps).any(|i| {
                    (-steps..=steps).any(|j| {
                        let (dx, dz) = (i as f64 * 256.0, j as f64 * 256.0);
                        dx.hypot(dz) <= r && h.water(x + dx, z + dz).is_some()
                    })
                })
            })
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "time",
        lua.create_function(move |_, ()| s.host(|h| h.time_of_day()))?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "species",
        lua.create_function(move |lua, id: Value| {
            let list = s.host(|h| h.species())?;
            if !id.is_nil() {
                return Ok(match resolve(&id, &list) {
                    Some(i) => Value::UserData(lua.create_userdata(SpeciesRef(i))?),
                    None => Value::Nil,
                });
            }
            let out = lua.create_table()?;
            for (i, sp) in list.iter().enumerate() {
                let e = lua.create_table()?;
                e.raw_set("id", sp.id.as_str())?;
                e.raw_set("type", sp.kind)?;
                e.raw_set("name", sp.name.as_str())?;
                e.raw_set("predator", sp.predator)?;
                e.raw_set("loaded", sp.loaded)?;
                out.raw_set(i + 1, e)?;
            }
            Ok(Value::Table(out))
        })?,
    )?;
    Ok(t)
}

fn find(sh: &Shared, filter: Value) -> mlua::Result<Vec<CreatureInfo>> {
    let (list, species, hunter) = sh.host(|h| {
        (
            h.creatures(),
            h.species(),
            h.player().map(|p| (p.pos[0], p.pos[2])),
        )
    })?;
    Ok(Filter::read(filter, &species)?.apply(list, hunter))
}

/// `world.spawn` and `world.spawnNear`: `place` picks the spot and heading
/// (`None`: nowhere, outside a hunt).
fn spawn(
    lua: &Lua,
    sh: &Rc<Shared>,
    species: Value,
    place: impl FnOnce(&dyn crate::Host) -> Option<(f64, f64, f64)> + 'static,
) -> mlua::Result<Option<AnyUserData>> {
    if sh.setup.get() {
        return Ok(None);
    }
    let list = sh.host(|h| h.species())?;
    let Some(i) = resolve(&species, &list) else {
        return Err(script_error(lua, format!("no species {}", show(&species))));
    };
    let id = sh.host(move |h| {
        let (x, z, yaw) = place(h)?;
        h.spawn(i, x, z, yaw)
    })?;
    let Some(id) = id else {
        return Ok(None);
    };
    let c = handle(lua, sh, id)?;
    if sh.has("spawn") {
        let e = lua.create_table()?;
        e.raw_set("creature", &c)?;
        sh.emit("spawn", &e)?;
    }
    Ok(Some(c))
}

fn show(v: &Value) -> String {
    match v {
        Value::String(s) => format!("{:?}", s.to_string_lossy()),
        other => format!("{other:?}"),
    }
}

/// The handle of creature `id` (the same object each time this hunt).
pub(crate) fn handle(lua: &Lua, sh: &Shared, id: u32) -> mlua::Result<AnyUserData> {
    if let Some(u) = sh.handles.borrow().get(&id) {
        return Ok(u.clone());
    }
    let u = lua.create_userdata(CreatureRef {
        id,
        hunt: sh.hunt.get(),
    })?;
    sh.handles.borrow_mut().insert(id, u.clone());
    Ok(u)
}

pub(crate) fn emit_kill(lua: &Lua, sh: &Shared, k: &Kill) {
    let r = (|| -> mlua::Result<()> {
        let e = lua.create_table()?;
        e.raw_set("creature", handle(lua, sh, k.id)?)?;
        if let Some(killer) = k.killer {
            e.raw_set("killer", handle(lua, sh, killer)?)?;
        }
        e.raw_set("byHunter", k.by_hunter)?;
        e.raw_set("tranquilized", k.tranquilized)?;
        sh.emit("kill", &e)
    })();
    if let Err(e) = r {
        tracing::warn!("scripts: kill: {}", crate::runtime::describe(&e));
    }
}

/// `c:kill()`: it dies, and `kill` fires (no killer).
fn kill(lua: &Lua, sh: &Shared, id: u32) -> mlua::Result<bool> {
    let done = sh.host(move |h| h.change_creature(id, CreatureChange::Kill))?;
    if done && sh.has("kill") {
        emit_kill(
            lua,
            sh,
            &Kill {
                id,
                ..Kill::default()
            },
        );
    }
    Ok(done)
}

/// A creature handle (`Creature` in the API).
pub(crate) struct CreatureRef {
    id: u32,
    hunt: u32,
}

impl CreatureRef {
    /// The creature, or the error a stale handle raises.
    fn get(&self, lua: &Lua, sh: &Shared) -> mlua::Result<CreatureInfo> {
        let id = self.id;
        let c = if self.hunt == sh.hunt.get() {
            sh.host(move |h| h.creature(id))?
        } else {
            None
        };
        c.ok_or_else(|| script_error(lua, format!("creature #{id} no longer exists")))
    }

    fn change(&self, lua: &Lua, sh: &Shared, change: CreatureChange) -> mlua::Result<bool> {
        self.get(lua, sh)?;
        let id = self.id;
        sh.host(move |h| h.change_creature(id, change))
    }
}

impl UserData for CreatureRef {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |lua, this, key: String| {
            let sh = shared(lua)?;
            if key == "valid" {
                let id = this.id;
                return Ok(Value::Boolean(
                    this.hunt == sh.hunt.get() && sh.host(move |h| h.creature(id).is_some())?,
                ));
            }
            let c = this.get(lua, &sh)?;
            let sp_index = c.species;
            let (sp, hunter) =
                sh.host(move |h| (h.species_at(sp_index), h.player().map(|p| p.pos)))?;
            let sp = sp.unwrap_or_default();
            Ok(match key.as_str() {
                "index" => Value::Integer(c.index as i64),
                "id" => Value::Integer(i64::from(c.id)),
                "alive" => Value::Boolean(c.alive),
                "type" => Value::Integer(sp.kind),
                "species" => Value::String(lua.create_string(&sp.id)?),
                "name" => Value::String(lua.create_string(&sp.name)?),
                "x" => Value::Number(c.pos[0]),
                "y" => Value::Number(c.pos[1]),
                "z" => Value::Number(c.pos[2]),
                "yaw" => Value::Number(c.yaw),
                "health" => Value::Number(c.health),
                "maxHealth" => Value::Number(c.max_health),
                "scale" => Value::Number(c.scale),
                "anim" => Value::Integer(c.anim),
                "animTime" => Value::Number(c.anim_time),
                "animCount" => Value::Integer(c.anim_count),
                "distance" => hunter.map_or(Value::Nil, |p| {
                    Value::Number((c.pos[0] - p[0]).hypot(c.pos[2] - p[2]))
                }),
                "team" => Value::Integer(0),
                "state" => Value::Integer(c.state),
                "afraid" => Value::Number(c.afraid),
                "targetX" => Value::Number(c.target.0),
                "targetZ" => Value::Number(c.target.1),
                "ai" => Value::Boolean(true),
                "predator" => Value::Boolean(sp.predator),
                "huntable" => Value::Boolean(sp.huntable),
                "dangerous" => Value::Boolean(sp.dangerous),
                "flyer" => Value::Boolean(sp.flyer),
                "swimming" => Value::Boolean(c.swimming),
                "bleeding" => Value::Number(c.bleeding),
                "data" => {
                    let mut data = sh.data.borrow_mut();
                    let t = match data.get(&c.id) {
                        Some(t) => t.clone(),
                        None => {
                            let t = lua.create_table()?;
                            data.insert(c.id, t.clone());
                            t
                        }
                    };
                    Value::Table(t)
                }
                _ => Value::Nil,
            })
        });
        methods.add_meta_method(
            MetaMethod::NewIndex,
            |lua, this, (key, value): (String, Value)| {
                let sh = shared(lua)?;
                let c = this.get(lua, &sh)?;
                let num = || -> mlua::Result<f64> {
                    match &value {
                        Value::Integer(i) => Ok(*i as f64),
                        Value::Number(n) => Ok(*n),
                        other => Err(script_error(
                            lua,
                            format!("c.{key} takes a number, not a {}", other.type_name()),
                        )),
                    }
                };
                let change = match key.as_str() {
                    "x" => CreatureChange::Pos {
                        x: num()?,
                        y: Some(c.pos[1]),
                        z: c.pos[2],
                    },
                    "y" => CreatureChange::Pos {
                        x: c.pos[0],
                        y: Some(num()?),
                        z: c.pos[2],
                    },
                    "z" => CreatureChange::Pos {
                        x: c.pos[0],
                        y: Some(c.pos[1]),
                        z: num()?,
                    },
                    "yaw" => CreatureChange::Yaw(num()?.rem_euclid(360.0)),
                    "health" if num()? <= 0.0 => {
                        if c.alive {
                            kill(lua, &sh, c.id)?;
                        }
                        return Ok(());
                    }
                    "health" => CreatureChange::Health(num()?),
                    "scale" => CreatureChange::Scale(num()?.max(0.01)),
                    "state" => CreatureChange::State(num()? as i64),
                    "afraid" => CreatureChange::Afraid(num()?.max(0.0)),
                    "targetX" => CreatureChange::Target {
                        x: num()?,
                        z: c.target.1,
                    },
                    "targetZ" => CreatureChange::Target {
                        x: c.target.0,
                        z: num()?,
                    },
                    "data" => {
                        match value {
                            Value::Table(t) => {
                                sh.data.borrow_mut().insert(c.id, t);
                            }
                            Value::Nil => {
                                sh.data.borrow_mut().remove(&c.id);
                            }
                            _ => return Err(script_error(lua, "c.data takes a table")),
                        }
                        return Ok(());
                    }
                    _ => {
                        return Err(script_error(
                            lua,
                            format!("c.{key} cannot be changed in this edition yet"),
                        ))
                    }
                };
                this.change(lua, &sh, change)?;
                Ok(())
            },
        );
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: Value| {
            Ok(match other {
                Value::UserData(u) => u.borrow::<CreatureRef>().is_ok_and(|o| o.id == this.id),
                _ => false,
            })
        });
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| {
            Ok(format!("Creature #{}", this.id))
        });
        methods.add_method("kill", |lua, this, ()| {
            let sh = shared(lua)?;
            let c = this.get(lua, &sh)?;
            if !c.alive {
                return Ok(false);
            }
            kill(lua, &sh, this.id)
        });
        methods.add_method("remove", |lua, this, ()| {
            let sh = shared(lua)?;
            this.change(lua, &sh, CreatureChange::Remove)
        });
        methods.add_method(
            "teleport",
            |lua, this, (x, z, y): (f64, f64, Option<f64>)| {
                let sh = shared(lua)?;
                this.change(lua, &sh, CreatureChange::Pos { x, y, z })
                    .map(|_| ())
            },
        );
        methods.add_method("face", |lua, this, (x, z): (f64, f64)| {
            let sh = shared(lua)?;
            let c = this.get(lua, &sh)?;
            this.change(
                lua,
                &sh,
                CreatureChange::Yaw(yaw_to(c.pos[0], c.pos[2], x, z)),
            )
            .map(|_| ())
        });
        methods.add_method("pos", |lua, this, ()| {
            let sh = shared(lua)?;
            let c = this.get(lua, &sh)?;
            Ok((c.pos[0], c.pos[1], c.pos[2]))
        });
        methods.add_method(
            "distanceTo",
            |lua, this, (other, z): (Value, Option<f64>)| {
                let sh = shared(lua)?;
                let c = this.get(lua, &sh)?;
                let (x, z) = match (&other, z) {
                    (Value::UserData(u), _) => {
                        let o = u.borrow::<CreatureRef>()?.get(lua, &sh)?;
                        (o.pos[0], o.pos[2])
                    }
                    (Value::Integer(x), Some(z)) => (*x as f64, z),
                    (Value::Number(x), Some(z)) => (*x, z),
                    _ => {
                        return Err(script_error(
                            lua,
                            "c:distanceTo(other) or c:distanceTo(x, z)",
                        ))
                    }
                };
                Ok((c.pos[0] - x).hypot(c.pos[2] - z))
            },
        );
        methods.add_method("nearby", |lua, this, (radius, filter): (f64, Value)| {
            let sh = shared(lua)?;
            let c = this.get(lua, &sh)?;
            let (list, species) = sh.host(|h| (h.creatures(), h.species()))?;
            let mut f = Filter::read(filter, &species)?;
            f.radius = Some(radius);
            f.at = Some((c.pos[0], c.pos[2]));
            let found: Vec<AnyUserData> = f
                .apply(list, None)
                .iter()
                .filter(|o| o.id != c.id)
                .map(|o| handle(lua, &sh, o.id))
                .collect::<mlua::Result<_>>()?;
            lua.create_sequence_from(found)
        });
    }
}

/// A species handle (`SpeciesHandle`): read-only in this edition so far.
pub(crate) struct SpeciesRef(usize);

impl UserData for SpeciesRef {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |lua, this, key: String| {
            let sh = shared(lua)?;
            let i = this.0;
            let Some(sp) = sh.host(move |h| h.species_at(i))? else {
                return Ok(Value::Nil);
            };
            Ok(match key.as_str() {
                "id" => Value::String(lua.create_string(&sp.id)?),
                "type" => Value::Integer(sp.kind),
                "name" => Value::String(lua.create_string(&sp.name)?),
                "loaded" => Value::Boolean(sp.loaded),
                "predator" => Value::Boolean(sp.predator),
                "huntable" => Value::Boolean(sp.huntable),
                "dangerous" => Value::Boolean(sp.dangerous),
                "flyer" => Value::Boolean(sp.flyer),
                "health" => Value::Number(sp.health),
                "animCount" => Value::Integer(sp.anim_count),
                "soundCount" => Value::Integer(sp.sound_count),
                _ => Value::Nil,
            })
        });
        methods.add_meta_method(
            MetaMethod::NewIndex,
            |lua, _, (key, _): (String, Value)| -> mlua::Result<()> {
                Err(script_error(
                    lua,
                    format!("species.{key} cannot be changed in this edition yet"),
                ))
            },
        );
        methods.add_meta_method(MetaMethod::Eq, |_, this, other: Value| {
            Ok(match other {
                Value::UserData(u) => u.borrow::<SpeciesRef>().is_ok_and(|o| o.0 == this.0),
                _ => false,
            })
        });
        methods.add_meta_method(MetaMethod::ToString, |lua, this, ()| {
            let sh = shared(lua)?;
            let i = this.0;
            let id = sh.host(move |h| h.species_at(i).map(|s| s.id))?;
            Ok(format!("Species {}", id.unwrap_or_default()))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_convention() {
        assert!((yaw_to(0.0, 0.0, 0.0, -1.0) - 0.0).abs() < 1e-9);
        assert!((yaw_to(0.0, 0.0, 1.0, 0.0) - 90.0).abs() < 1e-9);
        assert!((yaw_to(0.0, 0.0, 0.0, 1.0) - 180.0).abs() < 1e-9);
        assert!((yaw_to(0.0, 0.0, -1.0, 0.0) - 270.0).abs() < 1e-9);
        let (x, z) = forward(90.0);
        assert!((x - 1.0).abs() < 1e-9 && z.abs() < 1e-9);
    }
}
