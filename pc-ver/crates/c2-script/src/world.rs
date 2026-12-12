//! The hunt's API: `player`, `world`, and the Creature and SpeciesHandle
//! handles.

use std::rc::Rc;

use mlua::{
    AnyUserData, Lua, MetaMethod, MultiValue, Table, UserData, UserDataMethods, Value, Variadic,
};

use crate::host::{
    CreatureChange, CreatureInfo, PlayerChange, SpeciesChange, SpeciesInfo, TickEvent,
};
use crate::runtime::{script_error, Kill, Shared};

/// The most health a script may give the hunter (`player.maxHealth`) or a
/// species: the game counts health in whole numbers (the hunter's in
/// thousandths), and its sums must stay in range.
pub(crate) const MAX_HEALTH: f64 = 1_000_000.0;
/// The largest `scaleMin` and `scaleRange` (in thousandths in the game).
pub(crate) const MAX_SCALE: f64 = 100.0;

pub(crate) fn install(lua: &Lua, sh: &Rc<Shared>, env: &Table) -> mlua::Result<()> {
    env.raw_set("player", player(lua, sh)?)?;
    env.raw_set("world", world(lua, sh)?)?;
    Ok(())
}

pub(crate) fn shared(lua: &Lua) -> mlua::Result<Rc<Shared>> {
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
            if let Some(n) = set {
                if !(n.is_finite() && n > 0.0) {
                    return Err(script_error(lua, "player.maxHealth(n): n above 0"));
                }
                s.host(move |h| h.set_max_health(n.min(MAX_HEALTH)))?;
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
    let s = Rc::clone(sh);
    t.raw_set(
        "addCredits",
        lua.create_function(move |_, n: i64| {
            // false: no credits to add to here (over a hunt's settings).
            s.host(move |h| {
                h.add_credits(n)
                    .map_or(Value::Boolean(false), Value::Integer)
            })
        })?,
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
            .filter(|c| self.team.is_none_or(|t| t == c.team))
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
pub(crate) fn resolve(v: &Value, species: &[SpeciesInfo]) -> Option<usize> {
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
    for (name, toggle) in [
        (
            "fights",
            (|h, on| h.fights(on)) as fn(&mut dyn crate::Host, Option<bool>) -> bool,
        ),
        ("god", |h, on| h.god(on)),
    ] {
        let s = Rc::clone(sh);
        t.raw_set(
            name,
            lua.create_function(move |_, on: Option<bool>| s.host(move |h| toggle(h, on)))?,
        )?;
    }
    let s = Rc::clone(sh);
    t.raw_set(
        "clearTeams",
        lua.create_function(move |_, ()| {
            s.host(|h| {
                let ids: Vec<u32> = h
                    .creatures()
                    .iter()
                    .filter(|c| c.team != 0)
                    .map(|c| c.id)
                    .collect();
                for id in ids {
                    h.change_creature(id, CreatureChange::Team(0));
                }
            })
        })?,
    )?;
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

/// Fires a moment of the hunt's tick ([`crate::Runtime::hook`]) and reads
/// its writable fields back; whether a handler cancelled it.
pub(crate) fn emit_tick(lua: &Lua, sh: &Shared, ev: &mut TickEvent) -> bool {
    let r = (|| -> mlua::Result<bool> {
        let e = lua.create_table()?;
        match &*ev {
            TickEvent::Shot { weapon } => e.raw_set("weapon", *weapon)?,
            TickEvent::Hit {
                creature,
                weapon,
                damage,
                mortal,
            } => {
                e.raw_set("creature", handle(lua, sh, *creature)?)?;
                e.raw_set("weapon", *weapon)?;
                e.raw_set("damage", *damage)?;
                e.raw_set("mortal", *mortal)?;
            }
            TickEvent::CreatureDamage {
                creature,
                attacker,
                damage,
            } => {
                e.raw_set("creature", handle(lua, sh, *creature)?)?;
                e.raw_set("attacker", handle(lua, sh, *attacker)?)?;
                e.raw_set("damage", *damage)?;
            }
            TickEvent::PlayerDamage { amount, cause } => {
                e.raw_set("amount", *amount)?;
                e.raw_set("cause", *cause)?;
            }
            TickEvent::PlayerDeath { killer } => {
                if let Some(k) = killer {
                    e.raw_set("killer", handle(lua, sh, *k)?)?;
                }
                let cause = if killer.is_some() {
                    "creature"
                } else {
                    "environment"
                };
                e.raw_set("cause", cause)?;
            }
            TickEvent::WeaponChange { from, to } => {
                e.raw_set("from", *from)?;
                e.raw_set("to", *to)?;
            }
            TickEvent::Trophy { creature, points } => {
                e.raw_set("creature", handle(lua, sh, *creature)?)?;
                e.raw_set("points", *points)?;
            }
            TickEvent::Call { species } => e.raw_set("species", species.as_str())?,
            TickEvent::Noise { pos, radius } => {
                e.raw_set("x", pos[0])?;
                e.raw_set("y", pos[1])?;
                e.raw_set("z", pos[2])?;
                e.raw_set("radius", *radius)?;
            }
        }
        sh.emit(ev.name(), &e)?;
        let number = |key: &str| -> mlua::Result<Option<f64>> {
            Ok(match e.raw_get::<Value>(key)? {
                Value::Integer(i) => Some(i as f64),
                Value::Number(n) if n.is_finite() => Some(n),
                _ => None,
            })
        };
        match ev {
            TickEvent::Hit { damage, .. } | TickEvent::CreatureDamage { damage, .. } => {
                if let Some(d) = number("damage")? {
                    *damage = d.max(0.0);
                }
            }
            TickEvent::PlayerDamage { amount, .. } => {
                if let Some(a) = number("amount")? {
                    *amount = a.max(0.0);
                }
            }
            TickEvent::Trophy { points, .. } => {
                if let Some(p) = number("points")? {
                    *points = p.round() as i64;
                }
            }
            TickEvent::Noise { radius, .. } => {
                if let Some(r) = number("radius")? {
                    *radius = r.max(0.0);
                }
            }
            _ => {}
        }
        let cancellable = !matches!(ev, TickEvent::Shot { .. } | TickEvent::Trophy { .. });
        Ok(cancellable && matches!(e.raw_get::<Value>("cancelled")?, Value::Boolean(true)))
    })();
    r.unwrap_or_else(|e| {
        tracing::warn!("scripts: {}: {}", ev.name(), crate::runtime::describe(&e));
        false
    })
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
                "team" => Value::Integer(c.team),
                "pitch" => Value::Number(c.pitch),
                "roll" => Value::Number(c.roll),
                "targetYaw" => Value::Number(c.target_yaw),
                "velocity" => Value::Number(c.velocity),
                "turnRate" => Value::Number(c.turn_rate),
                "stuck" => Value::Integer(c.stuck),
                "targetTime" => Value::Number(c.target_time),
                "animLength" => Value::Number(c.anim_length),
                "blend" => {
                    let (anim, time, t) = c.blend;
                    let b = lua.create_table()?;
                    b.raw_set("anim", anim)?;
                    b.raw_set("time", time)?;
                    b.raw_set("t", t)?;
                    b.raw_set("active", t < 0.25)?;
                    Value::Table(b)
                }
                "skid" => {
                    let (time, x, z) = c.skid;
                    let b = lua.create_table()?;
                    b.raw_set("time", time)?;
                    b.raw_set("x", x)?;
                    b.raw_set("z", z)?;
                    Value::Table(b)
                }
                "alerted" => Value::Boolean(c.alerted),
                "huntingPlayer" => Value::Boolean(c.hunting_player),
                "target" => match c.chasing {
                    Some(id) => Value::UserData(handle(lua, &sh, id)?),
                    None => Value::Nil,
                },
                "chaser" => {
                    let (me, at) = (c.id, (c.pos[0], c.pos[2]));
                    let chaser = sh.host(move |h| {
                        h.creatures()
                            .into_iter()
                            .filter(|o| o.alive && o.chasing == Some(me))
                            .min_by(|a, b| {
                                let d = |o: &CreatureInfo| (o.pos[0] - at.0).hypot(o.pos[2] - at.1);
                                d(a).total_cmp(&d(b))
                            })
                            .map(|o| o.id)
                    })?;
                    match chaser {
                        Some(id) => Value::UserData(handle(lua, &sh, id)?),
                        None => Value::Nil,
                    }
                }
                "attacking" => Value::Boolean(c.attacking),
                "fleeing" => Value::Boolean(c.fleeing),
                "kills" => Value::Integer(c.kills),
                "damageDealt" => Value::Number(c.damage_dealt),
                "damageTaken" => Value::Number(c.damage_taken),
                "armor" => Value::Number(c.armor),
                "canKillHunter" => Value::Boolean(c.can_kill_hunter),
                "mood" => Value::String(lua.create_string(mood(&c, sp.predator))?),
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
                    "anim" => CreatureChange::Anim(num()? as i64),
                    "animTime" => CreatureChange::AnimTime(num()?.max(0.0)),
                    "targetTime" => CreatureChange::TargetTime(num()?.max(0.0)),
                    "team" => CreatureChange::Team(num()?.clamp(0.0, 255.0) as i64),
                    "armor" => CreatureChange::Armor(num()?.max(0.0)),
                    "canKillHunter" => match value {
                        Value::Boolean(b) => CreatureChange::CanKillHunter(b),
                        _ => return Err(script_error(lua, "c.canKillHunter takes a boolean")),
                    },
                    "target" => CreatureChange::Chase(match &value {
                        Value::Nil => None,
                        Value::UserData(u) => {
                            let t = u.borrow::<CreatureRef>()?.get(lua, &sh)?.id;
                            if t == c.id {
                                return Err(script_error(
                                    lua,
                                    "c.target cannot be the creature itself",
                                ));
                            }
                            Some(t)
                        }
                        _ => return Err(script_error(lua, "c.target takes a creature or nil")),
                    }),
                    "mood" => match &value {
                        Value::String(m) => match &*m.to_str()? {
                            "calm" => CreatureChange::Calm,
                            "alert" | "hunt" | "flee" => CreatureChange::Alert(60.0),
                            other => {
                                return Err(script_error(
                                    lua,
                                    format!("c.mood cannot be {other:?} in this edition"),
                                ))
                            }
                        },
                        _ => return Err(script_error(lua, "c.mood takes a string")),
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
        methods.add_method("move", |lua, this, (distance, yaw): (f64, Option<f64>)| {
            let sh = shared(lua)?;
            let c = this.get(lua, &sh)?;
            let (fx, fz) = forward(yaw.unwrap_or(c.yaw));
            let (x, z) = (c.pos[0] + fx * distance, c.pos[2] + fz * distance);
            this.change(lua, &sh, CreatureChange::Pos { x, y: None, z })
                .map(|_| ())
        });
        methods.add_method("alert", |lua, this, seconds: Option<f64>| {
            let sh = shared(lua)?;
            let s = seconds.unwrap_or(20.0).max(0.0);
            this.change(lua, &sh, CreatureChange::Alert(s)).map(|_| ())
        });
        methods.add_method("hurt", |lua, this, (amount, opts): (f64, Option<Table>)| {
            let sh = shared(lua)?;
            let c = this.get(lua, &sh)?;
            if !c.alive {
                return Ok(0.0);
            }
            let flag = |key: &str, default: bool| -> mlua::Result<bool> {
                Ok(match &opts {
                    Some(t) => t.get::<Option<bool>>(key)?.unwrap_or(default),
                    None => default,
                })
            };
            let damage = amount.max(0.0) * c.armor;
            let change = CreatureChange::Hurt {
                damage,
                calm: flag("calm", false)?,
                bleed: flag("bleed", true)?,
                by_hunter: flag("byHunter", false)?,
            };
            this.change(lua, &sh, change)?;
            // The game rounds the damage: whether it died is the game's word.
            let id = c.id;
            let died = sh.host(move |h| h.creature(id).is_some_and(|c| !c.alive))?;
            if died && sh.has("kill") {
                let killer = match &opts {
                    Some(t) => match t.get::<Value>("attacker")? {
                        Value::UserData(u) => Some(u.borrow::<CreatureRef>()?.id),
                        _ => None,
                    },
                    None => None,
                };
                let by_hunter = flag("byHunter", false)?;
                emit_kill(
                    lua,
                    &sh,
                    &Kill {
                        id: c.id,
                        killer,
                        by_hunter,
                        tranquilized: false,
                    },
                );
            }
            Ok(damage)
        });
        methods.add_method("die", |lua, this, opts: Option<Table>| {
            let sh = shared(lua)?;
            let c = this.get(lua, &sh)?;
            if !c.alive {
                return Ok(false);
            }
            let (killer, by_hunter) = match &opts {
                Some(t) => (
                    match t.get::<Value>("killer")? {
                        Value::UserData(u) => Some(u.borrow::<CreatureRef>()?.id),
                        _ => None,
                    },
                    t.get::<Option<bool>>("byHunter")?.unwrap_or(false)
                        || t.get::<Option<bool>>("trophy")?.unwrap_or(false),
                ),
                None => (None, false),
            };
            let change = if by_hunter {
                CreatureChange::DieByHunter
            } else {
                CreatureChange::Kill
            };
            let done = this.change(lua, &sh, change)?;
            if done && sh.has("kill") {
                emit_kill(
                    lua,
                    &sh,
                    &Kill {
                        id: c.id,
                        killer,
                        by_hunter,
                        tranquilized: false,
                    },
                );
            }
            Ok(done)
        });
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

/// `c.mood`: what it is up to as far as the hunter is concerned.
fn mood(c: &CreatureInfo, predator: bool) -> &'static str {
    if !c.alive {
        "dead"
    } else if c.hunting_player {
        "hunt"
    } else if c.fleeing || (c.afraid > 0.0 && !predator) {
        "flee"
    } else if c.alerted {
        "alert"
    } else {
        "calm"
    }
}

/// A species handle (`SpeciesHandle`). Writes last for the session (until
/// the scripts unload): later hunts keep them.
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
                "mass" => Value::Number(sp.mass),
                "size" => Value::Number(sp.size),
                "radius" => Value::Number(sp.radius),
                "score" => Value::Number(sp.score),
                "smell" => Value::Number(sp.smell),
                "sight" => Value::Number(sp.sight),
                "hearing" => Value::Number(sp.hearing),
                "scaleMin" => Value::Number(sp.scale_min),
                "scaleRange" => Value::Number(sp.scale_range),
                "flags" => Value::Integer(
                    i64::from(sp.huntable)
                        | i64::from(sp.dangerous) << 1
                        | i64::from(sp.flyer) << 2,
                ),
                "radar" => sp.radar.map_or(Value::Nil, Value::Boolean),
                "scannable" => Value::Boolean(sp.scannable),
                _ => Value::Nil,
            })
        });
        methods.add_meta_method(
            MetaMethod::NewIndex,
            |lua, this, (key, value): (String, Value)| -> mlua::Result<()> {
                let sh = shared(lua)?;
                let i = this.0;
                let Some(sp) = sh.host(move |h| h.species_at(i))? else {
                    return Ok(());
                };
                let num = || -> mlua::Result<f64> {
                    match &value {
                        Value::Integer(n) => Ok(*n as f64),
                        Value::Number(n) if n.is_finite() => Ok(*n),
                        other => Err(script_error(
                            lua,
                            format!("species.{key} takes a number, not {other:?}"),
                        )),
                    }
                };
                let flag = |want: bool, what: &str| -> mlua::Result<()> {
                    match what {
                        "huntable" if want != sp.huntable => Err(script_error(
                            lua,
                            "species.huntable follows the species' AI in this edition",
                        )),
                        "flyer" if want != sp.flyer => Err(script_error(
                            lua,
                            "species.flyer follows the species' AI in this edition",
                        )),
                        _ => Ok(()),
                    }
                };
                let change = match key.as_str() {
                    "health" => SpeciesChange::Health(num()?.clamp(1.0, MAX_HEALTH)),
                    "mass" => SpeciesChange::Mass(num()?.max(0.0)),
                    "size" => SpeciesChange::Size(num()?.max(0.0)),
                    "radius" => SpeciesChange::Radius(num()?.max(0.0)),
                    "score" => SpeciesChange::Score(num()?),
                    "smell" => SpeciesChange::Smell(num()?.max(0.01)),
                    "sight" => SpeciesChange::Sight(num()?.max(0.01)),
                    "hearing" => SpeciesChange::Hearing(num()?.max(0.0)),
                    "scaleMin" => SpeciesChange::ScaleMin(num()?.clamp(0.01, MAX_SCALE)),
                    "scaleRange" => SpeciesChange::ScaleRange(num()?.clamp(0.0, MAX_SCALE)),
                    "dangerous" | "huntable" | "flyer" => {
                        let Value::Boolean(b) = value else {
                            return Err(script_error(
                                lua,
                                format!("species.{key} takes a boolean"),
                            ));
                        };
                        flag(b, &key)?;
                        SpeciesChange::Dangerous(if key == "dangerous" { b } else { sp.dangerous })
                    }
                    "flags" => {
                        let f = num()? as i64;
                        flag(f & 1 != 0, "huntable")?;
                        flag(f & 4 != 0, "flyer")?;
                        SpeciesChange::Dangerous(f & 2 != 0)
                    }
                    "radar" => SpeciesChange::Radar(match value {
                        Value::Nil => None,
                        Value::Boolean(b) => Some(b),
                        _ => return Err(script_error(lua, "species.radar takes a boolean or nil")),
                    }),
                    "scannable" => match value {
                        Value::Boolean(b) => SpeciesChange::Scannable(b),
                        _ => return Err(script_error(lua, "species.scannable takes a boolean")),
                    },
                    _ => {
                        return Err(script_error(
                            lua,
                            format!("species.{key} cannot be changed in this edition yet"),
                        ))
                    }
                };
                sh.host(move |h| h.set_species(i, change)).map(|_| ())
            },
        );
        methods.add_method("applyToLiving", |lua, this, ()| {
            let sh = shared(lua)?;
            let i = this.0;
            sh.host(move |h| h.apply_species(i))
        });
        methods.add_method("reset", |lua, this, ()| {
            let sh = shared(lua)?;
            let i = this.0;
            sh.host(move |h| h.reset_species(i))
        });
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
