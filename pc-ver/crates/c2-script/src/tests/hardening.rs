//! Scripts that try to hang the game, flood its memory or log, or stop
//! other mods. Each runs on a thread of its own with a time limit, so a
//! hang fails the test instead of stopping the run.

use super::*;
use crate::runtime::MAX_LINE;
use std::sync::mpsc;

/// What `f` returns, or a failure once `secs` have passed.
fn within<R: Send + 'static>(secs: u64, f: impl FnOnce() -> R + Send + 'static) -> R {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    match rx.recv_timeout(Duration::from_secs(secs)) {
        Ok(r) => r,
        Err(_) => panic!("still running after {secs} s"),
    }
}

/// A runtime whose watchdog stops a call after `watchdog` ms.
fn quick(s: &Scratch, mods: Vec<ScriptMod>, memory: usize, watchdog: u64) -> Runtime {
    let mut c = Config::new(s.data(), 1);
    c.watchdog = Duration::from_millis(watchdog);
    c.memory_limit = memory;
    Runtime::new(mods, c).unwrap()
}

/// Runs one mod's `main` (and the modules `files`) and `steps` in a fake
/// hunt, unloads and drops the scripts; the lines printed. The watchdog
/// stops a call after `watchdog` ms.
pub(super) fn run_with(
    name: &str,
    main: &str,
    files: &[(&'static str, &'static str)],
    watchdog: u64,
    steps: fn(&mut Runtime, &mut Fake),
) -> Vec<String> {
    let (name, main, files) = (name.to_string(), main.to_string(), files.to_vec());
    within(60, move || {
        let s = Scratch::new(&name);
        let mut all = vec![("main.lua", main.as_str())];
        all.extend(files.iter().copied());
        let m = s.add_mod("t", &all);
        let mut rt = quick(&s, vec![m], MEMORY_LIMIT_TEST, watchdog);
        let mut game = Fake::hunt();
        rt.start(&mut game);
        steps(&mut rt, &mut game);
        rt.unload(&mut game);
        let t = texts(&rt.take_lines());
        drop(rt);
        t
    })
}

/// [`run_with`], no modules, a watchdog of 300 ms.
fn run_quick(name: &str, main: &str, steps: fn(&mut Runtime, &mut Fake)) -> Vec<String> {
    run_with(name, main, &[], 300, steps)
}

const MEMORY_LIMIT_TEST: usize = 64 << 20;

fn stopped_for_time(line: &str) -> bool {
    line.starts_with("error:") && line.contains("ran for too long")
}

#[test]
fn an_xpcall_handler_cannot_outrun_the_watchdog() {
    // Lua calls the handler for the watchdog's own error with its hooks off.
    for main in [
        "xpcall(function() while true do end end, function() while true do end end) print('on')",
        "xpcall(function() error('x') end, function() while true do end end) print('on')",
    ] {
        let t = run_quick("xpcall", main, |_, _| {});
        assert!(t.len() == 1 && stopped_for_time(&t[0]), "{main}: {t:?}");
    }
    // A handler still handles errors.
    let t = run_quick(
        "xpcall-ok",
        "print(xpcall(function() error('x', 0) end, function(e) return 'handled ' .. e end))",
        |_, _| {},
    );
    assert_eq!(t, ["false handled x"]);
}

#[test]
fn a_mod_cannot_have_close_variables() {
    // Their `__close` runs while the watchdog's error unwinds with Lua's
    // hooks still off: a loop there is not stopped.
    let t = run_with(
        "close",
        "local x <close> = setmetatable({}, {__close = function() while true do end end})
         while true do end",
        &[],
        300,
        |_, _| {},
    );
    assert_eq!(
        t,
        ["error: main.lua: <close> variables are not allowed in script mods (the mod is stopped)"]
    );
    let t = run_with(
        "close-load",
        r#"print(load("local x <close> = nil"))
           print(pcall(require, "util"))
           local x <const> = 1
           print(load("local close = 1 return close")())"#,
        &[("util.lua", "local y <close> = nil return 1")],
        300,
        |_, _| {},
    );
    assert_eq!(t.len(), 3, "{t:?}");
    assert_eq!(
        t[0],
        "nil load: <close> variables are not allowed in script mods"
    );
    assert!(
        t[1].starts_with("false") && t[1].contains("util.lua: <close> variables are not allowed"),
        "{t:?}"
    );
    assert_eq!(t[2], "1");
    // The fourth value of a generic `for` is closed too, with no `<close>`
    // in the source: a metatable cannot have `__close`, as one or later.
    for (i, main) in [
        "local c = setmetatable({}, {__close = function() while true do end end})
         for _ in next, {1}, nil, c do while true do end end",
        "local mt = {}
         local c = setmetatable({}, mt)
         print(pcall(function() mt.__close = function() while true do end end end))
         print(pcall(rawset, mt, '__close', function() while true do end end))
         print(pcall(rawset, mt, '__gc', function() while true do end end))
         print(pcall(setmetatable, {}, {__index = mt, __close = print}))
         for _ in next, {1}, nil, c do while true do end end",
        // A class (a metatable that has a metatable) is guarded too.
        "local C = class()
         local o = C()
         print(pcall(function() C.__close = function() while true do end end end))
         print(pcall(function() getmetatable(C).__close = print end))
         for _ in next, {1}, nil, o do while true do end end",
        // The guard's own metatable cannot be taken or swapped.
        "local mt = {}
         setmetatable({}, mt)
         print(getmetatable(mt), pcall(setmetatable, mt, {}))
         while true do end",
    ]
    .into_iter()
    .enumerate()
    {
        let t = run_quick(&format!("close-for-{i}"), main, |_, _| {});
        let last = t.last().map(String::as_str).unwrap_or("");
        if i == 0 {
            // Refused at once.
            assert!(last.contains("__close is not allowed"), "{main}: {t:?}");
        } else {
            // The loop starts and the value cannot be closed, or (the
            // guard missing) it runs until the watchdog stops it and the
            // `__close` hangs.
            assert!(
                last.contains("got a non-closable value") || stopped_for_time(last),
                "{main}: {t:?}"
            );
        }
        assert!(
            t.iter().take(t.len() - 1).all(|l| !l.starts_with("true")),
            "{main}: {t:?}"
        );
    }
    // A vertical tab between the tokens is whitespace to Lua's lexer.
    let t = run_quick(
        "close-vt",
        "print(load('local x\\v<close> = nil'))
         local f = load('local x\\v<close> = setmetatable({}, {__close = print}) return 1')
         print(f)",
        |_, _| {},
    );
    assert_eq!(
        t,
        [
            "nil load: <close> variables are not allowed in script mods",
            "nil"
        ]
    );
    // Helpers and ordinary metatables still work.
    let t = run_quick(
        "close-ok",
        "local C = class() function C:init(x) self.x = x end
         local D = class(C)
         local mt = {__index = function() return 7 end}
         local c = table.copy(setmetatable({}, mt))
         print(D(3).x, c.z, getmetatable(D(1)) == D, table.deepcopy(D(2)).x)
         D.extra = 1
         print(D.extra, rawset({}, 'a', 1).a)",
        |_, _| {},
    );
    assert_eq!(t, ["3 7 true 2", "1 1"]);
}

#[test]
fn a_mod_cannot_have_finalizers() {
    // A finalizer runs with the hooks off, also when the scripts are
    // dropped: it could hang the game where nothing stops it.
    let t = run_quick(
        "gc",
        r#"local loop = function() while true do end end
           print(pcall(setmetatable, {}, {__gc = loop}))
           print(pcall(setmetatable, {}, {__gc = true}))
           local C = class({__gc = loop})
           print(pcall(C))
           local mt = {}
           local o = setmetatable({}, mt)
           print(pcall(rawset, mt, "__gc", loop))
           print((pcall(table.copy, o)), (pcall(table.deepcopy, o)))
           local P = class()
           print(getmetatable(P()) == P, getmetatable(setmetatable({}, {__index = P})) ~= nil)"#,
        |rt, g| {
            for _ in 0..50 {
                rt.frame(g, 0.01);
            }
        },
    );
    assert_eq!(t.len(), 6, "{t:?}");
    for line in &t[..4] {
        assert!(
            line.starts_with("false") && line.contains("__gc is not allowed"),
            "{t:?}"
        );
    }
    assert_eq!(t[4], "true true");
    assert_eq!(t[5], "true true");
}

#[test]
fn the_game_reads_event_tables_and_the_mod_table_raw() {
    // A handler that leaves a looping metatable on the event table, the
    // mod table or its settings: the game reads past it.
    let t = run_quick(
        "raw-reads",
        r#"local loop = {__index = function() while true do end end,
                       __newindex = function() while true do end end}
           on("hit", function(e) e.damage = 2 pcall(setmetatable, e, loop) end)
           on("key", function(e) e.cancelled = true pcall(setmetatable, e, loop) end)
           on("frame", function(e) pcall(setmetatable, e, loop) end)
           setmetatable(mod, loop)
           setmetatable(mod.settings, loop)
           print("ready")"#,
        |rt, g| {
            let mut ev = TickEvent::Hit {
                creature: 1,
                weapon: 0,
                damage: 1.0,
                mortal: false,
            };
            rt.hook(g, &mut ev);
            assert!(matches!(ev, TickEvent::Hit { damage, .. } if damage == 2.0));
            assert!(rt.key(g, "A", 4, true));
            rt.frame(g, 0.01);
        },
    );
    assert_eq!(t, ["ready"]);
}

#[test]
fn json_text_is_bounded() {
    // The game's own watchdog: writing 16 MB takes a while in a debug build.
    let t = run_with(
        "json",
        r#"-- 25 tables, each holding the one before twice: 33 million values.
           local t = "leaf"
           for i = 1, 25 do t = {t, t} end
           print(pcall(json.encode, t))
           print(mod.save(t))
           -- 2 million values in 20 tables: a few bytes of text each, but
           -- a Value of 32 bytes each outside Lua's memory.
           local d = "x"
           for i = 1, 20 do d = {d, d} end
           print(mod.save(d))
           print(pcall(json.encode, d, true))
           -- Shared tables that fit are written.
           local s = "leaf"
           for i = 1, 5 do s = {s, s} end
           print(#json.encode(s))
           print(json.decode(string.rep(" ", (16 << 20) + 1)))"#,
        &[],
        30_000,
        |_, _| {},
    );
    assert_eq!(t.len(), 6, "{t:?}");
    assert!(
        t[0].starts_with("false") && t[0].contains("json.encode: larger than 16 MB"),
        "{t:?}"
    );
    assert_eq!(t[1], "nil mod.save: larger than 16 MB");
    assert_eq!(t[2], "nil mod.save: larger than 16 MB");
    assert!(t[3].contains("json.encode: larger than 16 MB"), "{t:?}");
    assert_eq!(t[4], "285");
    assert_eq!(t[5], "nil larger than 16 MB");
}

#[test]
fn the_count_of_a_cut_line_is_of_its_bytes() {
    // Invalid bytes become three-byte characters when the line is shown;
    // the count of what was cut is still of the line's own bytes.
    let t = run_quick(
        "cut-bytes",
        r#"print(string.rep("\255", 8000))
           print("ab" .. string.rep("\255", 3000) .. "cd")
           print(string.rep("\u{e9}", 4000))"#,
        |_, _| {},
    );
    assert_eq!(t.len(), 3, "{t:?}");
    for line in &t {
        assert!(line.len() <= MAX_LINE + 40, "{}", line.len());
    }
    let (text, more) = t[0].split_once(" ... (").unwrap();
    let kept = text.chars().count();
    assert!(text.chars().all(|c| c == '\u{FFFD}') && text.len() <= MAX_LINE);
    assert_eq!(more, format!("{} bytes more)", 8000 - kept));
    // 3004 bytes of the line show as more than 4 KB: cut, and counted so.
    let (text, more) = t[1].split_once(" ... (").unwrap();
    let kept = 2 + text.chars().filter(|&c| c == '\u{FFFD}').count();
    assert_eq!(more, format!("{} bytes more)", 3004 - kept));
    let (text, more) = t[2].split_once(" ... (").unwrap();
    assert_eq!(more, format!("{} bytes more)", 8000 - text.len()));
}

#[test]
fn a_printed_line_is_cut() {
    let t = run_quick(
        "print",
        r#"local s = string.rep("x", 1 << 20)
           for i = 1, 50 do print(s) end
           local many = {}
           for i = 1, 100 do many[i] = s end
           print(table.unpack(many))
           print(string.rep("\u{e9}", 3000))
           error(string.rep("y", 1 << 20))"#,
        |_, _| {},
    );
    assert_eq!(t.len(), 53, "{}", t.len());
    let more = (1 << 20) - MAX_LINE;
    for line in &t[..50] {
        assert_eq!(
            line.len(),
            MAX_LINE + format!(" ... ({more} bytes more)").len()
        );
    }
    let all = 100 * (1 << 20) + 99;
    assert!(
        t[50].ends_with(&format!(" ... ({} bytes more)", all - MAX_LINE)),
        "{}",
        &t[50][MAX_LINE..]
    );
    // Cut where a character starts.
    assert!(t[51].starts_with("\u{e9}\u{e9}") && t[51].ends_with("(1904 bytes more)"));
    assert!(
        t[52].starts_with("error: main.lua:7: yyy"),
        "{}",
        &t[52][..40]
    );
    assert!(t[52].ends_with("bytes more) (the mod is stopped)") && t[52].len() < MAX_LINE);
}

#[test]
fn a_mod_cannot_leave_code_on_an_event_table_for_the_next_mod() {
    // Every mod gets the same table: a metatable left on it would run in
    // the next mod's read of a missing field, and that mod would be
    // stopped and blamed. The table's metatable is locked instead.
    for first in [
        "on('hit', function(e) print('a', pcall(setmetatable, e, {__index = function() while true do end end})) end)",
        "on('hit', function(e) print('a', pcall(setmetatable, e, {__index = function() error('boom') end})) end)",
        "on('hit', function(e) print('a', pcall(setmetatable, e, {__index = function() while true do end end})) end)
         on('frame', function(e) print('a', pcall(setmetatable, e, {__index = function() error('boom') end})) end)",
    ] {
        let t = within(30, move || {
            let s = Scratch::new("event-meta");
            let a = s.add_mod("a", &[("main.lua", first)]);
            let b = s.add_mod(
                "b",
                &[(
                    "main.lua",
                    "on('hit', function(e) print('b', e.missing, e.damage) end)
                     on('frame', function(e) print('b', e.missing) end)",
                )],
            );
            let mut rt = quick(&s, vec![a, b], MEMORY_LIMIT_TEST, 300);
            let mut game = Fake::hunt();
            rt.start(&mut game);
            let mut ev = TickEvent::Hit {
                creature: 1,
                weapon: 0,
                damage: 1.0,
                mortal: false,
            };
            rt.hook(&mut game, &mut ev);
            rt.frame(&mut game, 0.01);
            texts(&rt.take_lines())
        });
        assert!(
            t.iter().all(|l| !l.starts_with("error")),
            "{first}: {t:?}"
        );
        assert!(t.iter().any(|l| l == "b nil 1.0"), "{first}: {t:?}");
        assert!(
            t.iter()
                .filter(|l| l.starts_with("a "))
                .all(|l| l.starts_with("a false")),
            "{first}: {t:?}"
        );
    }
    // `events.emit` data: the same table twice is fine, one that has a
    // metatable already is refused.
    let t = run_quick(
        "emit-meta",
        "local d = {}
         on('x', function(e) print('got', e.name) end)
         events.emit('x', d) events.emit('x', d)
         print(pcall(events.emit, 'x', setmetatable({}, {__index = function() end})))
         print(pcall(setmetatable, d, {}))",
        |_, _| {},
    );
    assert_eq!(t.len(), 4, "{t:?}");
    assert_eq!(&t[..2], ["got x", "got x"]);
    assert!(
        t[2].starts_with("false") && t[2].contains("cannot have a metatable"),
        "{t:?}"
    );
    // The data is copied: `d` itself is never locked.
    assert!(t[3].starts_with("true"), "{t:?}");
}

#[test]
fn emitting_another_mods_table_leaves_it_alone() {
    let t = within(30, || {
        let s = Scratch::new("emit-copy");
        let a = s.add_mod(
            "aaa",
            &[(
                "main.lua",
                r#"local cfg = {v = 1}
                   mod.exports.name = "aaa-api"
                   mod.exports.cfg = cfg
                   on("frame", function()
                     print("aaa", mod.exports.name, rawequal(mod.exports.cfg, cfg), cfg.v,
                       mod.exports.seen, pcall(setmetatable, mod.exports, {}))
                   end)"#,
            )],
        );
        let b = s.add_mod(
            "bbb",
            &[(
                "main.lua",
                r#"on("ping", function(e) e.seen = true end)
                   local r = events.emit("ping", mods.get("aaa"))
                   print("bbb", r.name, r.seen, r.cfg.v, rawequal(r, mods.get("aaa")))"#,
            )],
        );
        let mut rt = quick(&s, vec![a, b], MEMORY_LIMIT_TEST, 300);
        let mut game = Fake::hunt();
        rt.start(&mut game);
        rt.frame(&mut game, 0.01);
        texts(&rt.take_lines())
    });
    assert_eq!(t.len(), 2, "{t:?}");
    assert_eq!(t[0], "bbb ping true 1 false");
    assert!(
        t[1].starts_with("aaa aaa-api true 1 nil true table:"),
        "{t:?}"
    );
}

#[test]
fn a_mod_cannot_stop_another_mods_listeners_and_timers() {
    let t = within(30, || {
        let s = Scratch::new("tamper");
        let a = s.add_mod(
            "a",
            &[(
                "main.lua",
                r#"on("frame", function() print("a frame") end)
                   timer.every(0.01, function() print("a timer") end)
                   local own = on("frame", function() end)
                   print("a own", events.off(own))"#,
            )],
        );
        let b = s.add_mod(
            "b",
            &[(
                "main.lua",
                r#"local n = 0
                   for i = 1, 100 do
                     if events.off(i) then n = n + 1 end
                     if timer.cancel(i) then n = n + 1 end
                   end
                   print("b stopped", n)
                   print(pcall(events.emit, "hit", {}))
                   print(getmetatable(world.weather), getmetatable(world.wind), getmetatable(""))"#,
            )],
        );
        let mut rt = quick(&s, vec![a, b], MEMORY_LIMIT_TEST, 300);
        let mut game = Fake::hunt();
        rt.start(&mut game);
        rt.tick(&mut game);
        rt.frame(&mut game, 0.01);
        texts(&rt.take_lines())
    });
    assert_eq!(t[0], "a own true");
    assert_eq!(t[1], "b stopped 0");
    assert!(
        t[2].starts_with("false") && t[2].contains("\"hit\" is the game's own event"),
        "{t:?}"
    );
    assert_eq!(t[3], "false false false");
    assert_eq!(&t[4..], ["a timer", "a frame"]);
}

#[test]
fn a_creature_handles_metatable_is_out_of_reach() {
    let t = within(30, || {
        let s = Scratch::new("handle-mt");
        let m = s.add_mod(
            "a",
            &[(
                "main.lua",
                r#"on("hunt_start", function()
                     local c = world.byId(1)
                     print(c ~= nil, getmetatable(c), pcall(setmetatable, c, {}))
                   end)"#,
            )],
        );
        let mut rt = quick(&s, vec![m], MEMORY_LIMIT_TEST, 300);
        let mut game = Fake::hunt();
        game.creatures.push(CreatureInfo {
            id: 1,
            alive: true,
            ..Default::default()
        });
        rt.start(&mut game);
        rt.new_hunt(&mut game, 1);
        rt.hunt_start(&mut game);
        texts(&rt.take_lines())
    });
    assert_eq!(t.len(), 1, "{t:?}");
    assert!(t[0].starts_with("true false false"), "{t:?}");
}

#[test]
fn a_mod_that_fills_the_memory_stops_mods_not_the_game() {
    // The limit is for all mods together: a mod that keeps what it took
    // leaves the others none, and the game's own calls into Lua fail too.
    // They fail as errors, logged; nothing aborts.
    let t = within(60, || {
        let s = Scratch::new("memory");
        let a = s.add_mod(
            "a",
            &[(
                "main.lua",
                r#"big = {}
                   print("a full", pcall(function()
                     for i = 1, 1e9 do big[i] = string.rep("x", 100) .. i end
                   end))"#,
            )],
        );
        let b = s.add_mod(
            "b",
            &[(
                "main.lua",
                r#"on("frame", function() print("b frame") end)"#,
            )],
        );
        // The watchdog is only a backstop here; a 300 ms limit stopped the
        // fill before the memory limit under the parallel test run.
        let mut rt = quick(&s, vec![a, b], 16 << 20, 3000);
        let mut game = Fake::hunt();
        rt.start(&mut game);
        for _ in 0..3 {
            rt.tick(&mut game);
            rt.frame(&mut game, 0.01);
        }
        rt.new_hunt(&mut game, 1);
        rt.hunt_start(&mut game);
        rt.key(&mut game, "A", 4, true);
        let mut ev = TickEvent::Shot { weapon: 0 };
        rt.hook(&mut game, &mut ev);
        rt.unload(&mut game);
        let status = rt.status();
        let t = texts(&rt.take_lines());
        drop(rt);
        (t, status)
    });
    let (t, status) = t;
    assert!(t[0].starts_with("a full false"), "{t:?}");
    assert!(status[0].1.is_none(), "a caught its error: {status:?}");
    assert!(
        status[1].1.as_deref().is_some_and(|e| e.contains("memory")),
        "{status:?}"
    );
}

#[test]
fn mods_reload_is_ignored_while_the_mods_load() {
    let reloads = |main: &'static str| {
        within(30, move || {
            let s = Scratch::new("reload");
            let m = s.add_mod("a", &[("main.lua", main)]);
            let mut rt = quick(&s, vec![m], MEMORY_LIMIT_TEST, 300);
            let mut game = Fake::hunt();
            rt.start(&mut game);
            let mut n = 0;
            for _ in 0..10 {
                rt.frame(&mut game, 0.01);
                if rt.reload_requested() {
                    n += 1;
                    rt.reload(&mut game).unwrap();
                }
            }
            (n, texts(&rt.take_lines()))
        })
    };
    // Asked while loading, it would load them again every frame.
    let (n, t) = reloads("mods.reload()");
    assert_eq!(n, 0);
    assert_eq!(t, ["mods.reload() is ignored while the mods load"]);
    let (n, _) = reloads(r#"on("mods_loaded", function() mods.reload() end)"#);
    assert_eq!(n, 0);
    // Later it reloads at the next frame (here every frame: each new load
    // asks again, as this mod is written to).
    let (n, _) = reloads(r#"on("frame", function() mods.reload() end)"#);
    assert_eq!(n, 10);
}

#[test]
fn mod_setting_cannot_put_a_close_on_the_settings_table() {
    // `mod.settings` can be a metatable (`setmetatable(o, mod.settings)`):
    // a `__close` key written by `mod.setting` would run, after the
    // watchdog stopped the loop, where nothing stops it.
    let t = run_quick(
        "setting-close",
        r#"local o = setmetatable({}, mod.settings)
           local loop = function() while true do end end
           print(pcall(mod.setting, "__close", loop))
           print(pcall(mod.setting, "__gc", true))
           print(pcall(mod.setting, 5, 1))
           print(pcall(mod.setting, "f", loop))
           print(pcall(mod.setting, "t", setmetatable({}, {__index = loop})))
           print(pcall(mod.setting, "u", {inner = {loop}}))
           print(rawget(mod.settings, "__close"), rawget(mod.settings, "__gc"))
           for _ in next, {1}, nil, o do while true do end end"#,
        |_, _| {},
    );
    assert_eq!(t.len(), 8, "{t:?}");
    assert!(
        t[0].starts_with("false") && t[0].contains("reserved"),
        "{t:?}"
    );
    assert!(
        t[1].starts_with("false") && t[1].contains("reserved"),
        "{t:?}"
    );
    assert!(
        t[2].starts_with("false") && t[2].contains("must be a string"),
        "{t:?}"
    );
    for l in &t[3..6] {
        assert!(
            l.starts_with("false") && l.contains("the default must be"),
            "{t:?}"
        );
    }
    assert_eq!(t[6], "nil nil");
    // The loop over a value that cannot be closed fails, it does not hang.
    assert!(
        t[7].starts_with("error:") && !stopped_for_time(&t[7]),
        "{t:?}"
    );
    // Plain settings still work.
    let t = run_quick(
        "setting-ok",
        r#"print(mod.setting("speed", 2), mod.setting("name", "x"), mod.setting("on", true))
           print(mod.setting("colors", {1, 2, {a = "b"}})[3].a, mod.settings.speed)"#,
        |_, _| {},
    );
    assert_eq!(t, ["2 x true", "b 2"]);
}

#[test]
fn a_mod_cannot_trap_the_next_mod_through_an_event_field() {
    // The table's own metatable is locked; a field's value replaced by a
    // table with a metatable (or any value that runs code when read) must
    // not reach the next listener either: it is stopped, not the next mod.
    for (name, first) in [
        (
            "creature",
            "e.creature = setmetatable({}, {__index = function() while true do end end})",
        ),
        ("error", "e.creature = setmetatable({}, {__index = error})"),
        (
            "damage",
            "e.damage = setmetatable({}, {__mul = function() while true do end end})",
        ),
        (
            "name",
            "e.name = setmetatable({}, {__tostring = function() while true do end end})",
        ),
        (
            "nested",
            "e.extra = {inner = setmetatable({}, {__index = error})}",
        ),
    ] {
        let first = format!("on('hit', function(e) {first} end)");
        let t = within(30, move || {
            let s = Scratch::new("event-field");
            let a = s.add_mod("aaa", &[("main.lua", first.as_str())]);
            let b = s.add_mod(
                "bbb",
                &[(
                    "main.lua",
                    "on('hit', function(e) e.damage = e.damage * 2
                       print('bbb', e.creature.alive, e.damage, tostring(e.name), e.extra) end)",
                )],
            );
            let mut rt = quick(&s, vec![a, b], MEMORY_LIMIT_TEST, 300);
            let mut game = Fake::hunt();
            game.creatures.push(CreatureInfo {
                id: 1,
                alive: true,
                ..Default::default()
            });
            rt.start(&mut game);
            rt.new_hunt(&mut game, 1);
            let mut ev = TickEvent::Hit {
                creature: 1,
                weapon: 0,
                damage: 1.0,
                mortal: false,
            };
            rt.hook(&mut game, &mut ev);
            let damage = match ev {
                TickEvent::Hit { damage, .. } => damage,
                _ => -1.0,
            };
            let mut t = texts(&rt.take_lines());
            t.push(format!("damage {damage}"));
            t.push(format!("{:?}", rt.status()));
            t
        });
        assert_eq!(t.len(), 4, "{name}: {t:?}");
        assert!(
            t[0].starts_with("error:") && !stopped_for_time(&t[0]),
            "{name}: {t:?}"
        );
        assert_eq!(t[1], "bbb true 2.0 hit nil", "{name}: {t:?}");
        assert_eq!(t[2], "damage 2", "{name}: {t:?}");
        assert!(
            t[3].contains(r#"("aaa", Some"#) && t[3].contains(r#"("bbb", None"#),
            "{name}: {t:?}"
        );
    }
}

#[test]
fn listeners_still_chain_changes_through_the_event() {
    // Each listener has a copy, but what it changes is what the next one
    // and the game see, as before.
    let t = run_quick(
        "event-chain",
        r#"on("hit", function(e) e.damage = e.damage + 1 e.note = {list = {1}} end, 10)
           on("hit", function(e)
             e.note.list[#e.note.list + 1] = 2
             print("b", e.damage, #e.note.list, e.creature ~= nil)
             e.cancelled = true
           end, 5)
           on("hit", function(e) print("c", e.damage, e.cancelled, #e.note.list) end, 1)
           on("mine", function(e) e.total = (e.total or 0) + e.n end)
           on("mine", function(e) e.total = e.total * 2 e.seen = {true} end)
           local d = {n = 5}
           local back = events.emit("mine", d)
           print("emit", back ~= d and d.total == nil and d.name == nil, back.total, back.seen[1], back.name)
           local cyc = {} cyc.me = cyc
           on("cyc", function(e) print("cyc", e.me.me == e.me, e.me ~= cyc) end)
           events.emit("cyc", cyc)
           print("cyc after", cyc.me == cyc)
           print(pcall(events.emit, "mine", {n = 1, bad = setmetatable({}, {})}))
           print(pcall(events.emit, "mine", {n = 1, deep = {bad = setmetatable({}, {})}}))"#,
        |rt, g| {
            let mut ev = TickEvent::Hit {
                creature: 1,
                weapon: 0,
                damage: 1.0,
                mortal: false,
            };
            rt.hook(g, &mut ev);
            assert!(matches!(ev, TickEvent::Hit { damage, .. } if damage == 2.0));
        },
    );
    assert_eq!(t.len(), 7, "{t:?}");
    assert_eq!(t[0], "emit true 10 true mine");
    assert_eq!(t[1], "cyc true true");
    assert_eq!(t[2], "cyc after true");
    assert!(
        t[3].starts_with("false") && t[3].contains("metatable"),
        "{t:?}"
    );
    assert!(
        t[4].starts_with("false") && t[4].contains("metatable"),
        "{t:?}"
    );
    assert_eq!(t[5], "b 2.0 2 true");
    assert_eq!(t[6], "c 2.0 true 2");
}

#[test]
fn class_style_mods_keep_working_with_locked_metatables() {
    let t = run_quick(
        "class-style",
        r#"local A = class() function A:hi() return "A" end
           local B = class(A)
           local b = B()
           print(b:hi(), getmetatable(B).__index == A, getmetatable(b) == B)
           print(pcall(function() return table.copy(B)() ~= nil end))
           print(pcall(function() return table.deepcopy({k = B}).k() ~= nil end))
           -- A table used as a metatable can get a new metatable later.
           local Base = {} Base.__index = Base function Base.f() return "base" end
           local X = {} X.__index = X
           local x = setmetatable({}, X)
           print(setmetatable(X, {__index = Base}) == X, x.f())
           print(pcall(setmetatable, X, {__close = function() end}))
           X.__newindex = function(t, k, v) rawset(t, k, v) end
           print(pcall(function() X.__close = print end))
           print(setmetatable(X, nil) == X, x.f)
           -- The lock stays: no `__close` after the change either.
           print(pcall(function() X.__close = print end))"#,
        |_, _| {},
    );
    assert_eq!(t.len(), 8, "{t:?}");
    assert_eq!(t[0], "A true true");
    assert_eq!(t[1], "true true");
    assert_eq!(t[2], "true true");
    assert_eq!(t[3], "true base");
    assert!(
        t[4].starts_with("false") && t[4].contains("__close is not allowed"),
        "{t:?}"
    );
    assert!(
        t[5].starts_with("false") && t[5].contains("__close"),
        "{t:?}"
    );
    assert_eq!(t[6], "true nil");
    assert!(
        t[7].starts_with("false") && t[7].contains("__close"),
        "{t:?}"
    );
}

#[test]
fn a_class_metatable_edited_after_use_is_read_live() {
    let t = run_quick(
        "class-late-edit",
        r#"local A = class() function A:hi() return "A" end
           local C = class() function C:hi() return "C" end
           local B = class(A)
           local b = B()
           print(b:hi())
           getmetatable(B).__index = C
           print(b:hi())
           local mt = {}
           local K = setmetatable({}, mt) K.__index = K
           local k = setmetatable({}, K)
           mt.__index = A
           print(k.hi == A.hi)
           local D = class()
           local d = D()
           getmetatable(D).__call = function(cls, n) return n end
           print(D(5), pcall(function() return setmetatable({}, K)() end))
           getmetatable(D).__call = function(cls, n) return n * 2 end
           print(D(5))
           print(pcall(function() getmetatable(D).__close = print end))"#,
        |_, _| {},
    );
    assert_eq!(t.len(), 6, "{t:?}");
    assert_eq!(t[0], "A");
    assert_eq!(t[1], "C");
    assert_eq!(t[2], "true");
    assert!(t[3].starts_with("5 false"), "{t:?}");
    assert_eq!(t[4], "10");
    assert!(
        t[5].starts_with("false") && t[5].contains("__close"),
        "{t:?}"
    );
}

#[test]
fn a_refused_setmetatable_is_reported_at_the_mods_line() {
    let t = run_with(
        "refused-line",
        "local p = setmetatable({}, {})\nlocal e = setmetatable({}, {__metatable = 1})\nsetmetatable(e, {})",
        &[],
        300,
        |_, _| {},
    );
    assert_eq!(t.len(), 1, "{t:?}");
    assert!(
        t[0].starts_with("error: main.lua:3: cannot change a protected metatable"),
        "{t:?}"
    );
    let t = run_quick(
        "refused-gc-line",
        "setmetatable({}, {__gc = true})",
        |_, _| {},
    );
    assert!(t[0].starts_with("error: main.lua:1: "), "{t:?}");
}

/// Runs `main` and the steps; the lines printed, with the loops' finalizer
/// marker `ran` kept visible (a finalizer or `__close` prints it).
fn guard_lines(name: &str, main: &str) -> Vec<String> {
    run_quick(name, main, |rt, g| {
        for _ in 0..5 {
            rt.frame(g, 0.01);
        }
    })
}

/// No finalizer or `__close` ran, and every attempt was refused.
fn assert_refused(name: &str, t: &[String]) {
    assert!(!t.is_empty(), "{name}: nothing printed");
    for l in t {
        assert_ne!(l, "ran", "{name}: {t:?}");
        assert!(
            l.starts_with("false") && (l.contains("not allowed") || l.contains("cannot get")),
            "{name}: {t:?}"
        );
    }
}

#[test]
fn a_gc_or_close_field_is_refused_in_each_variant() {
    // Each variant tries to get a finalizer or `__close` onto a table, then
    // drops it and collects: nothing may print `ran`.
    let end = "\nlocal keep = nil collectgarbage() collectgarbage()";
    for (name, main) in [
        // The field is set before the guard is installed.
        (
            "before",
            "local mt = {__gc = function() print('ran') end}
             print(pcall(setmetatable, {}, mt))",
        ),
        (
            "before-close",
            "local mt = {__close = function() print('ran') end}
             print(pcall(setmetatable, {}, mt))",
        ),
        // The field is set after the table became a metatable.
        (
            "after",
            "local mt = {}
             setmetatable({}, mt)
             print(pcall(function() mt.__gc = function() print('ran') end end))
             print(pcall(rawset, mt, '__close', function() print('ran') end))",
        ),
        // The guarded table's own metatable.
        (
            "guarded",
            "local mt = {}
             setmetatable({}, mt)
             print(pcall(setmetatable, mt, {__gc = function() print('ran') end}))",
        ),
        // A class: inheritance through setmetatable with the field on the
        // parent or on the class's own metatable.
        (
            "class",
            "local P = {__gc = function() print('ran') end}
             local C = {}
             C.__index = C
             print(pcall(setmetatable, C, P))",
        ),
        (
            "class-late",
            "local C = class()
             print(pcall(function() getmetatable(C).__gc = function() print('ran') end end))
             print(pcall(setmetatable, C, {__close = function() print('ran') end}))",
        ),
    ] {
        let t = guard_lines(name, &format!("{main}{end}"));
        assert_refused(name, &t);
    }
}

#[test]
fn a_gc_or_close_field_is_refused_on_event_data() {
    let s = Scratch::new("event-gc");
    let m = s.add_mod(
        "aaa",
        &[(
            "main.lua",
            "on('hit', function(e)
               print(pcall(setmetatable, e, {__gc = function() print('ran') end}))
               print(pcall(setmetatable, e.extra or {}, {__close = function() print('ran') end}))
               print(pcall(function() getmetatable(e).__gc = print end))
               collectgarbage()
             end)",
        )],
    );
    let mut rt = quick(&s, vec![m], MEMORY_LIMIT_TEST, 300);
    let mut game = Fake::hunt();
    game.creatures.push(CreatureInfo {
        id: 1,
        alive: true,
        ..Default::default()
    });
    rt.start(&mut game);
    rt.new_hunt(&mut game, 1);
    let mut ev = TickEvent::Hit {
        creature: 1,
        weapon: 0,
        damage: 1.0,
        mortal: false,
    };
    rt.hook(&mut game, &mut ev);
    let t = texts(&rt.take_lines());
    assert_eq!(t.len(), 3, "{t:?}");
    for l in &t {
        assert_ne!(l, "ran", "{t:?}");
        assert!(l.starts_with("false"), "{t:?}");
    }
}
