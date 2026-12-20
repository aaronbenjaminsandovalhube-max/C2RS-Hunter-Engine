//! Game folders made for the Modder's Edition Engine (README M9): their
//! `_RES.TXT` resolved for a hunt, and their species mapped onto the AIs
//! this engine has. Format side: `c2_formats::mee`.
//!
//! The dialect's AI families are ported (`crate::dino::huntable`, `mee_*`):
//! the shared huntable AI, T-Rex, ambients, flyers (the wary one too),
//! brachiosaurs, fish and Mosasaurus, Ichthyornis, and the AI 28 flyer
//! (Titan). [`family`] runs the rest as the closest original AI: Micro
//! (switched off upstream); poacher and dog (multiplayer only) are not
//! placed.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use alloc::{
    borrow::ToOwned,
    boxed::Box,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use c2_formats::mee::{flag, Hunt, Tables};
use c2_formats::res_txt::{c_atof, c_atoi, Block, CharacterDef, Entry, ResData, ResTxt, WeaponDef};

use crate::dino::mee::{is_ported, DeathType, IdleGroup, KillType, MeeInfo};
use crate::dino::{ai, Species, Tuning};

/// The original AI a dialect AI number runs as for now, `None` if none fits
/// (`Core/Constants.h` lists the dialect's numbers).
pub fn family(mee_ai: i32) -> Option<i32> {
    Some(match mee_ai {
        0..=5 => mee_ai,
        // PIG: an ambient grazer, like Moschops.
        6 => ai::MOSH,
        10..=18 => mee_ai,
        // PACH, HOG, DEER: herbivores that flee.
        19 | 21 | 24 => ai::PARA,
        // BRONT, MAMM, LANDBRACH: big herbivores.
        20 | 26 | 35 => ai::STEGO,
        // RHINO.
        23 => ai::ANKY,
        // WOLF, MICRO: small pack hunters.
        22 | 29 => ai::VELO,
        // SMILO, BEAR.
        25 | 27 => ai::ALLO,
        // TITAN (it runs its own AI; this is the nearest original).
        28 => ai::CERAT,
        // BRACH, BRACHDANGER.
        30 | 34 => ai::BRACH,
        // ICTH: a sea bird.
        31 => ai::PTERA,
        // FISH, MOSA, POACHER, HUNTDOG and anything else.
        _ => return None,
    })
}

/// A hunt's data from a dialect `_RES.TXT`.
pub struct MeeHunt {
    /// Characters and weapons as the engine would load them for this hunt.
    pub res: ResData,
    pub tables: Tables,
}

/// The dialect renamed some weapon keys (manual, "Note: As of 1.1.0").
/// `land_fall` is a bullet's drop, not the original's crossbow flag: it
/// stays for [`crate::game::MeeWeapon`].
fn vanilla_weapon_keys(b: &Block) -> Block {
    let mut b = b.clone();
    for e in &mut b.entries {
        let k = match e.key.to_ascii_lowercase().as_str() {
            "land_power" => "power",
            "land_prec" => "prec",
            "pic1" => "pic",
            _ => continue,
        };
        *e = Entry {
            key: k.into(),
            value: e.value.clone(),
        };
    }
    b
}

#[cfg(test)]
pub(crate) fn vanilla_keys_for_test(b: &Block) -> Block {
    vanilla_weapon_keys(b)
}

/// `_RES.TXT` resolved for hunt `h`.
pub fn read(res: &ResTxt, h: &Hunt) -> MeeHunt {
    let tables = Tables::read(res, h);
    let weapons = res
        .section("weapons")
        .map(|s| {
            s.blocks
                .iter()
                .map(|b| {
                    WeaponDef::from_block(&vanilla_weapon_keys(&c2_formats::mee::resolve(b, h)))
                })
                .collect()
        })
        .unwrap_or_default();
    let characters = tables
        .characters
        .iter()
        .map(|c| CharacterDef::from_block(&c.block))
        .collect();
    MeeHunt {
        res: ResData {
            weapons,
            characters,
            prices: None,
        },
        tables,
    }
}

/// Picked animals come on any map (owner's rule). Keep authored selected
/// spawns when active here; otherwise add a map-wide selected group, keeping
/// passive roaming spawns. Never infer target groups from unrelated residents.
pub fn spawn_picked_anywhere(res: &ResTxt, h: &Hunt, tables: &mut Tables, extra: &[usize]) {
    let raw = res.section("characters").map_or(&[][..], |s| &s.blocks);
    let slot = |i: usize, b: &Block| c2_formats::mee::menu_slot(raw.get(i), b);
    let unpicked = Tables::read(
        res,
        &Hunt {
            picked: c2_formats::bits::Bits::NONE,
            ..*h
        },
    );
    let selected: Vec<usize> = tables
        .characters
        .iter()
        .enumerate()
        .filter(|(i, c)| {
            c.block.get(&["ai"]).map(c_atoi).is_some_and(|a| a >= 10)
                && (slot(*i, &c.block).is_some_and(|k| h.picked.has(k)) || extra.contains(i))
        })
        .map(|(i, _)| i)
        .collect();
    // Resolve identity for every animal, including unselected roamers. The
    // authored `radar` flag is radar visibility only and is left as written
    // (`game::radar`): picking never rewrites it. One
    // marked unselectable (-2) has no slot either: -1 here as well.
    for (i, c) in tables.characters.iter_mut().enumerate() {
        let identity = slot(i, &c.block).map_or(-1, |s| s as i32);
        c.block
            .entries
            .retain(|e| !e.key.eq_ignore_ascii_case("menuSlot"));
        c.block.entries.push(Entry {
            key: "menuSlot".into(),
            value: identity.to_string(),
        });
    }
    let mut fallback = None;
    for &i in &selected {
        let c = &tables.characters[i];
        let off = unpicked.characters.get(i);
        // An authored "when selected" spawn on this map takes priority.
        // Passive roaming groups cannot guarantee a place for the target.
        let in_target = c.spawn.iter().any(|l| {
            tables.spawn_groups.get(l.group).is_some_and(|g| g.max > 0)
                && off.is_none_or(|c| !c.spawn.contains(l))
        }) || c.packs.iter().any(|l| {
            tables.pack_groups.get(l.group).is_some_and(|p| {
                p.spawn
                    .iter()
                    .any(|s| tables.spawn_groups.get(s.group).is_some_and(|g| g.max > 0))
            }) && off.is_none_or(|c| !c.packs.contains(l))
        });
        if !in_target {
            let group = *fallback.get_or_insert_with(|| {
                let index = tables.spawn_groups.len();
                let count = selected.len().max(12) as i32;
                tables.spawn_groups.push(c2_formats::mee::SpawnGroup {
                    min: count,
                    max: count + 1,
                    rate: 0.5,
                    density_multi: 4,
                    regions: vec![c2_formats::mee::Region {
                        xmin: 12,
                        xmax: 988,
                        ymin: 12,
                        ymax: 988,
                    }],
                    ..Default::default()
                });
                index
            });
            tables.characters[i]
                .spawn
                .push(c2_formats::mee::SpawnLink { group, ratio: 1.0 });
        }
    }
}

/// [`read`] then [`spawn_picked_anywhere`]; a picked animal whose data is
/// only given per map (a placeholder model, `blank.car`, or no health,
/// elsewhere) takes the first of its maps' sets: whatever that map's
/// `overwrite areaN` brings (model, health, radius, trophy, death
/// animations), not the model alone. The placeholder's own values (health
/// 0, clip numbers made for the placeholder) are not the animal's, and an
/// animal with no health is born dead.
pub fn read_picked_anywhere(res: &ResTxt, h: &Hunt, extra: &[usize]) -> MeeHunt {
    let mut m = read(res, h);
    let raw = res.section("characters").map_or(&[][..], |s| &s.blocks);
    for i in 0..m.tables.characters.len() {
        let picked = c2_formats::mee::menu_slot(raw.get(i), &m.tables.characters[i].block)
            .is_some_and(|k| h.picked.has(k))
            || extra.contains(&i);
        // Not defined here: a placeholder model, or no health (all its
        // values are given per map).
        let undefined = m.res.characters.get(i).is_some_and(|d| {
            d.file
                .as_deref()
                .is_some_and(|f| f.to_ascii_lowercase().ends_with("blank.car"))
                || d.health.unwrap_or(0) <= 0
        });
        if !(picked && undefined) {
            continue;
        }
        let Some(raw) = raw.get(i) else { continue };
        let Some(target) = map_model_hunt(raw, "", h) else {
            continue;
        };
        let block = c2_formats::mee::resolve(&for_map_of(raw, h), &target);
        m.res.characters[i] = CharacterDef::from_block(&block);
        m.tables.characters[i].block = block;
    }
    spawn_picked_anywhere(res, h, &mut m.tables, extra);
    m
}

/// `raw` without the area-specific pick tweaks (`overwrite charN areaM`)
/// of maps other than this hunt's: they belong to their own map, and
/// resolving the animal for another map's model must not bring them here.
fn for_map_of(raw: &Block, h: &Hunt) -> Block {
    let mut b = raw.clone();
    let drop: Vec<bool> = b
        .subs
        .iter()
        .map(|s| {
            let n = &s.name;
            n.contains("area") && n.contains("char") && !c2_formats::mee::applies(n, h)
        })
        .collect();
    let mut k = 0;
    b.subs.retain(|_| {
        k += 1;
        !drop[k - 1]
    });
    b
}

/// The map (area and time of day) of the first model or health a raw
/// entry's area blocks give it (not a placeholder), as a hunt picking what `h` picks.
/// `header` is the enclosing conditional blocks' headers.
fn map_model_hunt(b: &Block, header: &str, h: &Hunt) -> Option<Hunt> {
    b.subs.iter().find_map(|s| {
        let header = format!("{header} {}", s.name);
        // A block that names a placeholder file (`blank.car`) brings no
        // model, whatever health it gives: it is a trophy-room override
        // (Fallen Kings' `overwrite area9`, a name with no hunt map) and the
        // animal stays on its own placeholder, as in the original.
        let own = s.name.contains("area")
            && match s.block.get(&["file"]) {
                Some(f) => !f
                    .trim()
                    .trim_matches('\'')
                    .to_ascii_lowercase()
                    .ends_with("blank.car"),
                None => s.block.get(&["health"]).is_some_and(|v| c_atoi(v) > 0),
            };
        if own {
            let num = |tag: &str| {
                header
                    .split_whitespace()
                    .find_map(|t| t.strip_prefix(tag)?.parse::<u32>().ok())
            };
            return Some(Hunt {
                area: num("area").or(h.area),
                time: num("time").map_or(h.time, |t| t as u8),
                picked: h.picked,
            });
        }
        map_model_hunt(&s.block, &header, h)
    })
}

/// Whether a roaming entry is one to offer for picking: named (one game
/// keeps hidden creatures as `?`), with a model (not its `blank.car`
/// placeholder), and not marked never offered (`menuSlot = -2`, the
/// species registry's unselectable animals). The others still roam where
/// their tables put them.
pub fn offered(b: &Block) -> bool {
    let name = b.get(&["name"]).unwrap_or_default();
    let file = b.get(&["file"]).unwrap_or_default().to_ascii_lowercase();
    let never = b
        .get(&["menuSlot"])
        .is_some_and(|n| c_atoi(n) == c2_formats::mee::MENU_SLOT_UNSELECTABLE);
    name.chars().any(char::is_alphabetic)
        && !file.trim().trim_matches('\'').ends_with("blank.car")
        && !never
}

/// Whether character `i` in `tables` has a huntable roaming AI: normal
/// huntable AIs (`10..30`), or an aquatic dinosaur AI (`30..=34`) with a
/// score or a trophy spot (leaving out water ambients such as fish).
pub fn is_roaming_ai(tables: &Tables, i: usize, b: &Block) -> bool {
    let Some(ai) = b.get(&["ai"]).map(c_atoi) else {
        return false;
    };
    if (10..30).contains(&ai) {
        return true;
    }
    if (30..=34).contains(&ai) {
        let has_score = b.get(&["basescore"]).is_some_and(|v| c_atof(v) != 0.0);
        let has_trophy = tables.trophies.iter().any(|t| t.chars.contains(&i));
        return has_score || has_trophy;
    }
    false
}

/// The roaming add-ons of a dialect game (a huntable AI, `10..30`, or a
/// scored/trophy aquatic dinosaur AI, `30..=34`, with no menu slot,
/// [`c2_formats::mee::menu_slot`]: they only roam; not one marked
/// [`c2_formats::mee::MENU_SLOT_UNSELECTABLE`]): their character
/// indices, each with the menu slot it is picked by, from `first_slot`
/// on (after the menu's own).
pub fn roamers(res: &ResTxt, first_slot: usize) -> Vec<(usize, usize)> {
    let raw = res.section("characters").map_or(&[][..], |s| &s.blocks);
    let all = Tables::read(
        res,
        &Hunt {
            area: None,
            time: 1,
            picked: c2_formats::bits::Bits::ALL,
        },
    );
    all.characters
        .iter()
        .enumerate()
        .filter(|&(i, c)| {
            let roams = c2_formats::mee::menu_identity(raw.get(i), &c.block)
                == c2_formats::mee::MenuIdentity::Roaming;
            roams && is_roaming_ai(&all, i, &c.block) && offered(&c.block)
        })
        .map(|(i, _)| i)
        .zip(first_slot..c2_formats::bits::Bits::LEN - 10)
        .collect()
}

/// The picked roamers' characters (`roamers`: (character, slot); their slot
/// in `h.picked`), for [`read_picked_anywhere`]'s `extra`.
pub fn picked_roamers(h: &Hunt, roamers: &[(usize, usize)]) -> Vec<usize> {
    roamers
        .iter()
        .filter(|&&(_, slot)| h.picked.has(slot))
        .map(|&(i, _)| i)
        .collect()
}

/// A hunt as played, on every platform: [`read_picked_anywhere`] brings
/// the picked animals and picked roamers (`roamers`: (character, slot)) to
/// this map, then [`pick_roamers`] gives each picked roamer its slot as
/// both `callNo` and `menuSlot`, so it is a target like a menu animal.
pub fn read_hunt(res: &ResTxt, h: &Hunt, roamers: &[(usize, usize)]) -> MeeHunt {
    let chars = picked_roamers(h, roamers);
    let mut m = read_picked_anywhere(res, h, &chars);
    pick_roamers(h, &mut m.tables, roamers);
    m
}

/// Picked roamers take their slot as `callNo`, so they hunt as menu
/// animals (after [`read_picked_anywhere`] brought them to this map).
pub fn pick_roamers(h: &Hunt, tables: &mut Tables, roamers: &[(usize, usize)]) {
    for &(i, slot) in roamers.iter().filter(|&&(_, slot)| h.picked.has(slot)) {
        if let Some(c) = tables.characters.get_mut(i) {
            c.block.entries.push(Entry {
                key: "callNo".into(),
                value: slot.to_string(),
            });
            c.block
                .entries
                .retain(|e| !e.key.eq_ignore_ascii_case("menuSlot"));
            c.block.entries.push(Entry {
                key: "menuSlot".into(),
                value: slot.to_string(),
            });
        }
    }
}

fn index(b: &Block, key: &str) -> Option<usize> {
    b.get(&[key])
        .map(c_atoi)
        .filter(|&v| v >= 0)
        .map(|v| v as usize)
}

/// `radR/radG/radB` (`atoi`, each a byte), `None` when none is given.
fn radar_rgb(b: &Block) -> Option<[u8; 3]> {
    rgb_keys(b, ["radR", "radG", "radB"])
}

/// Three colour keys (`atoi`, each a byte), `None` when none is given.
fn rgb_keys(b: &Block, keys: [&str; 3]) -> Option<[u8; 3]> {
    let ch = |k: &str| b.get(&[k]).map(c_atoi);
    let [r, g, bl] = keys.map(ch);
    (r.is_some() || g.is_some() || bl.is_some())
        .then(|| [r, g, bl].map(|v| v.unwrap_or(0).clamp(0, 255) as u8))
}

/// A character's overrides (`ScriptParser.cpp: ReadCharacterLine`).
pub fn tuning(b: &Block) -> Tuning {
    let speed = |k: &str| b.get(&[k]).map(c_atof);
    let death = b.subs_named("deathtype").next();
    let mee_ai = b.get(&["ai"]).map(c_atoi);
    let lo = b.get(&["mindepth"]).map(c_atoi);
    let hi = b.get(&["maxdepth"]).map(c_atoi);
    Tuning {
        menu_slot: b.get(&["menuSlot"]).map(c_atoi),
        run: index(b, "runAnim"),
        walk: index(b, "walkAnim"),
        swim: index(b, "swimAnim"),
        jump: index(b, "jumpAnim"),
        slide: index(b, "slideAnim"),
        die: death.and_then(|d| index(d, "dieAnim")),
        sleep: death.and_then(|d| index(d, "sleepAnim")),
        idles: b
            .subs_named("idlegroup")
            .next()
            .map(|g| {
                g.all("anim")
                    .map(c_atoi)
                    .filter(|&a| a >= 0)
                    .map(|a| a as usize)
                    .collect()
            })
            .unwrap_or_default(),
        run_speed: speed("runspd"),
        walk_speed: speed("wlkspd"),
        swim_speed: speed("swmspd"),
        jump_speed: speed("jmpspd"),
        radar: flag(b, "radar"),
        radar_rgb: radar_rgb(b),
        mystery: flag(b, "Mystery") == Some(true),
        hide_binoc: flag(b, "HideBinoc") == Some(true),
        radar_dot_rgb: rgb_keys(b, ["radarDotR", "radarDotG", "radarDotB"]),
        radar_hide: flag(b, "radarHide") == Some(true),
        radar_always: flag(b, "radarAlways") == Some(true),
        radar_color_of: index(b, "radarColorOf"),
        mee_ai,
        source_ai: b.get(&["sourceAi"]).map(c_atoi),
        // A missing bound is 0, as the engine's zeroed entry has it.
        depth: (lo.is_some() || hi.is_some()).then(|| (lo.unwrap_or(0), hi.unwrap_or(0))),
        // Bound across the tables, not by the block: [`tune`] sets it.
        trophy_spot: false,
        dont_bend: flag(b, "dontBend") == Some(true),
        ..Default::default()
    }
}

fn truthy(v: &str) -> bool {
    v.contains("TRUE")
}

/// One `key = value` line of a character (`ReadCharacterLine`). Every
/// `xxxAnim` takes a logical phase, used or not, so the numbering (and the
/// phase 0 that a missing key falls back to) matches the original.
fn info_line(m: &mut MeeInfo, key: &str, v: &str) {
    let k = key.to_ascii_lowercase();
    let anim = c_atoi(v);
    match k.as_str() {
        // The engine reads these four as decimals (`atof`).
        "camyland" => m.cam_y = Some(c_atof(v)),
        "camywater" => m.cam_y_water = Some(c_atof(v)),
        "cambaseland" => m.cam_base = Some(c_atof(v)),
        "cambasewater" => m.cam_base_water = Some(c_atof(v)),
        "runanim" => m.run = m.add_anim(anim),
        "walkanim" => m.walk = m.add_anim(anim),
        "swimanim" => m.swim = m.add_anim(anim),
        "jumpanim" => m.jump = m.add_anim(anim),
        "slideanim" => m.slide = m.add_anim(anim),
        "lookanim" | "fishidleanim" => {
            let p = m.add_anim(anim);
            m.looks.push(p);
        }
        "smellanim" => {
            let p = m.add_anim(anim);
            m.smells.push(p);
        }
        "roaranim" => {
            let p = m.add_anim(anim);
            m.roars.push(p);
        }
        "flyanim" => m.fly = m.add_anim(anim),
        "glideanim" => m.glide = m.add_anim(anim),
        "waterdanim" => {
            let p = m.add_anim(anim);
            m.water_dies.push(p);
        }
        "takeoffanim" => m.takeoff = m.add_anim(anim),
        "landanim" => m.land = m.add_anim(anim),
        "shakelanim" => m.shake_land = m.add_anim(anim),
        "shakewanim" => m.shake_water = m.add_anim(anim),
        "tkfspd" => m.takeoff_speed = c_atof(v),
        "lndspd" => m.land_speed = c_atof(v),
        "diveanim" => m.dive = m.add_anim(anim),
        "climbanim" | "fireanim" | "pauseanim" | "reloadanim" => {
            m.add_anim(anim);
        }
        "divspd" => m.dive_speed = c_atof(v),
        "flydist" => m.fly_dist = c_atoi(v),
        "flyspd" => m.fly_speed = c_atof(v),
        "gldspd" => m.glide_speed = c_atof(v),
        "mindepth" | "minalt" => m.min_depth = c_atoi(v),
        "maxdepth" | "maxalt" => m.max_depth = c_atoi(v),
        "runspd" => m.run_speed = c_atof(v),
        "wlkspd" => m.walk_speed = c_atof(v),
        "swmspd" => m.swim_speed = c_atof(v),
        "jmpspd" => m.jump_speed = c_atof(v),
        "killdist" => m.kill_dist = c_atoi(v),
        "hunterfile" => m.hunter_file = Some(v.trim().trim_matches('\'').to_string()),
        "aggress" => m.aggress = c_atoi(v),
        "defensive" => m.defensive = truthy(v),
        "fearshothear" => m.fear_hear_shot = truthy(v),
        "fearshothit" => m.fear_shot = truthy(v),
        "weaverange" => m.weave_range = c_atof(v),
        "alarmcall" => m.alarm_call = usize::try_from(c_atoi(v)).ok(),
        "dontweave" => m.dont_weave = truthy(v),
        "canswim" => m.can_swim = truthy(v),
        "waterlevel" => m.water_level = c_atoi(v),
        "morphtime" => m.morph_time = c_atof(v),
        "hpa" => m.health_a = c_atoi(v),
        "trexobjcollide" => m.trex_obj_collide = truthy(v),
        "dash" => m.dash = truthy(v),
        "collisiondist" => m.collision_dist = c_atoi(v),
        "runrotatespeed" => m.rot_speed_multi = c_atof(v),
        "dangerfish" => m.danger_fish = truthy(v),
        "dontswimaway" => m.dont_swim_away = truthy(v),
        "jumprange" => m.jump_range = c_atoi(v),
        "spcdepth" => m.spacing_depth = c_atoi(v),
        "callno" => m.call_no = c_atoi(v),
        "fearcall" => {
            let n = c_atoi(v);
            if !m.fear_calls.contains(&n) {
                m.fear_calls.push(n);
            }
        }
        "dontfear" => {
            let n = c_atoi(v);
            m.fear_calls.retain(|&f| f != n);
        }
        _ => m.read_spray(&k, v),
    }
}

/// A nested block of a character (`ReadKillTypeInfo`, `ReadDeathTypeInfo`,
/// `ReadIdleGroupInfo`, `ReadIdle2GroupInfo`).
fn info_sub(m: &mut MeeInfo, name: &str, b: &Block) {
    let name = name.to_ascii_lowercase();
    let lines = || {
        b.entries
            .iter()
            .map(|e| (e.key.to_ascii_lowercase(), &e.value))
    };
    if name.contains("killtype") {
        let mut k = KillType {
            anim: usize::MAX,
            ..Default::default()
        };
        for (key, v) in lines() {
            match key.as_str() {
                "hunteranim" => k.hunter_anim = c_atoi(v),
                "huntercarryanim" => k.hunter_carry_anim = Some(c_atoi(v)),
                "hunteroffset" => k.offset = c_atoi(v) as f32,
                "eatanim" => k.anim = m.add_anim(c_atoi(v)),
                "huntersync" => k.hunter_sync = truthy(v),
                "carrycorpse" => k.carry_corpse = truthy(v),
                "dontloop" => k.dont_loop = truthy(v),
                "scream" => k.scream = truthy(v),
                _ => {}
            }
        }
        m.kill_types.push(k);
    } else if name.contains("deathtype") {
        // An omitted sleep clip must not alias logical phase zero (often
        // running), or a shot animal is treated as already dead/asleep.
        let mut d = DeathType {
            no_sleep: b.get(&["sleepAnim"]).is_none(),
            ..Default::default()
        };
        for (key, v) in lines() {
            match key.as_str() {
                "dieanim" => d.die = m.add_anim(c_atoi(v)),
                "sleepanim" => d.sleep = m.add_anim(c_atoi(v)),
                "fallanim" => d.fall = m.add_anim(c_atoi(v)),
                "nosleep" => d.no_sleep = truthy(v) || b.get(&["sleepAnim"]).is_none(),
                _ => {}
            }
        }
        m.death_types.push(d);
    } else if name.contains("idlegroup") || name.contains("waterigroup") {
        let mut g = IdleGroup::default();
        for (key, v) in lines() {
            match key.as_str() {
                "startchance" => g.start = c_atof(v),
                "endchance" => g.end = c_atof(v),
                "randomstarting" => g.start_on_any = truthy(v),
                "randomending" => g.end_on_any = truthy(v),
                "instantrepeat" => g.instant_repeat = truthy(v),
                "anim" => g.anims.push(m.add_anim(c_atoi(v))),
                _ => {}
            }
        }
        if name.contains("idlegroup") {
            m.idle_groups.push(g);
        } else {
            m.idle2_groups.push(g);
        }
    }
}

/// A resolved character block as the dialect's species data.
pub fn info(b: &Block, mee_ai: i32) -> MeeInfo {
    let mut m = MeeInfo::new(mee_ai);
    let mut subs = b.subs.iter().peekable();
    for (i, e) in b.entries.iter().enumerate() {
        while let Some(s) = subs.next_if(|s| s.at <= i) {
            info_sub(&mut m, &s.name, &s.block);
        }
        info_line(&mut m, &e.key, &e.value);
    }
    for s in subs {
        info_sub(&mut m, &s.name, &s.block);
    }
    m
}

/// An original-engine entry in a dialect game: one of the original's AIs
/// and no animation layout at all (a standalone's stock replacement merged
/// over the Modder's Edition, `runspeed`/`kradius` keys it doesn't read). The
/// dialect can't run it (no gait, speed or kill distance), so it keeps the
/// original AI, as the merger's `nativeAI` marks it.
fn native_block(b: &Block, ai_id: i32) -> bool {
    let anim = |k: &str| k.to_ascii_lowercase().ends_with("anim");
    let anim_sub = |n: &str| {
        let n = n.trim().to_ascii_lowercase();
        ["idlegroup", "idle2group", "deathtype", "killtype"].contains(&n.as_str())
    };
    (1..=18).contains(&ai_id)
        && !b.entries.iter().any(|e| anim(&e.key))
        && !b.subs.iter().any(|s| anim_sub(&s.name))
}

/// Gives loaded species their dialect data. AIs with the dialect's own
/// behaviour ported ([`is_ported`]) run it; the rest run as their
/// [`family`] with [`Tuning`] overrides (AI -1, never placed, when there is
/// none).
pub fn tune(species: &mut [Species], tables: &Tables) {
    for (i, (s, c)) in species.iter_mut().zip(&tables.characters).enumerate() {
        s.tuning = tuning(&c.block);
        s.tuning.trophy_spot = tables.trophies.iter().any(|t| t.chars.contains(&i));
        // The dialect reads the score as a decimal (`basescore = 7.5`).
        if let Some(v) = c.block.get(&["basescore"]) {
            s.info.base_score = c_atof(v);
        }
        if flag(&c.block, "nativeAI") == Some(true) || native_block(&c.block, s.info.ai) {
            continue;
        }
        let mee_ai = s.tuning.mee_ai.unwrap_or(s.info.ai);
        // The dialect has AIs past 18 of its own.
        s.stock_ai = None;
        if is_ported(mee_ai) {
            s.info.ai = mee_ai;
            s.mee = Some(Box::new(info(&c.block, mee_ai)));
        } else {
            s.info.ai = family(mee_ai).unwrap_or(-1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RES: &str = "characters {\n{\n name = 'Wolf'\n ai = 22\n runAnim = 3\n walkAnim = 1\n\
 runspd = 1.5\n killdist = 300\n fearShotHit = TRUE\n\
 killtype {\n  hunterAnim = 3\n  hunterOffset = 150\n  eatAnim = 7\n  scream = FALSE\n }\n\
 deathtype {\n  dieAnim = 5\n  sleepAnim = 6\n }\n\
 idlegroup {\n  startChance = 0.5\n  anim = 2\n  anim = 4\n }\n\
 jumpAnim = 8\n}\n}\n.\n";

    #[test]
    fn tuning_marks_the_animals_the_trophy_tables_bind() {
        let res = ResTxt::parse(
            "trophytable {\n trophygroup {\n  tropinfo {\n   tropPos = 3\n  }\n }\n}\n\
             characters {\n{\n name = 'Eel'\n ai = 32\n tropgroup = 0\n}\n\
             {\n name = 'Fry'\n ai = 32\n}\n\
             {\n name = 'Mosa'\n ai = 33\n tropinfo {\n  tropPos = 9\n }\n}\n}\n.\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let h = Hunt {
            area: None,
            time: 1,
            picked: c2_formats::bits::Bits::NONE,
        };
        let m = read(&res, &h);
        let mut species: Vec<Species> = m
            .res
            .characters
            .iter()
            .map(|d| Species {
                info: crate::dino::DinoInfo::from_def(d),
                variant: None,
                record_as: None,
                record_guarded: false,
                trophy_id: None,
                hunt_price: None,
                tuning: Tuning::default(),
                mee: None,
                ani_time: Vec::new(),
                frames: Vec::new(),
                kps: Vec::new(),
                anifx: Vec::new(),
                stock_ai: None,
                size: 0.0,
                bites: Default::default(),
                names: Vec::new(),
                sounds: 0,
                height: 0.0,
            })
            .collect();
        tune(&mut species, &m.tables);
        let spots: Vec<bool> = species.iter().map(|s| s.tuning.trophy_spot).collect();
        assert_eq!(spots, [true, false, true]);
    }

    #[test]
    fn an_unselectable_animal_is_never_offered_but_still_roams() {
        let res = ResTxt::parse(
            "spawntable {\n spawngroup {\n  spawnmax = 4\n }\n}\n\
             characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
             {\n name = 'Raptor'\n file = 'raptor.car'\n ai = 13\n menuSlot = -1\n spawninfo {\n  spawngroup = 0\n  spawnratio = 1\n }\n}\n\
             {\n name = 'Troodon'\n file = 'troodon.car'\n ai = 13\n menuSlot = -2\n spawninfo {\n  spawngroup = 0\n  spawnratio = 1\n }\n}\n}\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let t = Tables::read(
            &res,
            &Hunt {
                area: Some(1),
                time: 1,
                picked: c2_formats::bits::Bits::NONE,
            },
        );
        assert!(offered(&t.characters[1].block));
        assert!(!offered(&t.characters[2].block));
        assert!(t.characters[2].spawns(), "it keeps its own spawns");
        assert_eq!(roamers(&res, 20), [(1, 20)]);
    }

    #[test]
    fn a_scored_aquatic_roams_as_a_pickable_target_and_an_unscored_one_does_not() {
        let animal = |name: &str, ai: i32, extra: &str| {
            format!("{{\n name = '{name}'\n file = '{name}.car'\n ai = {ai}\n{extra}\n}}\n")
        };
        let text = format!(
            "characters {{\n{{\n name = 'Hunter'\n ai = 0\n}}\n{}{}{}{}}}\n",
            animal("Scored", 32, " basescore = 10"),
            animal("Fish", 33, " basescore = 0"),
            animal("Wader", 30, " basescore = 5"),
            animal("Spotted", 31, " basescore = 0\n tropinfo {\n  x = 1\n }"),
        );
        let res = ResTxt::parse(&text).unwrap_or_else(|e| panic!("{e}"));
        let slots: Vec<usize> = roamers(&res, 20).iter().map(|r| r.0).collect();
        assert_eq!(
            slots,
            [1, 3, 4],
            "the unscored fish stays out, offered or not"
        );
    }

    #[test]
    fn roamers_fill_slots_up_to_the_top_without_collision() {
        let mut text = String::from("characters {\n{\n name = 'Hunter'\n ai = 0\n}\n");
        for i in 0..600 {
            text += &format!("{{\n name = 'R{i}'\n file = 'r.car'\n ai = 13\n menuSlot = -1\n}}\n");
        }
        text += "}\n";
        let res = ResTxt::parse(&text).unwrap_or_else(|e| panic!("{e}"));
        let r = roamers(&res, 502);
        // Slots 502..=1013 only: call id 1023 is the last.
        assert_eq!(r.len(), 1014 - 502);
        assert_eq!(r.last().map(|&(_, s)| s), Some(1013));
        let mut slots: Vec<usize> = r.iter().map(|&(_, s)| s).collect();
        slots.dedup();
        assert_eq!(slots.len(), r.len());
    }

    #[test]
    fn selected_animal_spawns_when_map_disables_all_groups() {
        let res = ResTxt::parse("characters {\n{\n name = 'Visitor'\n ai = 14\n menuSlot = 0\n radar = FALSE\n spawngroup {\n spawnmin = 0\n spawnmax = 0\n }\n}\n}\n").unwrap_or_else(|e| panic!("{e}"));
        let h = Hunt {
            area: Some(30),
            time: 1,
            picked: c2_formats::bits::Bits::bit(0),
        };
        let m = read_picked_anywhere(&res, &h, &[]);
        let c = &m.tables.characters[0];
        assert!(c
            .spawn
            .iter()
            .any(|l| m.tables.spawn_groups[l.group].min > 0));
        assert_eq!(
            c.block.get(&["radar"]),
            Some("FALSE"),
            "picking keeps the authored flag"
        );
        let off = read_picked_anywhere(
            &res,
            &Hunt {
                picked: c2_formats::bits::Bits::NONE,
                ..h
            },
            &[],
        );
        assert!(!off.tables.characters[0]
            .spawn
            .iter()
            .any(|l| off.tables.spawn_groups[l.group].min > 0));
    }

    #[test]
    fn an_animal_picked_by_its_overwrite_comes_on_another_games_map() {
        // As one game writes its menu animals (no call, its "when picked"
        // block and its model tied to its own map), here on map 2.
        let res = ResTxt::parse(
            "spawntable {\n spawngroup {\n  spawnmax = 4\n }\n}\n\
             characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
             {\n name = 'Local'\n ai = 12\n callNo = 1\n spawninfo {\n  spawngroup = 0\n  spawnratio = 1\n }\n}\n\
             {\n name = 'Visitor'\n file = 'blank.car'\n ai = 14\n callNo = -5 1\n\
             overwrite char0 area1 {\n  radar = TRUE\n  spawninfo {\n   spawngroup = 0\n   spawnratio = 1\n  }\n }\n\
             overwrite area1 {\n  file = 'own/visitor.car'\n }\n}\n}\n.\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let h = Hunt {
            area: Some(2),
            time: 1,
            picked: c2_formats::bits::Bits::bit(0),
        };
        let m = read_picked_anywhere(&res, &h, &[]);
        let v = &m.tables.characters[2];
        assert_eq!(v.spawn.len(), 1, "joins this map's targets");
        // Its area-1 mark does not apply here, and picking writes none.
        assert_eq!(v.block.get(&["radar"]), None);
        assert_eq!(m.res.characters[2].file.as_deref(), Some("own/visitor.car"));
        // Not picked: stays away, as its game has it.
        let off = Hunt {
            picked: c2_formats::bits::Bits::bit(1),
            ..h
        };
        assert!(read_picked_anywhere(&res, &off, &[]).tables.characters[2]
            .spawn
            .is_empty());
        assert!(roamers(&res, 2).is_empty(), "a menu animal, not a roamer");
    }

    /// One game's menu animal: the base block is for a placeholder model
    /// (health 0, its own clip numbers) and each map's `overwrite` brings
    /// the real model, health and death animations.
    const PER_MAP_ANIMAL: &str = "spawntable {\n spawngroup {\n  spawnmax = 4\n }\n}\n\
        characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
        {\n name = 'Visitor'\n file = 'blank.car'\n ai = 17\n callNo = -5 1\n health = 0\n\
        deathtype {\n  dieAnim = 1\n  sleepAnim = 2\n }\n\
        overwrite char1 {\n  radar = TRUE\n }\n\
        overwrite area3 time2 {\n  file = 'own/visitor.car'\n  health = 15\n  radius = 256\n  \
        deathtype {\n   dieAnim = 3\n   sleepAnim = 4\n  }\n }\n}\n\
        {\n name = 'Grazer'\n file = 'own/grazer.car'\n ai = 10\n callNo = 0\n\
        overwrite area1 {\n  health = 9\n  deathtype {\n   dieAnim = 4\n  }\n }\n}\n}\n";

    fn per_map_hunt(area: u32, picked: usize) -> MeeHunt {
        let res = ResTxt::parse(PER_MAP_ANIMAL).unwrap_or_else(|e| panic!("{e}"));
        let h = Hunt {
            area: Some(area),
            time: 1,
            picked: c2_formats::bits::Bits::bit(picked),
        };
        read_picked_anywhere(&res, &h, &[])
    }

    #[test]
    fn a_picked_animal_elsewhere_takes_its_maps_whole_set_not_just_the_model() {
        // Picked on map 1 (it lives on map 3): model, health, radius and
        // death clips come together, so it is not born dead with the
        // placeholder's clip numbers.
        let m = per_map_hunt(1, 1);
        let d = &m.res.characters[1];
        assert_eq!(d.file.as_deref(), Some("own/visitor.car"));
        assert_eq!(d.health, Some(15));
        let die = m.tables.characters[1]
            .block
            .subs
            .iter()
            .find(|s| s.name == "deathtype")
            .and_then(|s| s.block.get(&["dieAnim"]));
        assert_eq!(die, Some("3"));
        assert_eq!(
            m.tables.characters[1].block.get(&["radar"]),
            Some("TRUE"),
            "its unconditional pick block still applies"
        );
        // Not picked: stays the placeholder, as before.
        let off = per_map_hunt(1, 0);
        assert_eq!(off.res.characters[1].health, Some(0));
    }

    #[test]
    fn a_placeholder_whose_only_map_block_names_a_placeholder_stays_on_its_own_file() {
        // Fallen Kings' `?` animal: `blank.car`, and one `overwrite area9`
        // (no hunt map) with a missing placeholder path and a health.
        let res = ResTxt::parse(
            "spawntable {\n spawngroup {\n  spawnmax = 4\n }\n}\n\
             characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
             {\n name = '?'\n file = 'blank.car'\n ai = 17\n callNo = -5 1\n health = 0\n\
             overwrite area9 {\n  file = 'MISSING/x.car'\n  health = 20\n }\n}\n}\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let h = Hunt {
            area: Some(1),
            time: 1,
            picked: c2_formats::bits::Bits::bit(1),
        };
        let m = read_picked_anywhere(&res, &h, &[]);
        assert_eq!(m.res.characters[1].file.as_deref(), Some("blank.car"));
        // The same block naming no file still counts for its health.
        let res = ResTxt::parse(
            "spawntable {\n spawngroup {\n  spawnmax = 4\n }\n}\n\
             characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
             {\n name = '?'\n file = 'blank.car'\n ai = 17\n callNo = -5 1\n health = 0\n\
             overwrite area3 {\n  file = 'blank.car'\n  health = 20\n }\n}\n}\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let m = read_picked_anywhere(&res, &h, &[]);
        assert_eq!(m.res.characters[1].file.as_deref(), Some("blank.car"));
        assert_eq!(m.res.characters[1].health, Some(0));
    }

    #[test]
    fn a_picked_animal_with_health_only_per_map_is_not_born_dead_elsewhere() {
        let m = per_map_hunt(2, 0);
        assert_eq!(m.res.characters[2].health, Some(9));
        // On its own map nothing changes.
        assert_eq!(per_map_hunt(1, 0).res.characters[2].health, Some(9));
    }

    #[test]
    fn roaming_add_ons_get_the_slots_after_the_menu_and_hunt_by_them() {
        let res = ResTxt::parse(
            "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
             {\n name = 'Raptor'\n ai = 12\n callNo = 0\n}\n\
             {\n name = 'Pig'\n ai = 1\n}\n\
             {\n name = 'Roamer'\n ai = 14\n callNo = 0\n menuSlot = -1\n}\n}\n.\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let roamers = roamers(&res, 1);
        assert_eq!(roamers, [(3, 1)]);
        let h = Hunt {
            area: Some(1),
            time: 1,
            picked: c2_formats::bits::Bits::bit(1),
        };
        let mut t = Tables::read(&res, &h);
        pick_roamers(&h, &mut t, &roamers);
        assert_eq!(t.characters[3].block.get(&["callNo"]), Some("1"));
        assert_eq!(tuning(&t.characters[3].block).menu_slot, Some(1));
        let unpicked = Hunt {
            picked: c2_formats::bits::Bits::bit(0),
            ..h
        };
        let mut t = Tables::read(&res, &unpicked);
        pick_roamers(&unpicked, &mut t, &roamers);
        assert_eq!(t.characters[3].block.get(&["callNo"]), Some("0"));
        assert_eq!(tuning(&t.characters[3].block).menu_slot, Some(-1));
    }

    /// `dontBend` is the animal's own, whatever AI it ends up running.
    #[test]
    fn dont_bend_reaches_the_species_rig() {
        let tuned = |line: &str| {
            let res = ResTxt::parse(&format!(
                "characters {{\n{{\n name = 'Eel'\n ai = 32\n{line}\n}}\n}}\n.\n"
            ))
            .unwrap_or_else(|e| panic!("{e}"));
            let h = Hunt {
                area: None,
                time: 1,
                picked: c2_formats::bits::Bits::NONE,
            };
            tuning(&read(&res, &h).tables.characters[0].block)
        };
        assert!(tuned(" dontBend = TRUE").dont_bend);
        assert!(!tuned(" dontBend = FALSE").dont_bend);
        assert!(!tuned("").dont_bend);
    }

    /// Genesis-like (docs/SPECIES-VARIANTS.md F5): Troodon's `callNo` is
    /// Stegosaurus's slot 0; its own tables spawn it on map 1 at night.
    fn troodon_res(marked: bool) -> ResTxt {
        let mark = if marked { " menuSlot = -2\n" } else { "" };
        ResTxt::parse(&format!(
            "spawntable {{\n spawngroup {{\n  spawnmin = 1\n  spawnmax = 2\n }}\n}}\n\
             characters {{\n{{\n name = 'Hunter'\n ai = 0\n}}\n\
             {{\n name = 'Stegosaurus (F)'\n ai = 12\n callNo = 0\n spawninfo {{\n  spawngroup = 0\n  spawnratio = 1\n }}\n}}\n\
             {{\n name = 'Troodon'\n file = 'troodon.car'\n ai = 14\n callNo = 0\n{mark}\
             overwrite area1 time2 {{\n  spawninfo {{\n   spawngroup = 0\n   spawnratio = 1\n  }}\n }}\n}}\n}}\n.\n"
        ))
        .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn an_unselectable_animal_is_never_picked_by_a_reused_call_number() {
        let picked = |area, time| Hunt {
            area: Some(area),
            time,
            picked: c2_formats::bits::Bits::bit(0),
        };
        // Today (no mark): picking Stegosaurus brings Troodon to map 2 by day.
        let m = read_picked_anywhere(&troodon_res(false), &picked(2, 1), &[]);
        assert!(m.tables.characters[2].spawns(), "baseline: F5");
        assert_eq!(tuning(&m.tables.characters[2].block).menu_slot, Some(0));

        let res = troodon_res(true);
        let m = read_picked_anywhere(&res, &picked(2, 1), &[]);
        let t = &m.tables.characters[2];
        assert!(!t.spawns(), "not picked, so not on map 2");
        assert_eq!(t.block.get(&["radar"]), None, "not a target");
        assert_eq!(tuning(&t.block).menu_slot, Some(-1));
        assert!(
            m.tables.characters[1].spawns(),
            "Stegosaurus is still picked"
        );
        assert!(roamers(&res, 1).is_empty(), "never offered as a roamer");
        // Its own rule still holds: map 1 at night, picked or not.
        for p in [c2_formats::bits::Bits::NONE, c2_formats::bits::Bits::bit(0)] {
            let night = Hunt {
                picked: p,
                ..picked(1, 2)
            };
            assert!(read_picked_anywhere(&res, &night, &[]).tables.characters[2].spawns());
            let day = Hunt {
                picked: p,
                ..picked(1, 1)
            };
            assert!(!read_picked_anywhere(&res, &day, &[]).tables.characters[2].spawns());
        }
    }

    /// A dialect roamer: huntable AI, no `callNo`, no menu slot, its radar
    /// flag off (as the add-ons that failed `c2-cook --check` are written).
    const ROAMER_RES: &str = "characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
         {\n name = 'Raptor'\n ai = 12\n callNo = 0\n}\n\
         {\n name = 'Roamer'\n file = 'roamer.car'\n ai = 10\n radar = FALSE\n}\n}\n.\n";

    #[test]
    fn a_picked_roamer_is_resolved_under_its_slot() {
        // Regression: the 3DS pushed `callNo` after `read_picked_anywhere`
        // but kept its `menuSlot = -1`, so `Hunt::is_target` said no.
        let res = ResTxt::parse(ROAMER_RES).unwrap_or_else(|e| panic!("{e}"));
        let roamers = roamers(&res, 64);
        assert_eq!(roamers, [(2, 64)]);
        let h = Hunt {
            area: Some(1),
            time: 1,
            picked: c2_formats::bits::Bits::bit(64),
        };
        let m = read_hunt(&res, &h, &roamers);
        let b = &m.tables.characters[2].block;
        assert_eq!(tuning(b).menu_slot, Some(64));
        assert_eq!(
            b.get(&["radar"]),
            Some("FALSE"),
            "picking keeps the authored flag"
        );
        assert!(m.tables.characters[2].spawns(), "comes on this map");
        // Not picked: still a roamer, with no menu identity.
        let off = Hunt {
            picked: c2_formats::bits::Bits::bit(0),
            ..h
        };
        let m = read_hunt(&res, &off, &roamers);
        assert_eq!(tuning(&m.tables.characters[2].block).menu_slot, Some(-1));
    }

    #[test]
    fn info_numbers_phases_in_reading_order() {
        let res = ResTxt::parse(RES).unwrap_or_else(|e| panic!("{e}"));
        let b = &res
            .section("characters")
            .map(|s| &s.blocks[0])
            .cloned()
            .unwrap_or_default();
        let m = info(b, 22);
        // runAnim, walkAnim, then the blocks in place, then jumpAnim.
        assert_eq!(m.anim_index, vec![3, 1, 7, 5, 6, 2, 4, 8]);
        assert_eq!((m.run, m.walk, m.jump, m.swim), (0, 1, 7, 0));
        assert_eq!(m.kill_types.len(), 1);
        let k = m.kill_types[0];
        assert_eq!(
            (k.hunter_anim, k.offset, k.anim, k.scream),
            (3, 150.0, 2, false)
        );
        assert_eq!((m.death(0).die, m.death(0).sleep), (3, 4));
        assert_eq!(m.idle_groups[0].anims, vec![5, 6]);
        assert_eq!(m.idle_groups[0].start, 0.5);
        assert_eq!((m.run_speed, m.kill_dist, m.fear_shot), (1.5, 300, true));
        assert_eq!(m.morph_time, 1.0);
    }

    #[test]
    fn original_engine_entries_keep_their_original_ai_in_a_dialect_game() {
        // A standalone's stock Allosaurus merged over the Modder's Edition:
        // its own engine's keys, no animation layout.
        let stock = ResTxt::parse(
            "characters {\n{\n name = 'Allosaurus'\n file = 'allo.car'\n ai = 13\n runspeed = 1.2\n kradius = 256\n}\n}\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let b = &stock.section("characters").unwrap().blocks[0];
        assert!(native_block(b, 13));
        // The dialect's own entries, the hunter, and AIs past the original's do not.
        let own = ResTxt::parse(RES).unwrap_or_else(|e| panic!("{e}"));
        assert!(!native_block(
            &own.section("characters").unwrap().blocks[0],
            22
        ));
        assert!(!native_block(b, 0));
        assert!(!native_block(b, 19));
    }

    #[test]
    fn aquatic_dinos_are_roamers_while_water_ambients_are_not() {
        let res = ResTxt::parse(
            "trophytable {\n trophygroup {\n  tropinfo {\n   tropPos = 1\n  }\n }\n}\n\
             characters {\n\
             {\n name = 'Fish'\n file = 'fish.car'\n ai = 32\n}\n\
             {\n name = 'Mosasaurus'\n file = 'mosa.car'\n ai = 33\n basescore = 40\n}\n\
             {\n name = 'Eel'\n file = 'eel.car'\n ai = 32\n tropgroup = 0\n}\n\
             {\n name = 'HiddenMosa'\n file = 'hmosa.car'\n ai = 33\n basescore = 40\n menuSlot = -2\n}\n\
             }\n.\n",
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(roamers(&res, 10), [(1, 10), (2, 11)]);
    }
}
