//! `hunt`: this hunt's counters, trophies, statistics and ships, the
//! session's rules (`hunt.rules`, a HuntRules handle) and its balance
//! values.

use std::rc::Rc;

use mlua::{
    FromLua, IntoLua, Lua, MetaMethod, MultiValue, Table, UserData, UserDataMethods, Value,
};

use crate::host::{HuntChange, HuntInfo, Rules};
use crate::runtime::{script_error, Shared};
use crate::world::{resolve, shared};

pub(crate) fn install(lua: &Lua, sh: &Rc<Shared>, env: &Table) -> mlua::Result<()> {
    env.raw_set("hunt", hunt(lua, sh)?)
}

/// `hunt.<name>([value])`: reads a counter, after setting it when a value
/// is given. Nil outside a hunt.
fn counter<T>(
    lua: &Lua,
    sh: &Rc<Shared>,
    t: &Table,
    name: &str,
    get: fn(&HuntInfo) -> Option<T>,
    set: fn(T) -> HuntChange,
) -> mlua::Result<()>
where
    T: FromLua + IntoLua + 'static,
{
    let s = Rc::clone(sh);
    t.raw_set(
        name,
        lua.create_function(move |_, value: Option<T>| {
            if let Some(v) = value {
                let change = set(v);
                s.host(move |h| h.set_hunt(change))?;
            }
            s.host(move |h| h.hunt().and_then(|i| get(&i)))
        })?,
    )
}

fn hunt(lua: &Lua, sh: &Rc<Shared>) -> mlua::Result<Table> {
    let t = lua.create_table()?;
    counter(
        lua,
        sh,
        &t,
        "credits",
        |i| Some(i.credits),
        HuntChange::Credits,
    )?;
    counter(
        lua,
        sh,
        &t,
        "relocateCooldown",
        |i| Some(i.relocate_cooldown),
        |s: f64| HuntChange::RelocateCooldown(s.max(0.0)),
    )?;
    counter(
        lua,
        sh,
        &t,
        "resupplies",
        |i| Some(i.resupplies),
        |n: i64| HuntChange::Resupplies(n.max(0)),
    )?;
    counter(
        lua,
        sh,
        &t,
        "relocations",
        |i| i.relocations,
        |n: i64| HuntChange::Relocations(n.max(0)),
    )?;
    counter(
        lua,
        sh,
        &t,
        "callCooldown",
        |i| Some(i.call_cooldown),
        |s: f64| HuntChange::CallCooldown(s.max(0.0)),
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "call",
        lua.create_function(move |lua, species: Value| {
            let list = s.host(|h| h.species())?;
            if !species.is_nil() {
                let Some(i) = resolve(&species, &list) else {
                    return Err(script_error(lua, "hunt.call: no such species"));
                };
                if !s.host(move |h| h.set_hunt(HuntChange::Call(i)))? {
                    return Err(script_error(
                        lua,
                        format!("hunt.call: {} has no call", list[i].id),
                    ));
                }
            }
            let call = s.host(|h| h.hunt().and_then(|i| i.call))?;
            Ok(call.and_then(|i| list.get(i)).map(|sp| sp.id.clone()))
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "trophyCount",
        lua.create_function(move |_, ()| {
            s.host(|h| h.hunt().map_or(0, |i| i.trophies.len() as i64))
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "trophies",
        lua.create_function(move |lua, ()| {
            let (info, list) = s.host(|h| (h.hunt(), h.species()))?;
            let out = lua.create_table()?;
            for (n, tr) in info.iter().flat_map(|i| &i.trophies).enumerate() {
                let e = lua.create_table()?;
                e.raw_set("species", list.get(tr.species).map(|sp| sp.id.as_str()))?;
                e.raw_set("weapon", tr.weapon)?;
                e.raw_set("pose", tr.pose)?;
                e.raw_set("points", tr.points)?;
                e.raw_set("scale", tr.scale)?;
                e.raw_set("distance", tr.distance)?;
                out.raw_set(n + 1, e)?;
            }
            Ok(out)
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "stats",
        lua.create_function(move |lua, ()| {
            let (info, list) = s.host(|h| (h.hunt(), h.species()))?;
            let Some(st) = info.map(|i| i.stats) else {
                return Ok(Value::Nil);
            };
            let e = lua.create_table()?;
            e.raw_set("shots", st.shots)?;
            e.raw_set("hits", st.hits)?;
            e.raw_set("hunted", st.hunted)?;
            e.raw_set("mapOpened", st.map_opened)?;
            e.raw_set("binoculars", st.binoculars)?;
            e.raw_set("calls", st.calls)?;
            e.raw_set("relocations", st.relocations)?;
            e.raw_set("resupplies", st.resupplies)?;
            e.raw_set("timeAlive", st.time_alive)?;
            e.raw_set("distanceWalked", st.distance_walked)?;
            e.raw_set("distanceSwum", st.distance_swum)?;
            let weapons = lua.create_table()?;
            for (n, (shots, hits)) in st.weapons.iter().enumerate() {
                let w = lua.create_table()?;
                w.raw_set("shots", *shots)?;
                w.raw_set("hits", *hits)?;
                weapons.raw_set(n + 1, w)?;
            }
            e.raw_set("weapons", weapons)?;
            let by = lua.create_table()?;
            for (i, n) in &st.by_species {
                if let Some(sp) = list.get(*i) {
                    by.raw_set(sp.id.as_str(), *n)?;
                }
            }
            e.raw_set("bySpecies", by)?;
            Ok(Value::Table(e))
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "licensed",
        lua.create_function(move |lua, ()| {
            let (info, list) = s.host(|h| (h.hunt(), h.species()))?;
            let ids = info
                .iter()
                .flat_map(|i| &i.licensed)
                .filter_map(|&i| list.get(i))
                .map(|sp| sp.id.clone());
            lua.create_sequence_from(ids)
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "ship",
        lua.create_function(move |lua, ()| {
            let Some(ship) = s.host(|h| h.hunt().map(|i| i.ship))? else {
                return Ok(Value::Nil);
            };
            let e = lua.create_table()?;
            e.raw_set("state", ship.state)?;
            if let Some(id) = ship.carrying {
                e.raw_set("carrying", crate::world::handle(lua, &s, id)?)?;
            }
            e.raw_set("queue", ship.queue)?;
            let [x, y, z] = ship.pos;
            e.raw_set("x", x)?;
            e.raw_set("y", y)?;
            e.raw_set("z", z)?;
            Ok(Value::Table(e))
        })?,
    )?;
    // No supply ship in this edition: it never comes.
    let s = Rc::clone(sh);
    t.raw_set(
        "supply",
        lua.create_function(move |lua, ()| {
            if s.host(|h| h.hunt().is_none())? {
                return Ok(Value::Nil);
            }
            let e = lua.create_table()?;
            e.raw_set("state", "none")?;
            e.raw_set("bag", "none")?;
            e.raw_set("inProgress", false)?;
            Ok(Value::Table(e))
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "survive",
        lua.create_function(move |lua, ()| {
            let Some(sv) = s.host(|h| h.hunt().and_then(|i| i.survive))? else {
                return Ok(Value::Nil);
            };
            let e = lua.create_table()?;
            e.raw_set("wave", sv.wave)?;
            e.raw_set("score", sv.score)?;
            e.raw_set("kills", sv.kills)?;
            e.raw_set("time", sv.time)?;
            Ok(Value::Table(e))
        })?,
    )?;
    let s = Rc::clone(sh);
    t.raw_set(
        "balance",
        lua.create_function(move |lua, (key, rest): (String, MultiValue)| {
            let Some(field) = balance_field(&key) else {
                return Ok(None);
            };
            if let Some(v) = rest.into_iter().next() {
                let value = match v {
                    Value::Nil => s.host(move |h| field.get(&h.game_rules()))?,
                    other => f64::from_lua(other, lua)?,
                };
                if !value.is_finite() {
                    return Err(script_error(
                        lua,
                        format!("hunt.balance({key}, value): a finite number"),
                    ));
                }
                s.host(move |h| {
                    let mut r = h.rules();
                    field.set(&mut r, value);
                    h.set_rules(r);
                })?;
            }
            s.host(move |h| Some(field.get(&h.rules())))
        })?,
    )?;
    t.raw_set("rules", lua.create_userdata(RulesRef)?)?;
    Ok(t)
}

/// A rule a balance key names.
#[derive(Clone, Copy)]
enum Field {
    Camouflage,
    Scent,
    Tranquilizer,
    NoRadar,
}

impl Field {
    fn get(self, r: &Rules) -> f64 {
        match self {
            Field::Camouflage => r.bonus_camouflage,
            Field::Scent => r.bonus_scent,
            Field::Tranquilizer => r.bonus_tranquilizer,
            Field::NoRadar => r.bonus_no_radar,
        }
    }

    fn set(self, r: &mut Rules, v: f64) {
        match self {
            Field::Camouflage => r.bonus_camouflage = v,
            Field::Scent => r.bonus_scent = v,
            Field::Tranquilizer => r.bonus_tranquilizer = v,
            Field::NoRadar => r.bonus_no_radar = v,
        }
    }
}

/// The balance values this edition has (the score bonuses).
fn balance_field(key: &str) -> Option<Field> {
    Some(match key {
        "SCORE_BONUS_CAMOUFLAGE" => Field::Camouflage,
        "SCORE_BONUS_COVER_SCENT" => Field::Scent,
        "SCORE_BONUS_TRANQUILIZER" => Field::Tranquilizer,
        "SCORE_BONUS_NO_RADAR" => Field::NoRadar,
        _ => return None,
    })
}

/// `hunt.rules`.
struct RulesRef;

impl UserData for RulesRef {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::Index, |lua, _, key: String| {
            let sh = shared(lua)?;
            let r = sh.host(|h| h.rules())?;
            Ok(match key.as_str() {
                "relocateDelay" => Value::Number(r.relocate_delay),
                "evacuateDelay" => Value::Number(r.evacuate_delay),
                "resupplyThreshold" => Value::Number(r.resupply_threshold),
                "resupplyInWater" => Value::Boolean(r.resupply_in_water),
                "scoreMultiplier" => Value::Number(r.score_multiplier),
                "unlicensedScore" => Value::Number(r.unlicensed_score),
                "comboBonus" => Value::Number(r.combo_bonus),
                "flyerCredits" => Value::Integer(r.flyer_credits),
                "bonusCamouflage" => Value::Number(r.bonus_camouflage),
                "bonusScent" => Value::Number(r.bonus_scent),
                "bonusTranquilizer" => Value::Number(r.bonus_tranquilizer),
                "bonusNoRadar" => Value::Number(r.bonus_no_radar),
                _ => Value::Nil,
            })
        });
        methods.add_meta_method(
            MetaMethod::NewIndex,
            |lua, _, (key, value): (String, Value)| {
                let sh = shared(lua)?;
                let mut r = sh.host(|h| h.rules())?;
                let num = || -> mlua::Result<f64> {
                    match &value {
                        Value::Integer(i) => Ok(*i as f64),
                        Value::Number(n) if n.is_finite() => Ok(*n),
                        other => Err(script_error(
                            lua,
                            format!("hunt.rules.{key} takes a number, not {other:?}"),
                        )),
                    }
                };
                match key.as_str() {
                    "relocateDelay" => r.relocate_delay = num()?.max(0.0),
                    "evacuateDelay" => r.evacuate_delay = num()?.max(0.0),
                    "resupplyThreshold" => r.resupply_threshold = num()?.clamp(0.0, 1.0),
                    "resupplyInWater" => match value {
                        Value::Boolean(b) => r.resupply_in_water = b,
                        _ => {
                            return Err(script_error(
                                lua,
                                "hunt.rules.resupplyInWater takes a boolean",
                            ))
                        }
                    },
                    "scoreMultiplier" => r.score_multiplier = num()?.max(0.0),
                    "unlicensedScore" => r.unlicensed_score = num()?,
                    "comboBonus" => r.combo_bonus = num()?,
                    "flyerCredits" => r.flyer_credits = num()?.round() as i64,
                    "bonusCamouflage" => r.bonus_camouflage = num()?,
                    "bonusScent" => r.bonus_scent = num()?,
                    "bonusTranquilizer" => r.bonus_tranquilizer = num()?,
                    "bonusNoRadar" => r.bonus_no_radar = num()?,
                    _ => return Err(script_error(lua, format!("hunt.rules has no rule {key}"))),
                }
                sh.host(move |h| h.set_rules(r))
            },
        );
        methods.add_meta_method(MetaMethod::ToString, |_, _, ()| Ok("HuntRules"));
    }
}
