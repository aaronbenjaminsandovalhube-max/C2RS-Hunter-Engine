//! `c2-cook --check PACK`: loads a cooked pack the way `c2-3ds` does (its
//! own `rules.rs`, `crate::rules`) and plays a short hunt for each animal on the PC, to find
//! pack problems without a console: missing models, textures or sounds,
//! animals that never spawn. A pack with classic survival plays a few of
//! its waves too.

use c2_formats::bits::Bits;
use c2_formats::res_txt::c_atof;
use std::path::Path;

use anyhow::{Context, Result};
use c2_core::area::TimeOfDay;
use c2_core::dino::{Herd, PlaceOptions};
use c2_core::game::{Hunt, HuntInput, HuntOptions, SurvivalKind, SurvivalOptions, Weapons};
use c2_core::player::Player;
use c2_core::rng::MsRand;
use c2_vfs::PackBackend;
use c2_vfs::Vfs;

use crate::rules::{Roam, Role, Rules};

static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn clock_ms() -> f64 {
    T0.get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.0
}

pub fn check(pack: &Path, bench: Option<&str>) -> Result<()> {
    let mut vfs = Vfs::new();
    vfs.push(
        "pack",
        Box::new(PackBackend::open(pack).with_context(|| format!("opening {}", pack.display()))?),
    );
    let info = String::from_utf8_lossy(&vfs.read("C2RS/INFO.TXT")?).into_owned();
    let areas: Vec<String> = info
        .lines()
        .find_map(|l| l.strip_prefix("areas = "))
        .unwrap_or_default()
        .split(',')
        .map(str::to_string)
        .filter(|a| a.starts_with("AREA"))
        .collect();
    let rules = Rules::load(&vfs)?;
    // The pack's view, as the 3DS hunts with it (`view` in older packs: 42).
    let view: i32 = info
        .lines()
        .find_map(|l| l.strip_prefix("view = "))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(42);
    let first = areas.first().context("no areas")?;
    let neutral = rules.hunt(first, TimeOfDay::Day, Bits::ALL);
    println!(
        "{}: {} areas, {} menu animals, {} weapons",
        pack.display(),
        areas.len(),
        rules.menu.huntables.len(),
        rules.menu.weapons.len()
    );
    // Each menu animal, then each roamer, alone on the first area.
    let mut picks: Vec<(String, Bits, Vec<Roam>)> = rules
        .menu
        .huntables
        .iter()
        .enumerate()
        .map(|(k, d)| (d.name.clone(), Bits::bit(k + 10), Vec::new()))
        .collect();
    for r in Rules::roams(&neutral) {
        let name = neutral.res.characters[r.char]
            .name
            .clone()
            .unwrap_or_default();
        picks.push((format!("{name} (roams)"), Bits::bit(r.slot + 10), vec![r]));
    }
    if let Some(name) = bench {
        picks.retain(|p| {
            p.0.to_ascii_lowercase()
                .starts_with(&name.to_ascii_lowercase())
        });
    }
    // Failures are counted per kind, so the summary names what failed.
    let mut hunt_problems = 0;
    for area_name in &areas {
        let area = c2_core::load::area_with(&vfs, area_name, TimeOfDay::Day, true)?;
        // Dusk and night: placement and targets only (time-bound overwrites).
        let other_times = [TimeOfDay::Dusk, TimeOfDay::Night]
            .into_iter()
            .map(|t| Ok((t, c2_core::load::area_with(&vfs, area_name, t, true)?)))
            .collect::<Result<Vec<_>>>()?;
        println!("{area_name}:");
        for (name, targets, roamers) in &picks {
            let pick = Pick {
                area_name,
                targets: *targets,
                roamers,
                view,
            };
            for (time, area) in other_times.iter().filter(|_| bench.is_none()) {
                let p = pick.place(&vfs, &rules, area, *time);
                if p.not_target() {
                    hunt_problems += 1;
                    println!("  {name:<32} MISSING: not a hunt target at {time:?}");
                }
            }
            let Placed {
                mut hunt,
                cars,
                wanted,
                missing,
                notes,
                loads,
            } = pick.place(&vfs, &rules, &area, TimeOfDay::Day);
            if loads.len() > 1 {
                println!("  {name}: loads {}", loads.join(", "));
            }
            let car_refs: Vec<_> = cars.iter().map(Option::as_ref).collect();
            let mut out = Vec::new();
            hunt.prof.clock = Some(clock_ms);
            if bench.is_some() {
                close_range(&area, &mut hunt, &car_refs, &wanted);
                continue;
            }
            // Ticks' parts summed over the run (ms).
            let mut parts = [0f32; c2_core::prof::SECTIONS.len()];
            let mut worst = 0f64;
            let t_all = clock_ms();
            // Picked animals' places half way: one that hasn't moved since
            // stands still (owner, 2026-11-01: JPHL's T-Rex on the 3DS).
            let mut half: Vec<(usize, [f32; 3])> = Vec::new();
            for step in 0..3000 {
                if step == 1500 {
                    half = (hunt.herd.chars.iter().enumerate())
                        .filter(|(_, c)| wanted.contains(&c.ctype) && c.health > 0)
                        .map(|(i, c)| (i, c.pos))
                        .collect();
                }
                let t = clock_ms();
                hunt.tick(&area, &car_refs, &HuntInput::default(), 20, &mut out);
                worst = worst.max(clock_ms() - t);
                out.clear();
                for (p, m) in parts.iter_mut().zip(hunt.prof.mean) {
                    *p += m / 3000.0;
                }
            }
            let mean = (clock_ms() - t_all) / 3000.0;
            let still = half
                .iter()
                .filter(|(i, p)| {
                    hunt.herd.chars.get(*i).is_some_and(|c| {
                        c.health > 0 && (c.pos[0] - p[0]).hypot(c.pos[2] - p[2]) < 64.0
                    })
                })
                .inspect(|(i, _)| {
                    if std::env::var_os("C2CHECK_DEBUG").is_some() {
                        let c = &hunt.herd.chars[*i];
                        eprintln!(
                            "    still #{i}: ctype {} ai {} state {} phase {} pos {:?} health {}",
                            c.ctype, c.ai, c.state, c.phase, c.pos, c.health
                        );
                    }
                })
                .count();
            let still = if still > 0 {
                format!(
                    "  STILL: {still} of {} picked didn't move in 30 s",
                    half.len()
                )
            } else {
                String::new()
            };
            let placed = hunt
                .herd
                .chars
                .iter()
                .filter(|c| wanted.contains(&c.ctype))
                .count();
            let total = hunt.herd.chars.len();
            if !missing.is_empty() {
                hunt_problems += 1;
            }
            let slow: Vec<String> = c2_core::prof::SECTIONS
                .iter()
                .zip(parts)
                .filter(|(_, p)| *p > 0.05)
                .map(|(n, p)| format!("{n} {p:.2}"))
                .collect();
            println!(
                "  {name:<32} {placed:>2} placed ({total} animals in all), tick {mean:.3} ms (worst {worst:.2}) {}{still}{}{}",
                slow.join(" "),
                if missing.is_empty() {
                    String::new()
                } else {
                    format!("  MISSING: {}", missing.join(", "))
                },
                if notes.is_empty() {
                    String::new()
                } else {
                    format!("  NOTE: {}", notes.join(", "))
                }
            );
        }
    }
    let weapons_failed =
        bench.is_none() && !crate::pack_weapons::report(pack, &vfs, &rules, &areas)?;
    let mut failed = Vec::new();
    let mut survival_failed = 0;
    let trophy_failed = bench.is_none() && !trophy_room(&vfs, &info)?;
    if bench.is_none() {
        if c2_core::load::rules(&vfs).survival {
            // The menus' pick: Mount Ravan with the stock animals, else the
            // last area (`c2_core::game::survival_area`).
            let stock = neutral
                .res
                .characters
                .iter()
                .filter(|d| {
                    c2_core::game::classic_identity(
                        d.name.as_deref().unwrap_or(""),
                        d.file.as_deref().unwrap_or(""),
                    )
                })
                .count()
                >= 6;
            let area = c2_core::game::survival_area(&areas, stock).map(|i| areas[i].as_str());
            for kind in SurvivalKind::ALL {
                if !area.is_some_and(|a| survival(&vfs, &rules, kind, a)) {
                    survival_failed += 1;
                }
            }
        } else {
            println!("survival: not offered (cook with --offer-survival)");
        }
    }
    if hunt_problems > 0 {
        failed.push(format!(
            "{hunt_problems} hunts with problems (MISSING above)"
        ));
    }
    if trophy_failed {
        failed.push("trophy room failed (animals off the map, see above)".into());
    }
    if weapons_failed {
        failed.push("weapon models listed but unreadable (MISSING above)".into());
    }
    if survival_failed > 0 {
        failed.push(format!(
            "{survival_failed} survival modes failed (see above)"
        ));
    }
    if !failed.is_empty() {
        anyhow::bail!(failed.join("; "));
    }
    println!("ok");
    Ok(())
}

/// One pick (a menu animal or a roamer) on one area.
struct Pick<'a> {
    area_name: &'a str,
    targets: Bits,
    roamers: &'a [Roam],
    view: i32,
}

/// A pick placed as the 3DS places it, with what it lacks.
struct Placed {
    hunt: Hunt,
    cars: Vec<Option<c2_formats::car::Car>>,
    /// The picked characters (`_RES.TXT` indices).
    wanted: Vec<usize>,
    missing: Vec<String>,
    /// Findings that are the mod's intent, not failures.
    notes: Vec<String>,
    /// The names a pick loads (animals sharing its slot).
    loads: Vec<String>,
}

impl Placed {
    /// Some of the pick's animals are placed and none is a target (a game
    /// may bring others with it, kept off the radar).
    fn not_target(&self) -> bool {
        let placed: Vec<_> = (self.hunt.herd.chars.iter())
            .filter(|c| self.wanted.contains(&c.ctype))
            .collect();
        !placed.is_empty() && !placed.iter().any(|c| self.hunt.is_target(c))
    }
}

impl Pick<'_> {
    /// The rules, models and placement of this pick at `time`.
    fn place(
        &self,
        vfs: &Vfs,
        rules: &Rules,
        area: &c2_core::area::Area,
        time: TimeOfDay,
    ) -> Placed {
        let (targets, roamers) = (self.targets, self.roamers);
        let hr = rules.hunt_with(self.area_name, time, targets, roamers);
        let keep = |i: usize| match hr.roles.get(i) {
            Some(Role::Hunter | Role::Ambient) => true,
            Some(Role::Slot(k)) => targets.has(k + 10),
            Some(Role::Roamer) => roamers.iter().any(|r| r.char == i),
            Some(Role::Off | Role::Aquatic) => false,
            None => false,
        };
        let (mut species, cars) = c2_core::load::species_with(vfs, &hr.res, &keep);
        let mut missing = Vec::new();
        let mut notes = Vec::new();
        for (i, car) in cars.iter().enumerate() {
            if !keep(i) {
                continue;
            }
            let key = &hr.keys[i];
            match car {
                None => missing.push(format!("model of #{i} ({key})")),
                Some(c) => {
                    if vfs.resolve(&format!("C2RS/M/{key}.TX")).is_none() {
                        missing.push(format!("texture {key}"));
                    }
                    // Empty sounds aren't packed; none at all is a problem.
                    let found = (0..c.sounds.len())
                        .filter(|k| vfs.resolve(&format!("C2RS/SND/M/{key}/{k}.PCM")).is_some())
                        .count();
                    if found == 0 && !c.sounds.is_empty() {
                        missing.push(format!("sounds of {key}"));
                    }
                }
            }
        }
        if let Some(t) = &hr.tables {
            c2_core::mee::tune(&mut species, t);
        }
        for i in (0..species.len()).filter(|&i| keep(i)) {
            let sp = &species[i];
            if sp.mee.as_ref().is_some_and(|m| m.anim_index.is_empty()) && !sp.ani_time.is_empty() {
                missing.push(format!("animation keys of #{i} ({})", sp.info.name));
            }
            let still = sp
                .mee
                .as_ref()
                .is_some_and(|m| m.run_speed <= 0.0 && m.walk_speed <= 0.0);
            let picked = matches!(hr.roles.get(i), Some(Role::Slot(_) | Role::Roamer));
            if still && picked && !sp.ani_time.is_empty() {
                // Both speeds written as zero: a prop the mod placed on
                // purpose (corpses, sound objects). Unwritten: a data fault.
                let written = |k: &str| {
                    (hr.tables.as_ref())
                        .and_then(|t| t.characters.get(i)?.block.get(&[k]).map(c_atof))
                        .is_some_and(|v| v <= 0.0)
                };
                let line = format!("#{i} ({}) can't move", sp.info.name);
                if written("runspd") && written("wlkspd") {
                    notes.push(format!("{line}: zero speeds as written (a prop)"));
                } else {
                    missing.push(format!("speeds of {line}"));
                }
            }
        }
        let wanted: Vec<usize> = (0..hr.roles.len())
            .filter(|&i| keep(i) && matches!(hr.roles[i], Role::Slot(_) | Role::Roamer))
            .collect();
        let loads = (wanted.iter())
            .filter_map(|&i| hr.res.characters.get(i)?.name.clone())
            .collect();
        let mut rng = MsRand::new(7);
        let cell = area.landings.first().copied().unwrap_or((512, 512));
        let player = Player::new(area, cell);
        let mut herd = Herd {
            species,
            ..Default::default()
        };
        match &hr.tables {
            Some(t) => herd.place_mee(area, (player.x, player.z), &mut rng, t, 128),
            None => herd.place(
                area,
                (player.x, player.z),
                &mut rng,
                PlaceOptions {
                    density: 128,
                    opt_agres: 128,
                    targets,
                    max_ambient: Some(4),
                },
            ),
        }
        let opts = HuntOptions {
            targets,
            view_r: self.view,
            render_r: self.view,
            ..Default::default()
        };
        let room = c2_core::profile::new_player("check", 0, 0);
        let hunt = Hunt::new(
            area,
            player,
            herd,
            Weapons::new(vec![], vec![], c2_formats::bits::Bits::NONE, false),
            rng,
            opts,
            room,
        );
        let mut p = Placed {
            hunt,
            cars,
            wanted,
            missing,
            notes,
            loads,
        };
        if p.not_target() {
            p.missing.push("not a hunt target".into());
        }
        p
    }
}

/// The trophy room as the 3DS opens it (`hunt.rs`): its map, the rules
/// for `TROPHY` with nothing picked, only the species on display loaded,
/// here a trophy of every huntable on every stand; placed, then a few
/// seconds. Whether every trophy stands on the room's map.
fn trophy_room(vfs: &Vfs, info: &str) -> Result<bool> {
    let listed = info
        .lines()
        .find_map(|l| l.strip_prefix("areas = "))
        .is_some_and(|a| a.split(',').any(|a| a.eq_ignore_ascii_case("TROPHY")));
    if !listed {
        println!("trophy room: none");
        return Ok(true);
    }
    let area = c2_core::load::area_with(vfs, "TROPHY", TimeOfDay::Day, true)?;
    let rules = Rules::load(vfs)?;
    let hr = rules.hunt_with("TROPHY", TimeOfDay::Day, Bits::NONE, &[]);
    let huntable: Vec<usize> = (0..hr.roles.len())
        .filter(|&i| matches!(hr.roles[i], Role::Slot(_) | Role::Roamer))
        .collect();
    let mut room = c2_core::profile::new_player("check", 0, 0);
    let stands = room.bodies.len();
    for (slot, b) in room.bodies.iter_mut().enumerate() {
        let Some(&ctype) = huntable.get(slot % huntable.len().max(1)) else {
            break;
        };
        b.ctype = ctype as i32;
        b.scale = 1.0;
    }
    let shown: Vec<usize> = room
        .bodies
        .iter()
        .filter_map(|b| usize::try_from(b.ctype).ok().filter(|&c| c != 0))
        .collect();
    let (mut species, cars) = c2_core::load::species_with(vfs, &hr.res, &|i| {
        shown.contains(&i) || hr.roles.get(i) == Some(&Role::Hunter)
    });
    if let Some(t) = &hr.tables {
        c2_core::mee::tune(&mut species, t);
    }
    let mut rng = MsRand::new(7);
    let mut herd = Herd {
        species,
        ..Default::default()
    };
    if let Some(t) = &hr.tables {
        herd.trophy_spots = t.trophies.clone();
    }
    herd.place_trophies(&area, &room, &mut rng);
    let placed = herd.chars.len();
    // Inside the map, on the room's ground (not under it or far above).
    let stray = herd
        .chars
        .iter()
        .filter(|c| {
            let (x, z) = (c.pos[0] / 256.0, c.pos[2] / 256.0);
            !(1.0..1022.0).contains(&x) || !(1.0..1022.0).contains(&z)
        })
        .count();
    // Where they stand, in cells (the room's own landing cells, not the
    // original's ring, in a Modder's Edition room).
    let span = |k: usize| {
        let v = herd.chars.iter().map(|c| (c.pos[k] / 256.0) as i32);
        (v.clone().min().unwrap_or(0), v.max().unwrap_or(0))
    };
    let (sx, sz) = (span(0), span(2));
    let opts = HuntOptions {
        view_r: 60,
        trophy: true,
        ..Default::default()
    };
    let mut hunt = Hunt::new(
        &area,
        Player::new(&area, area.trophy_start.unwrap_or((76, 70))),
        herd,
        Weapons::new(vec![], vec![], Bits::NONE, false),
        rng,
        opts,
        room,
    );
    let car_refs: Vec<_> = cars.iter().map(Option::as_ref).collect();
    let mut out = Vec::new();
    for _ in 0..250 {
        hunt.tick(&area, &car_refs, &HuntInput::default(), 20, &mut out);
        out.clear();
    }
    println!(
        "trophy room: {placed} of {stands} stands filled ({} spots, {} kinds), {} landing cells, \
         in cells x {}..{} z {}..{}{}",
        hunt.herd.trophy_spots.len(),
        huntable.len(),
        area.marked_landings.len(),
        sx.0,
        sx.1,
        sz.0,
        sz.1,
        if stray > 0 {
            format!("  OFF THE MAP: {stray}")
        } else {
            String::new()
        }
    );
    Ok(stray == 0)
}

/// A survival's hunt on `area_name` with every animal loaded.
struct SurvivalHunt {
    area: c2_core::area::Area,
    hunt: Hunt,
    cars: Vec<Option<c2_formats::car::Car>>,
}

fn survival_hunt(
    vfs: &Vfs,
    rules: &Rules,
    area_name: &str,
    time: TimeOfDay,
) -> Option<SurvivalHunt> {
    let Ok(area) = c2_core::load::area_with(vfs, area_name, time, true) else {
        println!("  MISSING: its area");
        return None;
    };
    let hr = rules.hunt(area_name, time, Bits::ALL);
    let keep = |i: usize| !matches!(hr.roles.get(i), Some(Role::Off) | None);
    let (mut species, cars) = c2_core::load::species_with(vfs, &hr.res, &keep);
    if let Some(t) = &hr.tables {
        c2_core::mee::tune(&mut species, t);
    }
    let rng = MsRand::new(7);
    let cell = area.landings.first().copied().unwrap_or((512, 512));
    let player = Player::new(&area, cell);
    let herd = Herd {
        species,
        ..Default::default()
    };
    let opts = HuntOptions {
        targets: c2_formats::bits::Bits::ALL,
        view_r: 34,
        render_r: 34,
        ..Default::default()
    };
    let room = c2_core::profile::new_player("check", 0, 0);
    let hunt = Hunt::new(
        &area,
        player,
        herd,
        Weapons::new(vec![], vec![], c2_formats::bits::Bits::NONE, false),
        rng,
        opts,
        room,
    );
    Some(SurvivalHunt { area, hunt, cars })
}

/// A survival on `area` (the menus' pick) with every animal loaded, its
/// waves bought with the menu's prices. `false`: it didn't run (Classic is
/// skipped in a game without the stock animals, as the menus hide it).
fn survival(vfs: &Vfs, rules: &Rules, kind: SurvivalKind, area: &str) -> bool {
    println!("{} on {area}:", kind.name().to_ascii_lowercase());
    let Some(mut s) = survival_hunt(vfs, rules, area, TimeOfDay::Day) else {
        return false;
    };
    c2_core::game::price_species(&mut s.hunt.herd.species, &rules.menu);
    let mut o = SurvivalOptions::pick(&s.hunt, kind, 6);
    o.roster
        .retain(|&(i, _)| s.cars.get(i).is_some_and(Option::is_some));
    o.starting_budget = rules.menu.survival_budget;
    if o.roster.is_empty() && kind == SurvivalKind::Classic {
        println!("  not offered (no stock animals)");
        return true;
    }
    if !o.budget_ready() {
        println!("  MISSING: an attacking animal");
        return false;
    }
    let names: Vec<String> = o
        .roster
        .iter()
        .map(|&(i, cost)| format!("{} ({cost})", s.hunt.herd.species[i].info.name))
        .collect();
    println!("  roster: {}", names.join(", "));
    play_waves(&mut s, o)
}

/// The hunter stands; each wave, once it has come, is felled. Prints what
/// each wave brought and how near it came. `false`: no wave came.
fn play_waves(s: &mut SurvivalHunt, o: SurvivalOptions) -> bool {
    let (area, hunt, cars) = (&s.area, &mut s.hunt, &s.cars);
    hunt.start_survival(area, o);
    let car_refs: Vec<_> = cars.iter().map(Option::as_ref).collect();
    let mut out = Vec::new();
    let mut near = f32::MAX;
    let mut shown = 0;
    // The survival's last message (why a wave didn't come).
    let mut said = None;
    for t in 0..15_000u32 {
        hunt.health = c2_core::game::MAX_HEALTH;
        hunt.tick(area, &car_refs, &HuntInput::default(), 20, &mut out);
        for e in out.drain(..) {
            if let c2_core::game::GameEvent::Message(m) = e {
                said = Some(m);
            }
        }
        let alive: Vec<usize> = (0..hunt.herd.chars.len())
            .filter(|&i| hunt.herd.chars[i].wave > 0 && hunt.herd.chars[i].health > 0)
            .collect();
        for &i in &alive {
            let c = &hunt.herd.chars[i];
            near = near.min((c.pos[0] - hunt.player.x).hypot(c.pos[2] - hunt.player.z));
        }
        let wave = hunt.wave();
        if wave > shown && !alive.is_empty() {
            let names: Vec<String> = alive
                .iter()
                .map(|&i| {
                    hunt.herd.species[hunt.herd.chars[i].ctype]
                        .info
                        .name
                        .clone()
                })
                .collect();
            println!("  wave {wave}: {}", names.join(", "));
            shown = wave;
            near = f32::MAX;
        }
        // Felled once it is close (or after 40 s).
        let close = near < 256.0 * 6.0;
        if !alive.is_empty() && (close || t % 2000 == 1999) {
            println!("    came to {:.0} cells", near / 256.0);
            for i in alive {
                hunt.debug_bag(area, i, &mut out);
            }
            out.clear();
            near = f32::MAX;
        }
        if shown >= 5 {
            break;
        }
    }
    if shown == 0 {
        let survivors = (hunt.herd.chars.iter()).filter(|c| c.wave > 0).count();
        println!(
            "  MISSING: no wave came in 300 s (wave {}, {survivors} wave animals placed; last said: {})",
            hunt.wave(),
            said.as_deref().unwrap_or("nothing")
        );
    }
    shown > 0
}

/// The hunter 1200 units from the first animal of `wanted`, standing for
/// 20 s; it is killed and watched for 20 s more. Timings every 5 s, and
/// what the body plays.
fn close_range(
    area: &c2_core::area::Area,
    hunt: &mut Hunt,
    cars: &[Option<&c2_formats::car::Car>],
    wanted: &[usize],
) {
    let Some(target) = hunt
        .herd
        .chars
        .iter()
        .position(|c| wanted.contains(&c.ctype))
    else {
        println!("    none placed");
        return;
    };
    let near = |hunt: &mut Hunt| {
        let c = &hunt.herd.chars[target];
        let (x, z) = (c.pos[0] + 1200.0, c.pos[2]);
        let p = &mut hunt.player;
        p.x = x;
        p.z = z;
        p.y = area.land_height(x, z);
    };
    near(hunt);
    {
        let c = &hunt.herd.chars[target];
        let sp = &hunt.herd.species[c.ctype];
        println!(
            "    #{target}: c.ai {} info.ai {} mee {:?} anims {} ani_time {:?}",
            c.ai,
            sp.info.ai,
            sp.mee.as_ref().map(|m| (m.ai, m.anim_index.clone())),
            sp.anims().len(),
            sp.ani_time
        );
    }
    let mut out = Vec::new();
    let mut last = hunt.herd.chars[target].pos;
    for t in 0..2000u32 {
        if t == 1000 {
            hunt.debug_bag(area, target, &mut out);
            println!("    -- killed #{target}");
        }
        hunt.tick(area, cars, &HuntInput::default(), 20, &mut out);
        out.clear();
        if (t + 1) % 250 == 0 {
            let c = &hunt.herd.chars[target];
            let sp = &hunt.herd.species[c.ctype];
            let anim = sp.anims().get(c.phase).copied();
            let moved = (c.pos[0] - last[0]).hypot(c.pos[2] - last[2]);
            last = c.pos;
            let nearby = hunt
                .herd
                .chars
                .iter()
                .filter(|o| {
                    o.health > 0
                        && (o.pos[0] - hunt.player.x).hypot(o.pos[2] - hunt.player.z) < 256.0 * 34.0
                })
                .count();
            let parts: Vec<String> = c2_core::prof::SECTIONS
                .iter()
                .zip(hunt.prof.mean)
                .map(|(n, m)| format!("{}{m:.3}", &n[..1]))
                .collect();
            println!(
                "    t={:>2}s {} | #{target} health {} state {} phase {} anim {:?} ftime {} moved {moved:.0} to hunter {:.0} hunter health {} | {nearby} alive in view",
                (t + 1) / 50,
                parts.join(" "),
                c.health,
                c.state,
                c.phase,
                anim,
                c.ftime,
                (c.pos[0] - hunt.player.x).hypot(c.pos[2] - hunt.player.z),
                hunt.health
            );
        }
    }
}
