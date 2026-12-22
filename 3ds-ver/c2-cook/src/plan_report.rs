//! `c2-cook --plan PACK`: the memory plan the 3DS makes for each area
//! (`c2-3ds`'s `budget.rs`, built here too), for one pick and for the three
//! costliest picks and weapons, without a console. Under each, per picked
//! species, how many of its skins load.

use std::path::Path;

use anyhow::{Context, Result};
use c2_core::area::TimeOfDay;
use c2_formats::bits::Bits;
use c2_vfs::{PackBackend, Vfs};

use crate::budget::{plan, Plan, Request};
use crate::pack_info::PackInfo;
use crate::rules::{HuntRules, Role, Rules};

/// The 3DS's settings as it ships: `AMBIENT_CAP`, 10 secret animals, the
/// default density (`c2-3ds`'s `settings.rs`).
pub const AMBIENT_MAX: usize = 5;
pub const SECRET_MAX: usize = 10;
pub const DENSITY: usize = 128;

fn mib(kb: usize) -> f32 {
    kb as f32 / 1024.0
}

/// One line: what the plan loads and what it leaves.
fn line(label: &str, p: &Plan) -> String {
    if !p.planned {
        return format!(
            "    {label:<10} not planned (no figures in the pack){}",
            if p.fits { "" } else { ": DOES NOT FIT" }
        );
    }
    if !p.fits {
        return format!(
            "    {label:<10} DOES NOT FIT (needs linear {:.1} / heap {:.1} MiB)",
            mib(p.used.linear),
            mib(p.used.heap)
        );
    }
    let left = p.spare;
    format!(
        "    {label:<10} dinos up to {:>3} ({}), secrets {}, ambient {} of {} species, aquatic {}; \
         spare linear {:.1} / heap {:.1} MiB",
        p.huntables_max(),
        p.huntables
            .iter()
            .map(|h| h.1.to_string())
            .collect::<Vec<_>>()
            .join("/"),
        p.secrets(),
        p.ambients_max,
        p.ambient_models.len(),
        p.aquatic.iter().map(|a| a.1).sum::<usize>(),
        mib(left.linear),
        mib(left.heap),
    )
}

/// For each species picked in `targets`, how many of its skins (the
/// characters of its menu slot) `p` loads, and the model keys of the others.
/// Nothing for a hunt that is refused or not planned: no skins are chosen
/// there.
fn skin_lines(hr: &HuntRules, p: &Plan, targets: Bits) -> Vec<String> {
    if !p.planned || !p.fits {
        return Vec::new();
    }
    let mut species: Vec<(usize, Vec<usize>)> = Vec::new();
    for (c, role) in hr.roles.iter().enumerate() {
        let Role::Slot(k) = *role else { continue };
        if !targets.has(k + 10) {
            continue;
        }
        match species.iter_mut().find(|s| s.0 == k) {
            Some(s) => s.1.push(c),
            None => species.push((k, vec![c])),
        }
    }
    species
        .into_iter()
        .map(|(_, skins)| {
            let name = skins
                .first()
                .and_then(|&c| hr.res.characters.get(c))
                .map(|d| c2_core::dino::DinoInfo::from_def(d).name)
                .unwrap_or_default();
            let dropped: Vec<&str> = skins
                .iter()
                .filter(|&&c| !p.loads(c))
                .map(|&c| hr.keys[c].as_str())
                .collect();
            let mut line = format!(
                "      skins      {name}: {} of {} loaded",
                skins.len() - dropped.len(),
                skins.len()
            );
            if !dropped.is_empty() {
                line += &format!(", dropped {}", dropped.join(" "));
            }
            line
        })
        .collect()
}

/// The slots of `hr`'s menu animals, costliest model first.
fn slots_by_cost(info: &PackInfo, hr: &HuntRules) -> Vec<usize> {
    let mut slots: Vec<(usize, usize)> = hr
        .roles
        .iter()
        .enumerate()
        .filter_map(|(c, r)| match r {
            Role::Slot(k) => {
                let m = format!("m:{}", hr.keys[c]);
                Some((*k, info.cost(&m) + info.heap(&m)))
            }
            _ => None,
        })
        .collect();
    slots.sort_by_key(|s| (std::cmp::Reverse(s.1), s.0));
    // A slot's skins need not sort next to each other.
    let mut seen = Vec::new();
    for (slot, _) in slots {
        if !seen.contains(&slot) {
            seen.push(slot);
        }
    }
    seen
}

/// `C2COOK_DETAIL=1`: per area and per single pick, the plan's totals, the
/// hunters it loads and whether a loaded animal shares a model key with a
/// hunter (one line each, for comparing two planners on one pack).
fn detail(area: &str, info: &PackInfo, hr: &HuntRules, base: &Request, slots: &[usize]) {
    let pairs = slots.iter().enumerate().flat_map(|(i, &a)| {
        let mut v = vec![vec![a]];
        v.extend(slots[i + 1..].iter().map(|&b| vec![a, b]));
        v
    });
    for ks in pairs {
        let k = format!("{ks:?}");
        let targets = ks.iter().fold(Bits::NONE, |b, &s| b | Bits::bit(s + 10));
        let req = Request {
            targets,
            ..base.clone()
        };
        let p = plan(info, hr, &req);
        let hunters: Vec<usize> = (0..hr.roles.len())
            .filter(|&c| hr.roles[c] == Role::Hunter && p.loads(c))
            .collect();
        let hunter_keys: Vec<&str> = hunters.iter().map(|&h| hr.keys[h].as_str()).collect();
        let shared: Vec<&str> = (0..hr.roles.len())
            .filter(|&c| hr.roles[c] != Role::Hunter && p.loads(c))
            .map(|c| hr.keys[c].as_str())
            .filter(|k| hunter_keys.contains(k))
            .collect();
        println!(
            "{area} slot {k}: fits {} dinos {} used {}/{} KiB hunters {:?} shared {:?}",
            p.fits,
            p.huntables_max(),
            p.used.linear,
            p.used.heap,
            hunters,
            shared
        );
    }
}

pub fn report(pack: &Path) -> Result<()> {
    let mut vfs = Vfs::new();
    vfs.push(
        "pack",
        Box::new(PackBackend::open(pack).with_context(|| format!("opening {}", pack.display()))?),
    );
    let info = PackInfo::parse(&String::from_utf8_lossy(&vfs.read("C2RS/INFO.TXT")?));
    let rules = Rules::load(&vfs)?;
    let inst = c2_core::load::rules(&vfs);
    println!(
        "{} ({}, pack {}): budget linear {:.0} / heap {:.0} MiB",
        pack.display(),
        info.target,
        info.pack,
        mib(info.linear_kb),
        mib(info.heap_kb)
    );
    for area in info.areas.iter().filter(|a| a.starts_with("AREA")) {
        let hr = rules.hunt(area, TimeOfDay::Day, Bits::ALL);
        let slots = slots_by_cost(&info, &hr);
        let names: Vec<String> = hr
            .res
            .characters
            .iter()
            .map(|d| c2_core::dino::DinoInfo::from_def(d).name)
            .collect();
        // Costliest first, by each weapon's model on this area.
        let mut guns: Vec<usize> = (0..rules.menu.weapons.len()).collect();
        guns.sort_by_key(|&w| {
            let file = hr.res.weapons.get(w).and_then(|d| d.file.as_deref());
            let scope = info.weapon_scope(w, file.unwrap_or_default());
            std::cmp::Reverse(info.cost(&scope))
        });
        let rule_secrets: Vec<(usize, usize)> = inst
            .secrets_on(area)
            .filter_map(|s| {
                let c = c2_core::game::index_named(names.iter().map(String::as_str), &s.name)?;
                Some((c, s.count as usize))
            })
            .collect();
        if std::env::var_os("C2COOK_DETAIL").is_some() {
            let base = Request {
                area: area.clone(),
                hunting: true,
                weapons: guns.iter().copied().take(1).collect(),
                ambient_max: AMBIENT_MAX,
                secret_max: SECRET_MAX,
                rule_secrets: rule_secrets.clone(),
                huntable_want: 8 + DENSITY / 30 + 5,
                water: info.has_water(area),
                ..Default::default()
            };
            if std::env::var("C2COOK_DETAIL").as_deref() == Ok("keys") {
                let key = |c: usize| (hr.roles[c], hr.keys[c].as_str());
                let hk: Vec<&str> = (0..hr.roles.len())
                    .filter(|&c| hr.roles[c] == Role::Hunter)
                    .map(|c| key(c).1)
                    .collect();
                for c in (0..hr.roles.len()).filter(|&c| hr.roles[c] != Role::Hunter) {
                    if hk.contains(&key(c).1) {
                        println!("{area} char {c} {:?} shares {}", key(c).0, key(c).1);
                    }
                }
                continue;
            }
            detail(area, &info, &hr, &base, &slots);
            continue;
        }
        println!("  {area}:");
        for (label, picks, weapons) in [("1 pick", 1, 1), ("3 costliest", 3, 3)] {
            let targets = slots
                .iter()
                .take(picks)
                .fold(Bits::NONE, |b, &k| b | Bits::bit(k + 10));
            // The rules as hunted: the picks' own models on this area.
            let hr = rules.hunt(area, TimeOfDay::Day, targets);
            let req = Request {
                area: area.clone(),
                hunting: true,
                targets,
                weapons: guns.iter().copied().take(weapons).collect(),
                ambient_max: AMBIENT_MAX,
                secret_max: SECRET_MAX,
                rule_secrets: rule_secrets.clone(),
                huntable_want: 8 + DENSITY / 30 + 5,
                water: info.has_water(area),
                ..Default::default()
            };
            if std::env::var_os("C2COOK_DEBUG").is_some() {
                for (c, r) in hr.roles.iter().enumerate() {
                    if let Role::Slot(k) = r {
                        if targets.has(k + 10) {
                            let m = format!("m:{}", hr.keys[c]);
                            eprintln!(
                                "      pick char {c} slot {k} {} linear {} heap {}",
                                hr.keys[c],
                                info.cost(&m),
                                info.heap(&m)
                            );
                        }
                    }
                }
            }
            let p = plan(&info, &hr, &req);
            println!("{}", line(label, &p));
            for skins in skin_lines(&hr, &p, targets) {
                println!("{skins}");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "plan_report_tests.rs"]
mod tests;
