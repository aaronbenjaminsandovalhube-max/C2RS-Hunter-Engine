//! Script API 1 against what this edition registers: every function,
//! field and method of `conformance/script-api-1.json` (the frozen file,
//! copied unchanged) is looked up in a running mod, in a hunt with a
//! creature; each event's name is checked against the events the runtime
//! fires ([`EVENTS`], a list kept by hand). The counts are script API 1's,
//! so a file of another shape fails rather than finding nothing.
//!
//! `cargo test -p c2-script api_coverage -- --nocapture` prints the count
//! per kind and each entry that is missing.

use serde_json::Value as Json;

use crate::host::*;
use crate::runtime::EVENTS;
use crate::tests::{runtime, texts, Fake, Scratch};

const API: &str = include_str!("../conformance/script-api-1.json");

/// One entry to look up.
struct Entry {
    kind: &'static str,
    /// Lua code that names it: `math.clamp`, `c.health`, `w.fog`.
    path: String,
    writable: bool,
}

fn list<'a>(v: &'a Json, key: &str) -> impl Iterator<Item = &'a Json> {
    v[key].as_array().into_iter().flatten()
}

fn name(v: &Json) -> &str {
    v["name"].as_str().unwrap_or_default()
}

/// The object a class's fields and methods are read on, in the test mod.
fn object(class: &str) -> Option<&'static str> {
    Some(match class {
        "Creature" => "c",
        "SpeciesHandle" => "s",
        "Weather" => "w",
        "Wind" => "wind",
        "HuntRules" => "rules",
        _ => return None,
    })
}

/// The entries of script API 1. A namespace page's own fields and methods
/// that are a creature's (`c:walkTo`, `brain` on the `world` page) count
/// only through the `Creature` class: the ones missing there were moved
/// out of core when script API 1 was trimmed (SCRIPT-API section 3).
fn entries(api: &Json) -> Vec<Entry> {
    let mut out = Vec::new();
    for ns in list(api, "namespaces") {
        for f in list(ns, "functions") {
            out.push(Entry {
                kind: "function",
                path: name(f).to_string(),
                writable: false,
            });
        }
        for f in list(ns, "fields") {
            if name(f).contains('.') {
                out.push(Entry {
                    kind: "field",
                    path: name(f).to_string(),
                    writable: false,
                });
            }
        }
    }
    for c in list(api, "classes") {
        let obj = object(name(c)).unwrap_or_else(|| panic!("no object for class {}", name(c)));
        for f in list(c, "fields") {
            out.push(Entry {
                kind: "field",
                path: format!("{obj}.{}", name(f)),
                writable: f["writable"].as_bool().unwrap_or(false),
            });
        }
        for m in list(c, "methods") {
            let method = name(m).rsplit(':').next().unwrap_or_default();
            out.push(Entry {
                kind: "method",
                path: format!("{obj}.{method}"),
                writable: false,
            });
        }
    }
    out
}

/// The test mod: the objects, then one line per entry it cannot find.
fn script(entries: &[Entry]) -> String {
    let mut lua = String::from(
        r#"
        local function get(path)
          local v = _ENV
          for part in path:gmatch("[^.]+") do
            if type(v) ~= "table" and type(v) ~= "userdata" then return nil end
            v = v[part]
          end
          return v
        end
        on("hunt_start", function()
          c = world.creatures()[1]
          s = world.species(c.species)
          w = world.weather
          wind = world.wind
          rules = hunt.rules
          -- the fields that are nil when unset
          pcall(function() c.tint = {r = 1, g = 0, b = 0, a = 0.5} end)
          local function check(kind, path, writable)
            local ok, v = pcall(load("return " .. path, path, "t", _ENV))
            if not ok then
              print("MISSING " .. kind .. " " .. path .. ": " .. tostring(v))
            elseif v == nil then
              print("MISSING " .. kind .. " " .. path)
            elseif kind ~= "field" and type(v) ~= "function" then
              print("MISSING " .. kind .. " " .. path .. ": a " .. type(v))
            elseif writable then
              local set, err = pcall(load(path .. " = " .. path, path, "t", _ENV))
              if not set then print("READ-ONLY " .. kind .. " " .. path .. ": " .. tostring(err)) end
            end
          end
        "#,
    );
    for e in entries {
        lua.push_str(&format!(
            "          check({:?}, {:?}, {})\n",
            e.kind, e.path, e.writable
        ));
    }
    lua.push_str("          print(\"DONE\")\n        end)\n");
    lua
}

/// A hunt whose first creature chases the second, which flees from it; a
/// third chases the first. Their species has every part that reads nil
/// until a script sets it.
fn hunt() -> Fake {
    let mut game = Fake::hunt();
    for (id, x) in [(1, 2000.0), (2, 3000.0), (3, 4000.0)] {
        game.creatures.push(CreatureInfo {
            id,
            index: game.creatures.len(),
            species: 1,
            alive: true,
            pos: [x, 100.0, -1000.0],
            health: 100.0,
            max_health: 100.0,
            scale: 1.0,
            attacking: id != 2,
            fleeing: id == 2,
            chasing: match id {
                1 => Some(2),
                3 => Some(1),
                _ => None,
            },
            fight_mode: Some(if id == 2 { "flee" } else { "attack" }),
            ..Default::default()
        });
    }
    game.next_id = 3;
    let ids = Some(vec!["c2:t-rex".to_string()]);
    for change in [
        SpeciesChange::Radar(Some(true)),
        SpeciesChange::BloodColor(Some([0.5, 0.0, 0.0])),
        SpeciesChange::RadarColor(Some([1.0, 1.0, 0.0])),
        SpeciesChange::RadarMark(Some("?".into())),
        SpeciesChange::TrophyPose(Some(serde_json::json!([{"anim": 1}]))),
        SpeciesChange::AnimSets(Some(serde_json::json!({"idles": []}))),
        SpeciesChange::WalkSpeed(Some(0.4)),
        SpeciesChange::RunSpeed(Some(1.2)),
        SpeciesChange::JumpSpeed(Some(1.5)),
        SpeciesChange::SwimSpeed(Some(0.3)),
        SpeciesChange::FlySpeed(Some(1.5)),
        SpeciesChange::GlideSpeed(Some(1.3)),
        SpeciesChange::KillRadius(Some(380.0)),
        SpeciesChange::AnswersCalls(ids.clone()),
        SpeciesChange::FearsCalls(ids.clone()),
        SpeciesChange::Charge(Some(2000.0)),
        SpeciesChange::ChargeWhen("always".into()),
        SpeciesChange::KillCamera(Some(KillCamera::default())),
        SpeciesChange::HunterModel(ids),
    ] {
        game.set_species(1, change);
    }
    game
}

#[test]
fn api_coverage() {
    let api: Json = serde_json::from_str(API).unwrap();
    let entries = entries(&api);
    let s = Scratch::new("coverage");
    let m = s.add_mod("coverage", &[("main.lua", &script(&entries))]);
    let mut rt = runtime(&s, vec![m]);
    let mut game = hunt();
    rt.start(&mut game);
    rt.new_hunt(&mut game, 1);
    rt.hunt_start(&mut game);
    let lines = texts(&rt.take_lines());
    assert_eq!(lines.last().map(String::as_str), Some("DONE"), "{lines:?}");
    let mut missing: Vec<String> = lines[..lines.len() - 1].to_vec();
    let events: Vec<&str> = list(&api, "events").map(name).collect();
    for e in &events {
        if !EVENTS.contains(e) {
            missing.push(format!("MISSING event {e}"));
        }
    }
    for kind in ["function", "field", "method"] {
        let n = entries.iter().filter(|e| e.kind == kind).count();
        println!("script API 1: {n} {kind}s");
    }
    println!("script API 1: {} events", events.len());
    for line in &missing {
        println!("{line}");
    }
    assert!(missing.is_empty(), "{} entries missing", missing.len());
    let count = |kind: &str| entries.iter().filter(|e| e.kind == kind).count();
    assert_eq!(
        (
            count("function"),
            count("field"),
            count("method"),
            events.len()
        ),
        (160, 152, 34, 18),
        "script API 1's functions, fields, methods and events"
    );
}
