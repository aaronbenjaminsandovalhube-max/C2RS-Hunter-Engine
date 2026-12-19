//! Missions the 3DS cannot hold. Each mission is planned like a hunt on
//! its area (`c2-3ds`'s `budget.rs`, the planner the console itself runs):
//! its animals picked, its weapons carried, its kill count as the animals
//! wanted. A mission whose plan does not fit, or whose animals the plan
//! cannot place in the numbers the kills ask for, is left out of the 3DS
//! pack's `_WORLD.TXT` and named in a warning; the build goes on without
//! it. PC and Android never skip. Equipment has no memory figure in the
//! pack, so it never causes a skip.

use c2_core::area::TimeOfDay;
use c2_formats::bits::Bits;
use c2_formats::mission::Mission;
use c2_formats::world::World;

use crate::budget::{plan, Plan, Request};
use crate::pack_info::PackInfo;
use crate::plan_report::{AMBIENT_MAX, DENSITY, SECRET_MAX};
use crate::rules::Rules;

/// A mission left out, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skip {
    pub id: String,
    pub title: String,
    /// The area (map) the mission is on.
    pub area: String,
    pub reason: String,
}

/// Whether `plan` holds `m`: it fits, and every kill asked can be placed.
/// `species`: per character of the plan, its name.
pub fn fit(m: &Mission, plan: &Plan, species: &[String]) -> Result<(), String> {
    if !plan.fits {
        return Err("its animals and weapons do not fit the 3DS's memory on that area".into());
    }
    if !plan.planned {
        return Ok(());
    }
    let limit_of = |name: &str| -> usize {
        plan.huntables
            .iter()
            .filter(|(c, _)| {
                species
                    .get(*c)
                    .is_some_and(|s| s.trim().eq_ignore_ascii_case(name.trim()))
            })
            .map(|h| h.1)
            .fold(0usize, usize::saturating_add)
    };
    for k in m.kills.iter().filter(|k| !k.name.trim().is_empty()) {
        let room = limit_of(&k.name);
        if room < k.count as usize {
            return Err(format!(
                "it asks for {} {} and the area's plan carries {room}",
                k.count, k.name
            ));
        }
    }
    let any: usize = m
        .kills
        .iter()
        .filter(|k| k.name.trim().is_empty())
        .map(|k| k.count as usize)
        .sum();
    if any > 0 && plan.huntables_max() < any {
        return Err(format!(
            "it asks for {any} kills and the area's plan carries {}",
            plan.huntables_max()
        ));
    }
    Ok(())
}

/// The missions of `world` the 3DS cannot hold.
pub fn skipped(info: &PackInfo, rules: &Rules, world: &World) -> Vec<Skip> {
    let mut out = Vec::new();
    for a in &world.areas {
        let Some(area) = info.areas.iter().find(|s| s.eq_ignore_ascii_case(&a.map)) else {
            for m in &a.missions {
                out.push(Skip {
                    id: m.id.clone(),
                    title: m.label().into(),
                    area: a.map.clone(),
                    reason: format!("area {} is not in the 3DS pack", a.map),
                });
            }
            continue;
        };
        for m in &a.missions {
            if let Err(reason) = check_one(info, rules, area, m) {
                out.push(Skip {
                    id: m.id.clone(),
                    title: m.label().into(),
                    area: a.map.clone(),
                    reason,
                });
            }
        }
    }
    out
}

fn check_one(info: &PackInfo, rules: &Rules, area: &str, m: &Mission) -> Result<(), String> {
    let slot_of = |name: &str| {
        rules
            .menu
            .huntables
            .iter()
            .position(|h| h.name.trim().eq_ignore_ascii_case(name.trim()))
    };
    let targets = m
        .animals
        .iter()
        .filter_map(|n| slot_of(n))
        .fold(Bits::NONE, |b, k| b | Bits::bit(k + 10));
    let weapons: Vec<usize> = m
        .weapons
        .iter()
        .filter_map(|n| {
            rules
                .menu
                .weapons
                .iter()
                .position(|w| w.name.trim().eq_ignore_ascii_case(n.trim()))
        })
        .collect();
    let time = match m.time {
        0 => TimeOfDay::Dusk,
        2 => TimeOfDay::Night,
        _ => TimeOfDay::Day,
    };
    let hr = rules.hunt(area, time, targets);
    let wanted: usize = m.kills.iter().map(|k| k.count as usize).sum();
    let req = Request {
        area: area.into(),
        hunting: true,
        targets,
        weapons,
        ambient_max: AMBIENT_MAX,
        secret_max: SECRET_MAX,
        huntable_want: wanted.max(8 + DENSITY / 30 + 5),
        water: info.has_water(area),
        ..Default::default()
    };
    let species: Vec<String> = hr
        .res
        .characters
        .iter()
        .map(|d| c2_core::dino::DinoInfo::from_def(d).name)
        .collect();
    fit(m, &plan(info, &hr, &req), &species)
}

/// `world` without the missions of `skips`, as the 3DS pack's file.
pub fn filtered(world: &World, skips: &[Skip]) -> World {
    let mut w = world.clone();
    for a in &mut w.areas {
        a.missions
            .retain(|m| !skips.iter().any(|s| s.id.eq_ignore_ascii_case(&m.id)));
    }
    // A mission requiring a skipped one could never be started.
    let ids: Vec<String> = w
        .areas
        .iter()
        .flat_map(|a| a.missions.iter().map(|m| m.id.clone()))
        .collect();
    for a in &mut w.areas {
        for m in &mut a.missions {
            m.requires.retain(|r| ids.iter().any(|i| i.eq_ignore_ascii_case(r)));
        }
    }
    w
}

/// The list the launcher reads (`--skip-list`): a line per skipped mission,
/// `id`, `title`, `area`, `reason`, tab-separated. Empty when none is.
pub fn list_text(skips: &[Skip]) -> String {
    let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
    skips
        .iter()
        .map(|k| {
            format!(
                "{}\t{}\t{}\t{}\n",
                clean(&k.id),
                clean(&k.title),
                clean(&k.area),
                clean(&k.reason)
            )
        })
        .collect()
}

/// The warning the build shows.
pub fn warning(skips: &[Skip]) -> String {
    let mut s = format!(
        "warning: {} mission(s) will not be in the 3DS build (PC and Android keep them):\n",
        skips.len()
    );
    for k in skips {
        s += &format!("  - {} ({}): {}\n", k.title, k.id, k.reason);
    }
    s += "The build continues without them; they do not appear in the 3DS Missions list.\n";
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_formats::mission::Kill;

    fn plan_of(fits: bool, huntables: Vec<(usize, usize)>) -> Plan {
        Plan {
            fits,
            planned: true,
            huntables,
            ..Plan::default()
        }
    }

    fn mission(kills: Vec<Kill>) -> Mission {
        Mission {
            id: "m".into(),
            kills,
            ..Mission::default()
        }
    }

    fn kill(name: &str, count: u32) -> Kill {
        Kill {
            name: name.into(),
            count,
        }
    }

    fn species() -> Vec<String> {
        vec!["Allosaurus".into(), "Moa".into()]
    }

    #[test]
    fn a_plan_that_does_not_fit_skips() {
        let m = mission(vec![kill("Moa", 1)]);
        assert!(fit(&m, &plan_of(false, vec![(1, 5)]), &species()).is_err());
        assert!(fit(&m, &plan_of(true, vec![(1, 5)]), &species()).is_ok());
    }

    #[test]
    fn a_kill_count_above_the_plans_limit_skips() {
        let m = mission(vec![kill("moa", 6)]);
        let e = fit(&m, &plan_of(true, vec![(0, 9), (1, 5)]), &species());
        assert!(e.as_ref().is_err_and(|e| e.contains("carries 5")), "{e:?}");
    }

    #[test]
    fn any_kills_count_against_the_whole_plan() {
        let m = mission(vec![kill("", 8)]);
        assert!(fit(&m, &plan_of(true, vec![(0, 5), (1, 2)]), &species()).is_err());
        assert!(fit(&m, &plan_of(true, vec![(0, 5), (1, 3)]), &species()).is_ok());
    }

    #[test]
    fn skipped_missions_leave_the_file_and_the_requires() {
        let mut w = World::default();
        let a = w.area_mut("area1");
        a.missions.push(Mission::new("big"));
        let mut next = Mission::new("next");
        next.requires = vec!["big".into(), "other".into()];
        a.missions.push(next);
        a.missions.push(Mission::new("other"));
        let skip = Skip {
            id: "BIG".into(),
            title: "Big".into(),
            area: "area1".into(),
            reason: "x".into(),
        };
        let f = filtered(&w, std::slice::from_ref(&skip));
        assert!(f.mission("big").is_none());
        assert_eq!(
            f.mission("next").map(|m| m.1.requires.clone()),
            Some(vec!["other".to_string()])
        );
        let text = warning(&[skip]);
        assert!(text.contains("Big (BIG): x") && text.contains("The build continues"));
    }

    #[test]
    fn the_list_names_the_one_too_large_and_not_the_one_that_fits() {
        let big = mission(vec![kill("Moa", 9)]);
        let small = mission(vec![kill("Moa", 2)]);
        let p = plan_of(true, vec![(1, 5)]);
        let skips: Vec<Skip> = [("big", &big), ("small", &small)]
            .iter()
            .filter_map(|(id, m)| {
                fit(m, &p, &species()).err().map(|reason| Skip {
                    id: (*id).into(),
                    title: id.to_uppercase(),
                    area: "area1".into(),
                    reason,
                })
            })
            .collect();
        let text = list_text(&skips);
        assert_eq!(text.lines().count(), 1, "{text}");
        let cols: Vec<&str> = text.trim_end().split('\t').collect();
        assert_eq!(&cols[..3], ["big", "BIG", "area1"]);
        assert!(cols[3].contains("carries 5"));
        assert_eq!(list_text(&[]), "");
    }
}
