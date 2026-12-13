//! `c2-pc script-test <TEST_DIR> <GAME_DIR> [--hunt]`: one conformance test
//! of the shared script API (`Herbivores/tests/script`), headless.
//!
//! The test mod runs alone, with a fresh save folder. A menu test runs from
//! the main menu; a hunt test (`--hunt`) then starts a hunt on the game's
//! first map with the hunt menu's first choices. Frames are 10 ms ticks of
//! game time. The mod's lines are printed; the run stops 3 seconds after
//! `TEST DONE`, or at the timeout, and fails on any `TEST FAIL`, a stopped
//! mod or no `TEST DONE`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use c2_core::dino::{Herd, PlaceOptions};
use c2_core::game::{GameEvent, Hunt, HuntInput, HuntOptions, Weapons};
use c2_core::player::Player;
use c2_core::rng::MsRand;
use c2_formats::bits::Bits;
use c2_script::Stage;

use super::{Output, Scripts};

/// Ticks a frame, as the hunt's (and the menus') tick.
const TICK_MS: i32 = c2_script::runtime::TICK_MS as i32;

/// Game time run after `TEST DONE`, seconds.
const AFTER_DONE_S: u32 = 3;

pub struct Args {
    pub test: PathBuf,
    pub hunt: bool,
    /// Game time, seconds.
    pub timeout_s: u32,
    pub seed: u32,
}

/// A folder of this run's own, removed afterwards.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs the test on the game folder `game` gives (made after the save
/// folder is swapped for a fresh one, so a recipe's pack is built there
/// too); whether it passed.
pub fn run(a: &Args, game: impl FnOnce() -> Result<PathBuf>) -> Result<bool> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let data = Scratch(
        std::env::temp_dir().join(format!("c2rs-script-test-{}-{stamp}", std::process::id())),
    );
    std::fs::create_dir_all(&data.0).with_context(|| format!("creating {}", data.0.display()))?;
    // Nothing of the player's own data is read or written.
    crate::save::isolate(data.0.clone());
    let game = game()?;
    run_in(a, &data.0, &game)
}

/// A synthetic game in the run's (fresh) data folder (`--synthetic`).
pub fn synthetic_game() -> Result<PathBuf> {
    let dir = crate::save::data_dir().join("synthetic-game");
    super::synthetic::write(&dir)?;
    Ok(dir)
}

/// [`run`] with its data folder and game folder given.
fn run_in(a: &Args, data: &Path, game: &Path) -> Result<bool> {
    let mut s = Scripts::new(std::slice::from_ref(&a.test), game, data, Output::Print)?;
    let limit = a.timeout_s.saturating_mul(1000) / TICK_MS as u32;
    let mut done_at: Option<u32> = None;
    let dt = TICK_MS as f32 / 1000.0;
    let mut stop = |s: &Scripts, tick: u32| -> bool {
        if done_at.is_none() && s.lines.iter().any(|l| l.text.trim() == "TEST DONE") {
            done_at = Some(tick);
        }
        let all_stopped = s.status().iter().all(|(_, failed)| failed.is_some());
        all_stopped || done_at.is_some_and(|d| tick >= d + AFTER_DONE_S * 1000 / TICK_MS as u32)
    };

    // The menus come first, as when a player starts the game.
    s.menu_frame(Stage::MenuMain, dt, None);
    if a.hunt {
        let mut h = HeadlessHunt::load(game, a.seed)?;
        println!(
            "script-test: hunt on {} ({} animals)",
            h.area_name,
            h.hunt.herd.chars.len()
        );
        let mut message = None;
        s.hunt_new(&mut h.hunt, &h.game.area, a.seed, &mut message);
        let cars: Vec<Option<&c2_formats::car::Car>> =
            h.game.cars.iter().map(Option::as_ref).collect();
        let mut events: Vec<GameEvent> = Vec::new();
        for tick in 0..limit {
            h.hunt.tick(
                &h.game.area,
                &cars,
                &HuntInput::default(),
                TICK_MS,
                &mut events,
            );
            s.hunt_tick(&mut h.hunt, &h.game.area, &cars, &events, &mut message);
            events.clear();
            s.hunt_frame(&mut h.hunt, &h.game.area, &cars, dt, &mut message);
            silent_frame();
            if let Some((m, _)) = message.take() {
                println!("script-test: message: {m}");
            }
            if stop(&s, tick) {
                break;
            }
        }
        s.hunt_end(&mut h.hunt, &h.game.area, &mut message);
    } else {
        for tick in 0..limit {
            s.menu_frame(Stage::MenuMain, dt, None);
            silent_frame();
            if stop(&s, tick) {
                break;
            }
        }
    }
    s.quit();
    Ok(verdict(&a.test, &s))
}

/// A frame with no screen and a silent sound device: what scripts gave
/// the game to draw and play is taken and dropped, as a real frame takes
/// it.
fn silent_frame() {
    crate::look::with(|l| {
        l.sounds.clear();
        l.bolts.clear();
        l.thunder.clear();
    });
}

/// Prints the result; whether the test passed.
fn verdict(test: &Path, s: &Scripts) -> bool {
    let count = |p: &str| s.lines.iter().filter(|l| l.text.starts_with(p)).count();
    let (pass, fail, skip) = (count("TEST PASS"), count("TEST FAIL"), count("TEST SKIP"));
    let done = count("TEST DONE") > 0;
    let stopped: Vec<String> = s
        .status()
        .into_iter()
        .filter_map(|(id, f)| f.map(|f| format!("{id}: {f}")))
        .collect();
    let ok = done && fail == 0 && stopped.is_empty();
    let name = test
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let why = if ok {
        String::new()
    } else if !stopped.is_empty() {
        format!(": stopped ({})", stopped.join("; "))
    } else if fail > 0 {
        String::new()
    } else {
        ": no TEST DONE before the timeout".into()
    };
    println!(
        "script-test {name}: {} ({pass} passed, {fail} failed, {skip} skipped){why}",
        if ok { "PASSED" } else { "FAILED" }
    );
    ok
}

/// A hunt without a window: the game's first map, its own animals placed
/// for the first species of the hunt menu, the first weapon.
struct HeadlessHunt {
    area_name: String,
    game: c2_regress::game::Game,
    hunt: Hunt,
}

impl HeadlessHunt {
    fn load(game_dir: &Path, seed: u32) -> Result<Self> {
        let area_name = first_area(game_dir).context("the game has no HUNTDAT/AREAS/AREA*.MAP")?;
        let game = c2_regress::game::Game::load(game_dir, &area_name)?;
        let area = &game.area;
        let mut rng = MsRand::new(seed);
        let cell = area
            .landings
            .get(seed as usize % area.landings.len().max(1))
            .copied()
            .unwrap_or((512, 512));
        let player = Player::new(area, cell);
        let mut targets = Bits::NONE;
        if let Some(first) = game.species.iter().map(|s| s.info.ai).find(|&ai| ai >= 10) {
            targets.set(first as usize);
        }
        let mut herd = Herd {
            species: game.species.clone(),
            ..Default::default()
        };
        herd.place(
            area,
            (player.x, player.z),
            &mut rng,
            PlaceOptions {
                density: 128,
                opt_agres: 128,
                targets,
                max_ambient: None,
            },
        );
        let infos = game.weapons.iter().map(|w| w.info.clone()).collect();
        let anims = game.weapons.iter().map(|w| w.anims).collect();
        let weapons = Weapons::new(infos, anims, Bits::first(1), false);
        let opts = HuntOptions {
            targets,
            ..Default::default()
        };
        let room = c2_core::profile::new_player("script-test", 0, 0);
        let mut hunt = Hunt::new(area, player, herd, weapons, rng, opts, room);
        hunt.area_no = c2_formats::mee::area_of(&area_name).map_or(0, |n| n as i32);
        Ok(Self {
            area_name,
            game,
            hunt,
        })
    }
}

/// `AREA1`, or the game's first `AREA*.MAP` by name.
fn first_area(game_dir: &Path) -> Option<String> {
    let areas = crate::area_view::find_file(game_dir, "HUNTDAT/AREAS")?;
    let mut names: Vec<String> = std::fs::read_dir(areas)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let ext = p.extension()?.to_string_lossy().to_ascii_uppercase();
            let stem = p.file_stem()?.to_string_lossy().to_ascii_uppercase();
            (ext == "MAP" && stem.starts_with("AREA")).then_some(stem)
        })
        .collect();
    names.sort_by_key(|n| (n.len(), n.clone()));
    names.into_iter().next()
}

#[cfg(test)]
mod golden;

#[cfg(test)]
mod tests {
    use super::*;

    /// The conformance tests C2RS keeps (`c2-script/conformance`).
    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../c2-script/conformance")
            .join(name)
    }

    #[test]
    fn a_fight_kill_counts_only_once_it_has_landed() {
        use c2_core::game::Hook;
        let scratch = crate::test_support::Scratch::new("script-fight-kill");
        let game = scratch.path().join("game");
        super::super::synthetic::write(&game).unwrap();
        let m = scratch.path().join("fight");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&m).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        // The first animal's bite is answered by its death.
        let main = r#"
            on("creature_damage", function(e)
              if e.attacker.index == 0 then e.attacker:die() end
            end)
            on("kill", function(e) print("kill", e.creature.index, e.killer and e.killer.index) end)
            on("frame", function()
              local a, b = world.get(0), world.get(2)
              if not done then
                print("counts", a.kills, a.damageDealt, b.kills, b.damageDealt, world.get(3).damageTaken)
                done = true
              end
            end)
        "#;
        std::fs::write(m.join("main.lua"), main).unwrap();
        let mut s = Scripts::new(&[m], &game, &data, Output::Print).unwrap();
        let mut h = HeadlessHunt::load(&game, 1).unwrap();
        let mut message = None;
        s.hunt_new(&mut h.hunt, &h.game.area, 1, &mut message);
        s.hunt_tick(&mut h.hunt, &h.game.area, &[], &[], &mut message);
        let mut hooks = h.hunt.hooks.take().expect("the hunt's hooks");
        let (hunt, area) = (&mut h.hunt, &h.game.area);
        let health = |hunt: &Hunt, i: usize| hunt.herd.chars[i].health;
        // A kill bite whose handler kills the attacker: it never lands, so
        // the hunt hears no kill of it.
        let mut bite = Hook::CreatureDamage {
            index: 1,
            attacker: 0,
            damage: health(hunt, 1) as f32,
        };
        assert!(!hooks.run(hunt, area, &mut bite));
        // A kill bite that lands: its damage at `creature_damage`, its
        // kill once.
        let full = health(hunt, 3);
        let mut bite = Hook::CreatureDamage {
            index: 3,
            attacker: 2,
            damage: full as f32,
        };
        assert!(!hooks.run(hunt, area, &mut bite));
        let mut kill = Hook::CreatureKill {
            index: 3,
            attacker: 2,
            health: full,
        };
        assert!(!hooks.run(hunt, area, &mut kill));
        h.hunt.hooks = Some(hooks);
        s.hunt_tick(&mut h.hunt, &h.game.area, &[], &[], &mut message);
        s.hunt_frame(&mut h.hunt, &h.game.area, &[], 0.01, &mut message);
        let t: Vec<&str> = s.lines.iter().map(|l| l.text.as_str()).collect();
        let dealt = f64::from(full);
        assert_eq!(
            t,
            [
                "kill 0 nil".to_string(),
                format!("counts 0 0.0 1 {dealt:?} {dealt:?}")
            ]
        );
    }

    #[test]
    fn a_fog_a_script_makes_poisonous_hurts_on_the_hunts_tick() {
        let scratch = crate::test_support::Scratch::new("script-poison-fog");
        let game = scratch.path().join("game");
        super::super::synthetic::write(&game).unwrap();
        let m = scratch.path().join("fog");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&m).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        // Half a second in, the map's one fog volume rises over the hunter
        // and turns poisonous.
        let main = r#"
            on("hunt_start", function()
              timer.after(0.5, function() world.weather:setFog(1, 100000, true) end)
            end)
        "#;
        std::fs::write(m.join("main.lua"), main).unwrap();
        let mut s = Scripts::new(&[m], &game, &data, Output::Print).unwrap();
        let mut h = HeadlessHunt::load(&game, 1).unwrap();
        // The whole map is in that volume, which is not poisonous.
        h.game.area.map.fogs.fill(1);
        let mut message = None;
        let mut events = Vec::new();
        s.hunt_new(&mut h.hunt, &h.game.area, 1, &mut message);
        let full = h.hunt.health;
        let mut tick = |h: &mut HeadlessHunt, s: &mut Scripts| {
            h.hunt.tick(
                &h.game.area,
                &[],
                &HuntInput::default(),
                TICK_MS,
                &mut events,
            );
            s.hunt_tick(&mut h.hunt, &h.game.area, &[], &events, &mut message);
            events.clear();
        };
        for _ in 0..40 {
            tick(&mut h, &mut s);
        }
        assert_eq!(h.hunt.fogs, None, "the map's own fog");
        assert_eq!(h.hunt.health, full);
        // No frame is drawn: the hunt's tick alone applies it.
        for _ in 0..60 {
            tick(&mut h, &mut s);
        }
        assert_eq!(
            h.hunt.fogs,
            Some(vec![(100_000.0 / c2_core::H_SCALE, true)])
        );
        assert!(h.hunt.health < full, "{} of {full}", h.hunt.health);
        assert_eq!(h.game.area.rsc.fogs[0].mortal, 0, "the map stays as loaded");
        assert!(s.lines.is_empty(), "{:?}", s.lines);
    }

    #[test]
    fn the_hunts_tick_reaches_the_scripts_through_its_hooks() {
        use c2_core::game::{Harm, Hook};
        let scratch = crate::test_support::Scratch::new("script-hooks");
        let game = scratch.path().join("game");
        super::super::synthetic::write(&game).unwrap();
        let m = scratch.path().join("hooks");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&m).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let main = r#"
            on("noise", function(e) print("noise", e.radius); e.radius = 7 end)
            on("hit", function(e) print("hit", e.creature.armor, e.damage) end)
            on("call", function(e) print("call", e.species); e.cancelled = true end)
            on("hunt_start", function() world.god(true); world.get(0).armor = 0.5 end)
        "#;
        std::fs::write(m.join("main.lua"), main).unwrap();
        let mut s = Scripts::new(&[m], &game, &data, Output::Print).unwrap();
        let mut h = HeadlessHunt::load(&game, 1).unwrap();
        let mut message = None;
        s.hunt_new(&mut h.hunt, &h.game.area, 1, &mut message);
        s.hunt_tick(&mut h.hunt, &h.game.area, &[], &[], &mut message);
        let mut hooks = h.hunt.hooks.take().expect("the hunt's hooks");
        let (hunt, area) = (&mut h.hunt, &h.game.area);
        let mut noise = Hook::Noise {
            pos: [0.0; 3],
            radius: 100.0,
        };
        assert!(!hooks.run(hunt, area, &mut noise));
        assert!(matches!(noise, Hook::Noise { radius, .. } if radius == 7.0));
        let mut hit = Hook::Hit {
            index: 0,
            weapon: 0,
            damage: 4.0,
            mortal: false,
        };
        assert!(!hooks.run(hunt, area, &mut hit));
        assert!(matches!(hit, Hook::Hit { damage, .. } if damage == 2.0));
        // God mode spares the hunter, listened to or not.
        assert!(hooks.wants("player_damage") && !hooks.wants("trophy"));
        let mut fog = Hook::PlayerDamage {
            amount: 640,
            cause: Harm::Fog,
        };
        assert!(hooks.run(hunt, area, &mut fog));
        let ai = hunt.herd.species[0].info.ai;
        assert!(hooks.run(hunt, area, &mut Hook::Call { call: ai }));
        h.hunt.hooks = Some(hooks);
        s.hunt_tick(&mut h.hunt, &h.game.area, &[], &[], &mut message);
        let t: Vec<&str> = s.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(t, ["noise 100.0", "hit 0.5 2.0", "call c2:synthosaurus"]);
    }

    /// Creatures 0 and 1 of `h`, raptors now, on two teams side by side,
    /// with fights on: they go for each other.
    fn fight(h: &mut Hunt) {
        for sp in &mut h.herd.species {
            sp.info.ai = c2_core::dino::ai::VELO;
        }
        super::super::hunt_host::fights(h, &mut None, true);
        let c = &mut h.herd.chars;
        assert!(c.len() >= 2, "the synthetic hunt has two creatures");
        c[1].pos = [c[0].pos[0] + 150.0, c[0].pos[1], c[0].pos[2]];
        c[0].team = 1;
        c[1].team = 2;
    }

    #[test]
    fn a_mod_that_leaves_creatures_alone_leaves_predation_timing_alone() {
        let scratch = crate::test_support::Scratch::new("script-predation");
        let game = scratch.path().join("game");
        super::super::synthetic::write(&game).unwrap();
        let m = scratch.path().join("hud");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&m).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        // Reads what happened and nothing more, like a mod with a HUD.
        let main = r#"
            on("tick", function() end)
            on("kill", function(e)
                if e.killer then print("kill", e.killer.kills, e.creature.damageTaken > 0) end
            end)
        "#;
        std::fs::write(m.join("main.lua"), main).unwrap();
        let mut s = Scripts::new(&[m], &game, &data, Output::Print).unwrap();
        let (mut plain, mut modded) = (
            HeadlessHunt::load(&game, 1).unwrap(),
            HeadlessHunt::load(&game, 1).unwrap(),
        );
        let mut message = None;
        s.hunt_new(&mut modded.hunt, &modded.game.area, 1, &mut message);
        fight(&mut plain.hunt);
        fight(&mut modded.hunt);
        let look = |h: &Hunt| -> Vec<String> {
            h.herd
                .chars
                .iter()
                .map(|c| format!("{} {:?} {:?}", c.health, c.pos, c.predation.goal))
                .collect()
        };
        let mut events = Vec::new();
        for tick in 0..3000 {
            for h in [&mut plain, &mut modded] {
                let cars: Vec<Option<&c2_formats::car::Car>> =
                    h.game.cars.iter().map(Option::as_ref).collect();
                h.hunt.tick(
                    &h.game.area,
                    &cars,
                    &HuntInput::default(),
                    TICK_MS,
                    &mut events,
                );
            }
            s.hunt_tick(
                &mut modded.hunt,
                &modded.game.area,
                &[],
                &events,
                &mut message,
            );
            events.clear();
            assert_eq!(look(&plain.hunt), look(&modded.hunt), "tick {tick}");
        }
        assert!(
            plain
                .hunt
                .herd
                .chars
                .iter()
                .any(|c| c.predation.killed_by_animal),
            "a creature killed another"
        );
        s.hunt_end(&mut modded.hunt, &modded.game.area, &mut message);
        let t: Vec<&str> = s.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(t, ["kill 1 true"], "the kill is counted for its killer");
    }

    #[test]
    fn a_reload_in_the_hunt_undoes_what_the_scripts_changed() {
        let scratch = crate::test_support::Scratch::new("script-reload");
        let game = scratch.path().join("game");
        super::super::synthetic::write(&game).unwrap();
        let m = scratch.path().join("changes");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&m).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let main = r#"
            on("hunt_start", function()
                hunt.rules.relocateDelay = 5
                hunt.rules.scoreMultiplier = 3
                player.maxHealth(500)
                local sp = world.species("c2:synthosaurus")
                sp.health = 500
                sp.scaleMin = 2
                sp:applyToLiving()
                local c = world.get(0)
                c.armor = 0.5
                c.canKillHunter = false
                c.team = 1
                world.fights(true)
                world.god(true)
                hunt.call("c2:synthosaurus")
                c.speed = 2
                c.tame = true
                world.invisible(true)
                world.frozen(true)
                world.wind.locked = true
                weather.set("storm")
                world.weather:setFog(1, 100000, true)
                hud.hide("compass")
                sound.ambience(0)
                game.timeScale(0.5)
                mods.reload()
            end)
        "#;
        std::fs::write(m.join("main.lua"), main).unwrap();
        let mut s = Scripts::new(std::slice::from_ref(&m), &game, &data, Output::Print).unwrap();
        let mut h = HeadlessHunt::load(&game, 1).unwrap();
        let species = h.hunt.herd.species[0].info.clone();
        let (health, scale) = (h.hunt.herd.chars[0].health, h.hunt.herd.chars[0].scale);
        let (rules, k) = (h.hunt.rules, h.hunt.opts.score_factor);
        let mut message = None;
        s.hunt_new(&mut h.hunt, &h.game.area, 1, &mut message);
        // What runs after the reload changes nothing.
        std::fs::write(m.join("main.lua"), r#"print("reloaded")"#).unwrap();
        s.hunt_tick(&mut h.hunt, &h.game.area, &[], &[], &mut message);
        let t: Vec<&str> = s.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(t, ["reloaded"]);
        let hunt = &h.hunt;
        assert_eq!(hunt.rules, rules);
        assert_eq!(hunt.opts.score_factor, k);
        assert!(hunt.health <= rules.max_health);
        let sp = &hunt.herd.species[0].info;
        assert_eq!((sp.health0, sp.scale0), (species.health0, species.scale0));
        let c = &hunt.herd.chars[0];
        assert_eq!(c.health, health);
        assert!((c.scale - scale).abs() < 1e-4, "{} {scale}", c.scale);
        assert!(hunt.herd.chars.iter().all(|c| c.team == 0));
        assert!(hunt.herd.predation.is_none(), "the hunt had no fights");
        assert!(hunt.herd.chars.iter().all(|c| c.control.is_none()));
        assert!(!hunt.invisible && !hunt.frozen && !hunt.wind.locked);
        assert_eq!(hunt.fogs, None, "the map's own fog volumes");
        crate::look::with(|l| {
            assert!(l.sky.is_none());
            assert!(l.hud.is_empty());
            assert_eq!((l.ambience, l.time_scale), (1.0, 1.0));
        });
        // No armor, harmless creature or god mode left to ask the scripts for.
        let hooks = hunt.hooks.as_ref().expect("the hunt's hooks");
        for name in ["hit", "creature_damage", "player_damage", "player_death"] {
            assert!(!hooks.wants(name), "{name}");
        }
    }

    #[test]
    fn credits_go_to_the_signed_in_player_and_nowhere_else() {
        let scratch = crate::test_support::Scratch::new("script-credits");
        let game = scratch.path().join("game");
        super::super::synthetic::write(&game).unwrap();
        let m = scratch.path().join("credits");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&m).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let main = r#"
            local n = 0
            on("frame", function()
                n = n + 1
                if n == 1 then print(player.addCredits(5)) end
                if n == 2 then print(player.addCredits(5), player.credits()) end
                if n == 3 then print(player.addCredits(math.maxinteger)) end
            end)
        "#;
        std::fs::write(m.join("main.lua"), main).unwrap();
        let mut s = Scripts::new(&[m], &game, &data, Output::Print).unwrap();
        // Over a hunt's settings the menus have no credits to give.
        assert!(!s.menu_frame(Stage::MenuOptions, 0.01, None));
        let mut credits = 100;
        assert!(s.menu_frame(Stage::MenuMain, 0.01, Some(&mut credits)));
        assert_eq!(credits, 105);
        s.menu_frame(Stage::MenuMain, 0.01, Some(&mut credits));
        assert_eq!(credits, i32::MAX);
        let t: Vec<&str> = s.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(t, ["false", "105 105", "2147483647"]);
    }

    #[test]
    fn the_conformance_tests_pass_on_the_synthetic_game() {
        let scratch = crate::test_support::Scratch::new("script-test");
        let game = scratch.path().join("game");
        super::super::synthetic::write(&game).unwrap();
        for (name, hunt) in [
            ("core_basics", false),
            ("core_hunt", true),
            ("core_hunt_info", true),
            ("core_weather", true),
            ("core_misc", false),
        ] {
            let data = scratch.path().join(name);
            std::fs::create_dir_all(&data).unwrap();
            let a = Args {
                test: fixture(name),
                hunt,
                timeout_s: 60,
                seed: 1,
            };
            assert!(run_in(&a, &data, &game).unwrap(), "{name}");
        }
    }
}
