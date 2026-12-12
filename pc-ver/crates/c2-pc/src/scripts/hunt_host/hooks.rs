//! The hunt's hooks: the events inside its tick that scripts may change
//! or cancel.

use c2_core::game::Hook;
use c2_script::{Runtime, TickEvent};

use super::*;

/// Whether the scripts handle tick hook `name`. Creature fights' kills are
/// always heard (their kills, damage and killers are kept); their bites
/// and the hunter's hits wait for the scripts only while one listens or a
/// creature has armor, harm and deaths while god mode or a harmless
/// creature spares the hunter.
pub(in crate::scripts) fn wants(
    rt: &Runtime,
    census: &Census,
    session: &Session,
    name: &str,
) -> bool {
    match name {
        "creature_kill" | "creature_hurt" => true,
        "creature_damage" | "hit" => rt.listens(name) || !census.armor.is_empty(),
        "player_damage" => rt.listens(name) || session.god,
        "player_death" => rt.listens(name) || session.god || !census.harmless.is_empty(),
        _ => rt.listens(name),
    }
}

/// Runs a [`Hook`] of the hunt's tick through the scripts; whether they
/// cancelled it.
pub(in crate::scripts) fn run_hook(
    rt: &mut Runtime,
    host: &mut HuntHost<'_>,
    hook: &mut Hook,
) -> bool {
    match *hook {
        Hook::Shot { weapon } => {
            let weapon = weapon as i64;
            rt.hook(host, &mut TickEvent::Shot { weapon });
            false
        }
        Hook::Hit {
            index,
            weapon,
            damage,
            mortal,
        } => {
            let id = host.uid(index);
            let armor = host.census.armor.get(&id).copied().unwrap_or(1.0);
            let mut ev = TickEvent::Hit {
                creature: id,
                weapon: weapon as i64,
                damage: f64::from(damage) * armor,
                mortal,
            };
            let cancelled = rt.hook(host, &mut ev);
            if let (Hook::Hit { damage, .. }, TickEvent::Hit { damage: d, .. }) = (hook, ev) {
                *damage = d as f32;
            }
            cancelled
        }
        Hook::CreatureDamage {
            index,
            attacker,
            damage,
        } => {
            let (id, by) = (host.uid(index), host.uid(attacker));
            let armor = host.census.armor.get(&id).copied().unwrap_or(1.0);
            let mut ev = TickEvent::CreatureDamage {
                creature: id,
                attacker: by,
                damage: f64::from(damage) * armor,
            };
            let cancelled = rt.hook(host, &mut ev);
            let TickEvent::CreatureDamage { damage: d, .. } = ev else {
                return cancelled;
            };
            if let Hook::CreatureDamage { damage, .. } = hook {
                *damage = d as f32;
            }
            // Its damage and a kill count once the strike has landed
            // (`CreatureHurt`, `CreatureKill`), as a handler may kill
            // either of them.
            cancelled
        }
        Hook::CreatureKill {
            index,
            attacker,
            health,
        } => {
            let (id, by) = (host.uid(index), host.uid(attacker));
            host.census.fought(by, id, f64::from(health), true);
            false
        }
        Hook::CreatureHurt {
            index,
            attacker,
            damage,
        } => {
            let (id, by) = (host.uid(index), host.uid(attacker));
            host.census.fought(by, id, f64::from(damage), false);
            false
        }
        Hook::PlayerDamage { amount, cause } => {
            if host.session.god {
                return true;
            }
            let mut ev = TickEvent::PlayerDamage {
                amount: f64::from(amount) / 1000.0,
                cause: match cause {
                    Harm::Drowning => "drowning",
                    Harm::Fog => "fog",
                },
            };
            let cancelled = rt.hook(host, &mut ev);
            if let (Hook::PlayerDamage { amount, .. }, TickEvent::PlayerDamage { amount: a, .. }) =
                (hook, ev)
            {
                *amount = (a * 1000.0).round() as i32;
            }
            cancelled
        }
        Hook::PlayerDeath { killer } => {
            let killer = killer.map(|i| host.uid(i));
            if host.session.god || killer.is_some_and(|k| host.census.harmless.contains(&k)) {
                return true;
            }
            rt.hook(host, &mut TickEvent::PlayerDeath { killer })
        }
        Hook::WeaponChange { from, to } => rt.hook(
            host,
            &mut TickEvent::WeaponChange {
                from: from.map_or(-1, |w| w as i64),
                to: to as i64,
            },
        ),
        Hook::Trophy { index, points } => {
            let mut ev = TickEvent::Trophy {
                creature: host.uid(index),
                points: i64::from(points),
            };
            rt.hook(host, &mut ev);
            if let (Hook::Trophy { points, .. }, TickEvent::Trophy { points: p, .. }) = (hook, ev) {
                *points = p.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            }
            false
        }
        Hook::Call { call } => {
            let Some(i) = host.call_species(call) else {
                return false;
            };
            let species = species_id(host.ns, &host.hunt.herd.species[i].info.name);
            rt.hook(host, &mut TickEvent::Call { species })
        }
        Hook::Noise { pos, radius } => {
            let mut ev = TickEvent::Noise {
                pos: shared(pos),
                radius: f64::from(radius),
            };
            let cancelled = rt.hook(host, &mut ev);
            if let (Hook::Noise { radius, .. }, TickEvent::Noise { radius: r, .. }) = (hook, ev) {
                *radius = r as f32;
            }
            cancelled
        }
    }
}
