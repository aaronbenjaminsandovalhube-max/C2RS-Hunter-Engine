//! The runtime against a small fake game: synthetic mods written to a
//! scratch folder, run, and judged by what they print.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use crate::host::*;
use crate::{Config, Line, Runtime, ScriptMod};

/// A new, empty folder of this test's own, removed afterwards.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("c2-script-{name}-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    /// A mod folder `id` with these files.
    fn add_mod(&self, id: &str, files: &[(&str, &str)]) -> ScriptMod {
        let dir = self.0.join("mods").join(id);
        for (name, text) in files {
            let p = dir.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        ScriptMod::read(&dir).unwrap()
    }

    fn data(&self) -> PathBuf {
        self.0.join("save")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A game with a flat map at height 100, one hunter and a list of
/// creatures.
#[derive(Default)]
struct Fake {
    in_hunt: bool,
    paused: bool,
    hunter: PlayerInfo,
    creatures: Vec<CreatureInfo>,
    next_id: u32,
    messages: Vec<String>,
    credits: i64,
    hunt_credits: i64,
    rules: Option<Rules>,
    /// `player.maxHealth` and species writes, as the game got them.
    edits: Vec<String>,
}

impl Fake {
    fn hunt() -> Self {
        Self {
            in_hunt: true,
            hunter: PlayerInfo {
                pos: [1000.0, 100.0, -1000.0],
                yaw: 90.0,
                health: 128.0,
                max_health: 128.0,
                alive: true,
                ..Default::default()
            },
            ..Default::default()
        }
    }
}

impl Host for Fake {
    fn game(&self) -> GameInfo {
        GameInfo {
            id: "c2".into(),
            version: "0.0-test".into(),
            platform: "linux".into(),
            language: "en".into(),
        }
    }
    fn stage(&self) -> Stage {
        if self.in_hunt {
            Stage::Hunt
        } else {
            Stage::MenuMain
        }
    }
    fn paused(&self) -> bool {
        self.paused
    }
    fn message(&mut self, text: &str, _seconds: f64) {
        self.messages.push(text.to_string());
    }
    fn species(&self) -> Vec<SpeciesInfo> {
        ["Moshops", "T-Rex"]
            .iter()
            .enumerate()
            .map(|(i, name)| SpeciesInfo {
                id: format!("c2:{}", name.to_lowercase()),
                kind: i as i64,
                name: name.to_string(),
                predator: i == 1,
                loaded: true,
                health: 100.0,
                ..Default::default()
            })
            .collect()
    }
    fn player(&self) -> Option<PlayerInfo> {
        self.in_hunt.then(|| self.hunter.clone())
    }
    fn ground(&self, _x: f64, _z: f64) -> Option<f64> {
        self.in_hunt.then_some(100.0)
    }
    fn creatures(&self) -> Vec<CreatureInfo> {
        self.creatures.clone()
    }
    fn creature(&self, id: u32) -> Option<CreatureInfo> {
        self.creatures.iter().find(|c| c.id == id).cloned()
    }
    fn spawn(&mut self, species: usize, x: f64, z: f64, yaw: f64) -> Option<u32> {
        if !self.in_hunt {
            return None;
        }
        self.next_id += 1;
        self.creatures.push(CreatureInfo {
            id: self.next_id,
            index: self.creatures.len(),
            species,
            alive: true,
            pos: [x, 100.0, z],
            yaw,
            health: 100.0,
            max_health: 100.0,
            scale: 1.0,
            ..Default::default()
        });
        Some(self.next_id)
    }
    fn credits(&self) -> i64 {
        self.credits
    }
    fn add_credits(&mut self, n: i64) -> Option<i64> {
        self.credits += n;
        Some(self.credits)
    }
    fn hunt(&self) -> Option<HuntInfo> {
        self.in_hunt.then(|| HuntInfo {
            credits: self.hunt_credits,
            ..Default::default()
        })
    }
    fn set_hunt(&mut self, change: HuntChange) -> bool {
        match change {
            HuntChange::Credits(n) if self.in_hunt => self.hunt_credits = n,
            _ => return false,
        }
        true
    }
    fn rules(&self) -> Rules {
        self.rules.unwrap_or_default()
    }
    fn set_rules(&mut self, rules: Rules) {
        self.rules = Some(rules);
    }
    fn set_max_health(&mut self, health: f64) -> bool {
        self.edits.push(format!("maxHealth {health}"));
        true
    }
    fn set_species(&mut self, i: usize, change: SpeciesChange) -> bool {
        self.edits.push(format!("{i} {change:?}"));
        true
    }
    fn change_creature(&mut self, id: u32, change: CreatureChange) -> bool {
        let Some(i) = self.creatures.iter().position(|c| c.id == id) else {
            return false;
        };
        let c = &mut self.creatures[i];
        match change {
            CreatureChange::Kill if !c.alive => return false,
            CreatureChange::Kill => {
                c.alive = false;
                c.health = 0.0;
            }
            CreatureChange::Remove => {
                self.creatures.remove(i);
                for (n, c) in self.creatures.iter_mut().enumerate() {
                    c.index = n;
                }
            }
            CreatureChange::Pos { x, y, z } => c.pos = [x, y.unwrap_or(100.0), z],
            CreatureChange::Yaw(y) => c.yaw = y,
            CreatureChange::Health(h) => c.health = h,
            CreatureChange::Scale(s) => c.scale = s,
            _ => {}
        }
        true
    }
}

fn runtime(s: &Scratch, mods: Vec<ScriptMod>) -> Runtime {
    Runtime::new(mods, Config::new(s.data(), 1)).unwrap()
}

fn texts(lines: &[Line]) -> Vec<String> {
    lines.iter().map(|l| l.text.clone()).collect()
}

/// Runs `main` from the main menu for `ticks` ticks; what it printed.
fn run_menu(main: &str, ticks: u32) -> Vec<Line> {
    let s = Scratch::new("menu");
    let m = s.add_mod("t", &[("main.lua", main)]);
    let mut rt = runtime(&s, vec![m]);
    let mut game = Fake::default();
    rt.start(&mut game);
    for _ in 0..ticks {
        rt.tick(&mut game);
    }
    rt.take_lines()
}

#[test]
fn print_joins_with_spaces_and_tags_the_mod() {
    let lines = run_menu("print('a', 1, true, nil)", 0);
    assert_eq!(
        lines,
        vec![Line {
            mod_id: "t".into(),
            text: "a 1 true nil".into(),
            error: false
        }]
    );
}

#[test]
fn the_sandbox_has_no_io_and_only_safe_os() {
    let lines = run_menu(
        r#"
        print(io == nil, os.execute == nil, os.getenv == nil, type(os.time()), debug == nil, package == nil)
        print(load("return 1 + 1")())
        local f, err = load(string.dump(function() end))
        print(f == nil, err ~= nil)
        print(getmetatable("") == false)
        print(pcall(require, "../secret"))
        "#,
        0,
    );
    let t = texts(&lines);
    assert_eq!(t[0], "true true true number true true");
    assert_eq!(t[1], "2");
    assert_eq!(t[2], "true true");
    assert_eq!(t[3], "true");
    assert!(t[4].starts_with("false"), "{t:?}");
}

#[test]
fn require_loads_own_modules_once() {
    let s = Scratch::new("require");
    let m = s.add_mod(
        "t",
        &[
            (
                "main.lua",
                "local a = require('lib.util') local b = require('lib.util') print(a.n, a == b, n)",
            ),
            ("lib/util.lua", "n = (n or 0) + 1 return {n = n}"),
        ],
    );
    let mut rt = runtime(&s, vec![m]);
    rt.start(&mut Fake::default());
    assert_eq!(texts(&rt.take_lines()), vec!["1 true 1"]);
}

#[test]
fn mods_have_their_own_globals_and_share_exports() {
    let s = Scratch::new("exports");
    let a = s.add_mod(
        "alib",
        &[(
            "main.lua",
            "x = 'a' mod.exports.hello = function() return 'hi' end math.extra = 1",
        )],
    );
    let b = s.add_mod(
        "b",
        &[
            ("mod.json", r#"{"name": "B", "requires": ["alib"]}"#),
            (
                "main.lua",
                "on('mods_loaded', function() print(x, mods.get('alib').hello(), math.extra, mods.has('alib')) end)",
            ),
        ],
    );
    // b first: `requires` still runs alib before it.
    let mut rt = runtime(&s, vec![b, a]);
    rt.start(&mut Fake::default());
    assert_eq!(texts(&rt.take_lines()), vec!["nil hi nil true"]);
}

#[test]
fn events_run_by_priority_and_return_the_table() {
    let lines = run_menu(
        r#"
        local order = {}
        on("x:e", function(e) order[#order + 1] = "low" end, -1)
        local id = on("x:e", function(e) order[#order + 1] = "mid"; e.v = (e.v or 0) + 1 end)
        on("x:e", function(e) order[#order + 1] = "high" end, 5)
        events.once("x:e", function(e) order[#order + 1] = "once" end)
        local e = events.emit("x:e", {v = 41})
        print(table.concat(order, " "), e.v, e.name)
        print(events.off(id), events.off(id), events.has("x:e"), events.has("x:none"))
        events.emit("x:e")
        print(table.concat(order, " "))
        "#,
        0,
    );
    assert_eq!(
        texts(&lines),
        vec![
            "high mid once low 42 x:e",
            "true false true false",
            "high mid once low high low"
        ]
    );
}

#[test]
fn timers_count_ticks_of_game_time() {
    // core_basics' timer checks, on the 10 ms tick.
    let lines = run_menu(
        r#"
        local start = timer.now()
        local fired_at, ticks, every
        timer.after(0.5, function(id) fired_at = timer.now() end)
        every = timer.every(0.2, function()
          ticks = (ticks or 0) + 1
          if ticks == 3 then timer.cancel(every) end
        end)
        timer.after(1.5, function()
          print(fired_at - start, ticks, timer.cancel(every))
        end)
        timer.after(0, function() print("next tick", timer.now()) end)
        local n = 0
        local function again() n = n + 1; if n < 3 then timer.after(0, again) else print("chain", timer.now()) end end
        timer.after(0, again)
        "#,
        200,
    );
    assert_eq!(
        texts(&lines),
        vec!["next tick 0.01", "chain 0.03", "0.5 3 false"]
    );
}

#[test]
fn an_error_stops_only_that_mod_and_names_the_line() {
    let s = Scratch::new("error");
    let bad = s.add_mod(
        "bad",
        &[("main.lua", "\n\non('x:go', function() local t = nil; return t.field end)\ntimer.every(1, function() end)")],
    );
    let good = s.add_mod(
        "good",
        &[("main.lua", "on('x:go', function() print('still here') end)")],
    );
    let mut rt = runtime(&s, vec![bad, good]);
    let mut game = Fake::default();
    rt.start(&mut game);
    rt.enter_test(&mut game, "x:go");
    rt.enter_test(&mut game, "x:go");
    let lines = rt.take_lines();
    let errors: Vec<&Line> = lines.iter().filter(|l| l.error).collect();
    assert_eq!(errors.len(), 1, "{lines:?}");
    assert_eq!(errors[0].mod_id, "bad");
    assert!(errors[0].text.contains("main.lua:3:"), "{}", errors[0].text);
    assert_eq!(lines.iter().filter(|l| l.text == "still here").count(), 2);
    assert!(rt.status()[0].1.is_some() && rt.status()[1].1.is_none());
}

#[test]
fn the_watchdog_stops_endless_loops_even_inside_pcall() {
    let s = Scratch::new("watchdog");
    let m = s.add_mod(
        "loop",
        &[(
            "main.lua",
            "on('x:go', function() while true do pcall(function() while true do end end) end end)",
        )],
    );
    let mut config = Config::new(s.data(), 1);
    config.watchdog = Duration::from_millis(200);
    let mut rt = Runtime::new(vec![m], config).unwrap();
    let mut game = Fake::default();
    rt.start(&mut game);
    rt.enter_test(&mut game, "x:go");
    let lines = rt.take_lines();
    assert!(
        lines.iter().any(|l| l.error && l.text.contains("too long")),
        "{lines:?}"
    );
}

#[test]
fn the_memory_limit_stops_a_greedy_mod() {
    let s = Scratch::new("memory");
    let m = s.add_mod(
        "greedy",
        &[(
            "main.lua",
            "local t = {} for i = 1, 1e9 do t[i] = string.rep('x', 1000) .. i end",
        )],
    );
    let mut config = Config::new(s.data(), 1);
    config.memory_limit = 16 << 20;
    let mut rt = Runtime::new(vec![m], config).unwrap();
    rt.start(&mut Fake::default());
    assert!(rt.status()[0].1.is_some());
}

#[test]
fn json_and_mod_data() {
    let s = Scratch::new("data");
    let m = s.add_mod(
        "t",
        &[
            ("main.lua", r#"
            local back = json.decode(json.encode({a = 1, b = {true, false, "x"}}))
            print(back.a, back.b[3], json.decode("{broken"))
            print(mod.save({count = 3}), mod.load().count)
            print(mod.writeData("dir/a.txt", "hello"), mod.readData("dir/a.txt"), inspect(mod.dataFiles()))
            print(mod.deleteData("dir/a.txt"), mod.readData("dir/a.txt"), mod.writeData("../x", "no"))
            print(type(mod.read("main.lua")), mod.read("../x"), mod.exists("main.lua"), inspect(mod.files()))
            print(mod.setting("loud", true), mod.settings.loud, mod.id, mod.name)
            "#),
        ],
    );
    let mut rt = runtime(&s, vec![m]);
    rt.start(&mut Fake::default());
    let t = texts(&rt.take_lines());
    assert_eq!(
        t[0].split(' ').take(3).collect::<Vec<_>>(),
        vec!["1", "x", "nil"]
    );
    assert_eq!(t[1], "true 3");
    assert_eq!(t[2], r#"true hello {"dir/a.txt"}"#);
    assert_eq!(t[3], "true nil nil ../x: not a name in the data folder");
    assert_eq!(t[4], r#"string nil true {"main.lua"}"#);
    assert_eq!(t[5], "true true t t");
    // Everything of a mod's in its own folder.
    let own = s.data().join("moddata").join("t");
    assert!(own.join("save.json").is_file());
    assert!(own.join("data").join("dir").is_dir());
}

#[test]
fn extras_class_and_inspect() {
    let lines = run_menu(
        r#"
        print(math.clamp(5, 0, 3), math.round(2.5), math.sign(-2), math.yaw(0, 0, 1, 0), math.angleDiff(350, 10))
        print(inspect(("a, b,c"):split(",")), ("  x "):trim(), ("abc"):startsWith("ab"), ("abc"):endsWith("bc"))
        print(inspect(table.keys({b = 1, a = 2})), table.count({1, 2, x = 3}), inspect(table.map({1, 2}, function(v) return v * 2 end)))
        local A = class()
        function A:init(n) self.n = n end
        function A:twice() return self.n * 2 end
        local B = class(A)
        print(B(4):twice(), B.super == A)
        print(inspect({1, "two", {x = {y = {z = 1}}}}))
        "#,
        0,
    );
    assert_eq!(
        texts(&lines),
        vec![
            "3 3 -1 90.0 20",
            r#"{"a", " b", "c"} x true true"#,
            r#"{"a", "b"} 3 {2, 4}"#,
            "8 true",
            r#"{1, "two", {x = {y = {...}}}}"#,
        ]
    );
}

#[test]
fn random_is_seeded_by_the_game() {
    let main = "print(math.random(1000000), math.random(1000000))";
    assert_eq!(run_menu(main, 0), run_menu(main, 0));
}

#[test]
fn creatures_in_a_hunt() {
    let s = Scratch::new("hunt");
    let m = s.add_mod(
        "t",
        &[(
            "main.lua",
            r#"
            local spawned, killed = {}, {}
            on("spawn", function(e) spawned[#spawned + 1] = e.creature end)
            on("kill", function(e) killed[#killed + 1] = e end)
            on("hunt_start", function()
              print(game.inHunt(), world.spawn("c2:t-rex", 0, 0) ~= nil)
              local x, y, z = player.pos()
              local c = world.spawnNear("t-rex", 3000)
              print(c.valid, c.alive, c.species, c.name, c.index, spawned[#spawned] == c)
              print(math.floor(c.x - x + 0.5), math.floor(c.z - z + 0.5), c.yaw, world.count())
              c.data.mine = true
              print(c:kill(), c.alive, #killed, killed[1].creature == c, c:kill(), c.data.mine)
              c.health = 0
              print(#killed, world.count(), world.count({all = true}), world.nearest({dead = true}) == c)
              print(pcall(function() c.target = c end))
              keep = c
            end)
            on("new_hunt", function()
              print("stale", keep and keep.valid, pcall(function() return keep.x end))
              print(world.spawn("c2:t-rex", 0, 0))
            end)
            "#,
        )],
    );
    let mut rt = runtime(&s, vec![m]);
    let mut game = Fake::hunt();
    rt.start(&mut game);
    rt.new_hunt(&mut game, 7);
    rt.hunt_start(&mut game);
    rt.new_hunt(&mut game, 8);
    let t = texts(&rt.take_lines());
    assert!(t[0].starts_with("stale nil false"), "{t:?}");
    assert_eq!(t[1], "nil");
    assert_eq!(t[2], "true true");
    assert_eq!(t[3], "true true c2:t-rex T-Rex 1 true");
    assert_eq!(t[4], "3000 0 270.0 2");
    assert_eq!(t[5], "true false 1 true false true");
    assert_eq!(t[6], "1 1 2 true");
    assert!(
        t[7].starts_with("false") && t[7].contains("itself"),
        "{t:?}"
    );
    assert!(t[8].starts_with("stale false false"), "{t:?}");
    assert!(t[8].contains("creature #2 no longer exists"), "{t:?}");
}

#[test]
fn tick_events_change_what_happens_and_cancel_it() {
    let s = Scratch::new("tick");
    let m = s.add_mod(
        "t",
        &[(
            "main.lua",
            r#"
            on("hit", function(e)
              print("hit", e.creature.species, e.weapon, e.damage, e.mortal)
              e.damage = e.damage * 2
              e.cancelled = e.weapon == 1
            end)
            on("trophy", function(e) e.points = 99; e.cancelled = true end)
            on("player_death", function(e) print("death", e.cause, e.killer); e.cancelled = true end)
            on("noise", function(e) e.radius = "far" end)
            "#,
        )],
    );
    let mut rt = runtime(&s, vec![m]);
    let mut game = Fake::hunt();
    rt.start(&mut game);
    rt.new_hunt(&mut game, 1);
    rt.hunt_start(&mut game);
    let id = game.spawn(1, 0.0, 0.0, 0.0).unwrap();
    let mut hit = TickEvent::Hit {
        creature: id,
        weapon: 0,
        damage: 4.0,
        mortal: false,
    };
    assert!(!rt.hook(&mut game, &mut hit));
    assert!(matches!(hit, TickEvent::Hit { damage, .. } if damage == 8.0));
    let mut hit = TickEvent::Hit {
        creature: id,
        weapon: 1,
        damage: 4.0,
        mortal: false,
    };
    assert!(rt.hook(&mut game, &mut hit), "cancelled");
    // `trophy` cannot be cancelled; its points are written back.
    let mut trophy = TickEvent::Trophy {
        creature: id,
        points: 10,
    };
    assert!(!rt.hook(&mut game, &mut trophy));
    assert_eq!(
        trophy,
        TickEvent::Trophy {
            creature: id,
            points: 99
        }
    );
    assert!(rt.hook(&mut game, &mut TickEvent::PlayerDeath { killer: None }));
    // Not a number: the radius stays.
    let mut noise = TickEvent::Noise {
        pos: [0.0; 3],
        radius: 500.0,
    };
    assert!(!rt.hook(&mut game, &mut noise));
    assert!(matches!(noise, TickEvent::Noise { radius, .. } if radius == 500.0));
    // Nobody listens: nothing runs.
    let mut call = TickEvent::Call {
        species: "c2:t-rex".into(),
    };
    assert!(!rt.hook(&mut game, &mut call));
    let t = texts(&rt.take_lines());
    assert_eq!(t[0], "hit c2:t-rex 0 4.0 false");
    assert_eq!(t[2], "death environment nil");
}

#[test]
fn huge_values_stay_in_the_games_range() {
    let s = Scratch::new("huge-values");
    let m = s.add_mod(
        "t",
        &[(
            "main.lua",
            r#"
            on("hunt_start", function()
              player.maxHealth(1e7)
              local sp = world.species("c2:moshops")
              sp.health = 1e10
              sp.scaleMin = 1e7
              sp.scaleRange = 1e7
              print(pcall(hunt.balance, "SCORE_BONUS_NO_RADAR", 0/0))
              print(pcall(hunt.balance, "SCORE_BONUS_NO_RADAR", math.huge))
            end)
            "#,
        )],
    );
    let mut rt = runtime(&s, vec![m]);
    let mut game = Fake::hunt();
    rt.start(&mut game);
    rt.new_hunt(&mut game, 1);
    rt.hunt_start(&mut game);
    assert_eq!(
        game.edits,
        [
            "maxHealth 1000000",
            "0 Health(1000000.0)",
            "0 ScaleMin(100.0)",
            "0 ScaleRange(100.0)"
        ]
    );
    let t = texts(&rt.take_lines());
    assert_eq!(t.len(), 2, "{t:?}");
    for line in &t {
        assert!(
            line.starts_with("false") && line.contains("finite"),
            "{t:?}"
        );
    }
    assert_eq!(game.rules, None, "no balance was set");
}

#[test]
fn hunt_counters_rules_and_balance() {
    let s = Scratch::new("hunt-api");
    let m = s.add_mod(
        "t",
        &[(
            "main.lua",
            r#"
            print(hunt.credits(), hunt.rules.relocateDelay)
            hunt.rules.scoreMultiplier = 3
            on("hunt_start", function()
              print(hunt.credits(), hunt.credits(5), hunt.credits())
              local r = hunt.rules
              print(r.relocateDelay, r.resupplyInWater, math.type(r.flyerCredits), r.scoreMultiplier)
              r.relocateDelay = 30
              print(r.relocateDelay, tostring(r))
              print(hunt.balance("SCORE_BONUS_CAMOUFLAGE", 7), r.bonusCamouflage,
                hunt.balance("SCORE_BONUS_CAMOUFLAGE", nil), hunt.balance("NO_SUCH_KEY"))
              print(pcall(function() r.noSuchRule = 1 end))
              print(player.addCredits(10), player.credits())
            end)
            "#,
        )],
    );
    let mut rt = runtime(&s, vec![m]);
    let mut game = Fake::default();
    rt.start(&mut game);
    game.in_hunt = true;
    rt.new_hunt(&mut game, 1);
    rt.hunt_start(&mut game);
    let t = texts(&rt.take_lines());
    assert_eq!(t[0], "nil 60.0");
    assert_eq!(t[1], "0 5 5");
    assert_eq!(t[2], "60.0 false integer 3.0");
    assert_eq!(t[3], "30.0 HuntRules");
    assert_eq!(t[4], "7.0 7.0 0.0 nil");
    assert!(
        t[5].starts_with("false") && t[5].contains("no rule noSuchRule"),
        "{t:?}"
    );
    assert_eq!(t[6], "10 10");
}

#[test]
fn mod_json_is_read_leniently() {
    let s = Scratch::new("manifest");
    let m = s.add_mod(
        "x",
        &[
            ("mod.json", "{ // comment\n \"name\": \"X\", \"games\": [\"c2\",], \"api\": {\"script\": 2}, \"main\": \"start.lua\" }"),
            ("start.lua", ""),
        ],
    );
    assert_eq!(m.name, "X");
    assert_eq!(m.games, vec!["c2"]);
    assert!(m.unsupported().is_some());
    let none = s.0.join("empty");
    std::fs::create_dir_all(&none).unwrap();
    assert!(ScriptMod::read(&none).is_err());
    assert_eq!(
        crate::manifest::find(&s.0.join("mods")),
        vec![m.dir.clone()]
    );
    assert!(Path::new(&m.dir).ends_with("x"));
}

#[test]
fn mod_ids_are_safe_file_names() {
    use crate::manifest::{mod_id, MAX_ID};
    assert_eq!(mod_id("My Mod (v2)").as_deref(), Some("My_Mod__v2_"));
    assert_eq!(mod_id("a/b\\c").as_deref(), Some("a_b_c"));
    assert_eq!(mod_id("Ünï").as_deref(), Some("_n_"));
    assert_eq!(mod_id("raptors-1.2_x").as_deref(), Some("raptors-1.2_x"));
    for bad in ["", ".", "..", ".hidden"] {
        assert_eq!(mod_id(bad), None, "{bad:?}");
    }
    assert_eq!(mod_id(&"x".repeat(300)).map(|s| s.len()), Some(MAX_ID));
    // Names Windows cannot have: trailing dots go, device names get a `_`.
    assert_eq!(mod_id("mod...").as_deref(), Some("mod"));
    for (name, id) in [
        ("CON", "_CON"),
        ("nul.txt", "_nul.txt"),
        ("Com7", "_Com7"),
        ("lpt1.mod.", "_lpt1.mod"),
        ("aux_mod", "aux_mod"),
        ("COM0", "COM0"),
        ("console", "console"),
    ] {
        assert_eq!(mod_id(name).as_deref(), Some(id), "{name:?}");
    }

    let s = Scratch::new("ids");
    let odd = s.add_mod("weird name!", &[("main.lua", "print(mod.id)")]);
    assert_eq!(odd.id, "weird_name_");
    // A folder given as `.` (or through a link) is named by its real name.
    assert_eq!(
        ScriptMod::read(&odd.dir.join(".")).unwrap().id,
        "weird_name_"
    );
    let same = s.add_mod("weird_name_", &[("main.lua", "print('second')")]);
    let mut rt = runtime(&s, vec![odd, same]);
    rt.start(&mut Fake::default());
    let lines = rt.take_lines();
    assert_eq!(lines[0].text, "weird_name_");
    assert!(lines[1].error && lines[1].text.contains("another mod has the id weird_name_"));

    // `Foo` and `foo` would share one folder where names ignore case. The two
    // folders sit in different places here, so they exist apart on every system
    // (on Windows and macOS, `twin` beside `Twin` would be the same folder).
    let upper = s.add_mod("Twin", &[("main.lua", "print('first')")]);
    let elsewhere = Scratch::new("ids-twin");
    let lower = elsewhere.add_mod("twin", &[("main.lua", "print('second')")]);
    let mut rt = runtime(&s, vec![upper, lower]);
    rt.start(&mut Fake::default());
    let lines = rt.take_lines();
    assert_eq!(lines[0].text, "first");
    assert!(lines[1].error && lines[1].text.contains("another mod has the id twin"));
}

#[test]
fn the_data_folder_has_limits() {
    let s = Scratch::new("quota");
    let m = s.add_mod(
        "t",
        &[(
            "main.lua",
            r#"
            print(mod.writeData("a.txt", "12345"), mod.writeData("dir/b.txt", "123"))
            print(mod.writeData("c.txt", "1"))
            print(mod.writeData("a.txt", "1234567"))
            print(mod.writeData("dir/b.txt", "1234"))
            print(mod.deleteData("dir/b.txt"), mod.writeData("c.txt", "1"))
            "#,
        )],
    );
    let mut config = Config::new(s.data(), 1);
    config.data_files = 2;
    config.data_bytes = 10;
    let mut rt = Runtime::new(vec![m], config).unwrap();
    rt.start(&mut Fake::default());
    assert_eq!(
        texts(&rt.take_lines()),
        vec![
            "true true nil",
            "nil c.txt: the mod's data folder has 2 files already",
            "true nil",
            "nil dir/b.txt: the mod's data folder would pass 10 bytes",
            "true true nil",
        ]
    );
}

#[test]
fn a_refused_write_leaves_the_data_folder_unchanged() {
    let s = Scratch::new("quota-folders");
    let m = s.add_mod(
        "t",
        &[(
            "main.lua",
            r#"
            print(mod.writeData("a.txt", "1"))
            print(mod.writeData("new/deeper/b.txt", "123456789"))
            "#,
        )],
    );
    let mut config = Config::new(s.data(), 1);
    config.data_bytes = 5;
    let mut rt = Runtime::new(vec![m], config).unwrap();
    rt.start(&mut Fake::default());
    assert_eq!(
        texts(&rt.take_lines()),
        vec![
            "true nil",
            "nil new/deeper/b.txt: the mod's data folder would pass 5 bytes",
        ]
    );
    let data = s.data().join("moddata").join("t").join("data");
    assert!(data.join("a.txt").is_file());
    assert!(!data.join("new").exists());
}

/// Links inside a mod's folder, or its data folder, that lead out of them
/// are not followed. Unix only: making links on Windows needs extra rights.
#[cfg(unix)]
#[test]
fn links_cannot_lead_out_of_a_mod() {
    use std::os::unix::fs::symlink;
    let s = Scratch::new("links");
    let outside = s.0.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.lua"), "return 'secret'").unwrap();
    let m = s.add_mod(
        "t",
        &[(
            "main.lua",
            r#"
            print(pcall(require, "secret"), (pcall(require, "out.secret")))
            print(mod.read("secret.lua"), mod.exists("secret.lua"), mod.exists("out"), inspect(mod.files()))
            print(mod.writeData("out/x.txt", "no"))
            print(mod.readData("out/secret.lua"), inspect(mod.dataFiles()))
            "#,
        )],
    );
    symlink(outside.join("secret.lua"), m.dir.join("secret.lua")).unwrap();
    symlink(&outside, m.dir.join("out")).unwrap();
    let data = s.data().join("moddata").join("t").join("data");
    std::fs::create_dir_all(&data).unwrap();
    symlink(&outside, data.join("out")).unwrap();
    let mut rt = runtime(&s, vec![m]);
    rt.start(&mut Fake::default());
    let t = texts(&rt.take_lines());
    assert_eq!(t[0], "false false", "{t:?}");
    assert_eq!(t[1], r#"nil false false {"main.lua"}"#);
    assert_eq!(
        t[2],
        "nil out/x.txt: leads outside the data folder, or through a file"
    );
    assert_eq!(t[3], "nil {}");
    assert!(!outside.join("x.txt").exists());
}
