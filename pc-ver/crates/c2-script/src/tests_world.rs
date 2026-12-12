//! The creature, species and world parts of wave 3, against the fake hunt.

use crate::host::*;
use crate::tests::{runtime, texts, Fake, Scratch};

/// Runs `lua` at `hunt_start` in a fake hunt with a T-Rex (#1) near the
/// hunter and a Moshops (#2) beside it; the lines printed, and the game.
fn run(name: &str, lua: &str) -> (Vec<String>, Fake) {
    let s = Scratch::new(name);
    let script = format!("on(\"hunt_start\", function()\n{lua}\nend)\n");
    let m = s.add_mod(name, &[("main.lua", &script)]);
    let mut rt = runtime(&s, vec![m]);
    let mut game = Fake::hunt();
    for (id, species, x) in [(1, 1, 1200.0), (2, 0, 1300.0)] {
        game.creatures.push(CreatureInfo {
            id,
            index: game.creatures.len(),
            species,
            alive: true,
            pos: [x, 100.0, -1000.0],
            yaw: 270.0,
            health: 100.0,
            max_health: 100.0,
            scale: 1.0,
            ai: true,
            speed: 1.0,
            sight: 1.0,
            armor: 1.0,
            velocity: 500.0,
            ..Default::default()
        });
    }
    game.next_id = 2;
    rt.start(&mut game);
    rt.new_hunt(&mut game, 1);
    rt.hunt_start(&mut game);
    (texts(&rt.take_lines()), game)
}

#[test]
fn creature_fields_go_to_the_game_and_back() {
    let (lines, game) = run(
        "fields",
        r##"
        local c = world.byId(1)
        c.ai = false
        c.tame = true
        c.speed = 20
        c.sight = 0.5
        c.bleeding = 30
        c.tint = "#ff0000"
        print(c.ai, c.tame, c.speed, c.sight, c.bleeding, c.tint.r, c.tint.g, c.tint.a)
        c.tint = nil
        print(c.tint, pcall(function() c.tint = "no colour" end))
        "##,
    );
    assert_eq!(lines[0], "false true 10.0 0.5 30.0 1.0 0.0 1.0");
    assert!(lines[1].starts_with("nil false"), "{lines:?}");
    let c = &game.creatures[0];
    assert!(!c.ai && c.tame && c.tint.is_none());
}

#[test]
fn creature_actions_reach_the_game() {
    let (lines, game) = run(
        "actions",
        r#"
        local c = world.byId(1)
        print(#c:anims(), c:findAnim("ROA"), c:findAnim("swim"))
        print(c:animate(0.6), c:animate(0.6))
        c:follow(500)
        c:sound(2)
        print(c:wander(400))
        print(c:jump(), world.byId(2):jump(), c:roar(world.byId(2)))
        print(c:awareOfHunter())
        local t = c:threat()
        print(t.predator, t.attacks, t.distance, t.heading, t.closing, t.eta)
        "#,
    );
    assert_eq!(lines[0], "4 2 nil");
    assert_eq!(lines[1], "false true");
    assert_eq!(lines[2], "1400.0 -1000.0");
    assert_eq!(lines[3], "true false true");
    assert_eq!(lines[4], "nil");
    // It looks along -x toward the hunter, 200 away, closing at its speed.
    assert_eq!(lines[5], "true false 200.0 1.0 500.0 0.4");
    assert_eq!(game.world.follow, Some((1, 500.0)));
    assert_eq!(game.world.sounds, vec![(1, 2)]);
}

#[test]
fn attacks_and_bites_fire_their_events() {
    let (lines, game) = run(
        "attack",
        r#"
        on("creature_damage", function(e) print("damage", e.creature.id, e.attacker.id, e.damage) e.damage = 150 end)
        on("kill", function(e) print("kill", e.creature.id, e.killer and e.killer.id) end)
        local spare = true
        on("player_death", function(e) print("death") if spare then e.cancelled = true end end)
        local c = world.byId(1)
        print(c:bite(world.byId(2)), world.byId(2).alive)
        print(c:attackHunter(), player.alive())
        spare = false
        print(c:attackHunter(), player.alive())
        "#,
    );
    assert_eq!(
        lines,
        [
            "damage 2 1 50.0",
            "kill 2 1",
            "true false",
            "death",
            "true true",
            "death",
            "true false",
        ],
    );
    assert_eq!(game.world.hunter_killed_by, Some(1));
}

#[test]
fn species_parts_are_kept_and_read_back() {
    let (lines, _) = run(
        "species",
        r##"
        local s = world.species("c2:t-rex")
        s.bloodColor = {0, 1, 0}
        s.radarColor = "#ff8000"
        s.walkSpeed = 0.5
        s.answersCalls = {"c2:moshops", "c2:t-rex"}
        s.hunterModel = "c2:moshops"
        s.killCamera = {height = 600}
        s.animSets = {idles = {{anims = {8}, ["end"] = 1}}}
        print(s.bloodColor, s.radarColor, s.walkSpeed, table.concat(s.answersCalls, ","), s.hunterModel[1])
        print(s.killCamera.height, s.killCamera.distance, s.killCamera.waterHeight, s.animSets.idles[1].anims[1])
        s.walkSpeed = nil
        print(s.walkSpeed, pcall(function() s.fearsCalls = {"c2:nothing"} end))
        print(#s:anims(), s:anims()[3].name, s:animFps(0), s:animSound(1))
        "##,
    );
    assert_eq!(
        lines[0],
        "#00ff00 #ff8000 0.5 c2:moshops,c2:t-rex c2:moshops"
    );
    assert_eq!(lines[1], "600.0 824.0 600.0 8");
    assert!(lines[2].starts_with("nil false"), "{lines:?}");
    assert_eq!(lines[3], "4 Roar 20 -1");
}

#[test]
fn world_switches_traces_and_points() {
    let (lines, game) = run(
        "world",
        r#"
        print(world.invisible(), world.invisible(true), world.frozen(true), world.frozen())
        print(world.nextTime(), world.nextTime("night"), world.nextTime())
        print(world.nextTime(nil), pcall(world.nextTime, "noon"))
        local what, x, y, z, c = world.trace(1000, 300, -1000, 1500, 300, -1000)
        print(what, x, c and c.id)
        print(world.trace(1000, 300, -1000, 1000, 0, -1000))
        print(world.trace(1000, 300, -1000, 1000, 200, -2000))
        print(world.randomPoint({minHunterDistance = 500}))
        print(world.randomPoint({zone = "north"}), world.randomPoint({water = true}))
        "#,
    );
    assert_eq!(lines[0], "false true true true");
    assert_eq!(lines[1], "nil night night");
    assert!(lines[2].starts_with("nil false"), "{lines:?}");
    assert_eq!(lines[3], "creature 1200.0 1");
    assert_eq!(lines[4], "terrain 1000.0 100.0 -1000.0 nil");
    assert_eq!(lines[5], "");
    assert_eq!(lines[6], "1510.0 -1000.0");
    assert_eq!(lines[7], "nil");
    assert!(game.world.invisible && game.world.frozen);
}

#[test]
fn a_creatures_scale_and_skid_stay_in_range() {
    let (lines, _) = run(
        "creature-ranges",
        r#"
        local c = world.byId(1)
        c.scale = 1e300
        c.skid = {time = 1, x = 1e300, z = -5}
        print(pcall(function() c.skid = {x = 0/0} end))
        print(c.scale, c.skid.time, c.skid.x, c.skid.z)
        "#,
    );
    assert!(
        lines[0].starts_with("false") && lines[0].contains("finite"),
        "{lines:?}"
    );
    assert_eq!(lines[1], "100.0 1.0 1.0 -1.0");
}
