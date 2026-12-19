//! Lua patterns that backtrack without end must stop with a script error,
//! and ordinary patterns must give the results they always did.

use super::hardening::run_with;

/// Runs `main` with a watchdog of 20 s (the probe is slow in a debug build); the lines printed.
fn run(name: &str, main: &str) -> Vec<String> {
    run_with(name, main, &[], 20_000, |_, _| {})
}

const BAD: &str = r#"local s = string.rep("a", 3000)
   local p = string.rep("a*", 12) .. "b""#;

#[test]
fn a_backtracking_pattern_stops_with_an_error() {
    // 3000^12 steps if left alone: `within` fails the test after 60 s.
    let main = format!(
        r#"{BAD}
           local calls = {{
             function() return string.find(s, p) end,
             function() return string.match(s, p) end,
             function() return s:gsub(p, "x") end,
             function() for _ in string.gmatch(s, p) do end end,
             function() return s:find(p, 1000) end,
           }}
           for _, f in ipairs(calls) do
             local ok, err = pcall(f)
             print(ok, tostring(err):find("too much work", 1, true) ~= nil)
           end
           print("alive")"#
    );
    let t = run("pattern_hang", &main);
    assert_eq!(t.len(), 6, "{t:?}");
    for line in &t[..5] {
        assert_eq!(line, "false true", "{t:?}");
    }
    assert_eq!(t[5], "alive");
}

#[test]
fn ordinary_patterns_give_the_same_results() {
    let t = run(
        "pattern_normal",
        r#"print(string.find("hello world", "o w"))
           print(string.find("hello world", "o", 6))
           print(string.find("a.b", ".", 1, true))
           print(("key=value"):match("(%w+)=(%w+)"))
           print(("abc"):match("()b()"))
           print(("THE (quick) fox"):find("%((%a+)%)"))
           print(("x = f(a(b)c)"):match("%b()"))
           print(("THE END"):gsub("%f[%a]%a+", string.lower))
           print(("hello"):gsub("l", {l = "L"}))
           print(("abc"):gsub("", "-"))
           print(("a,b,,c"):gsub(",", ";", 2))
           print(("abab"):match("^(ab)%1$"))
           local words = {}
           for w in ("one two  three"):gmatch("%a+") do words[#words + 1] = w end
           print(table.concat(words, "|"))
           print(pcall(string.find, "a", "[a"))
           print(pcall(string.rep))
           local big = string.rep("word ", 200000)
           print(#big:gsub("%s+", ""), select(2, big:gsub("%a+", "")))"#,
    );
    let want = [
        "5 7",
        "8 8",
        "2 2",
        "key value",
        "2 3",
        "5 11 quick",
        "(a(b)c)",
        "the end 2",
        "heLLo 2",
        "-a-b-c- 4",
        "a;b;,c 2",
        "ab",
        "one|two|three",
    ];
    assert_eq!(t[..want.len()], want, "{t:?}");
    assert!(
        t[13].starts_with("false") && t[13].contains("malformed pattern"),
        "{t:?}"
    );
    assert!(
        t[14].starts_with("false") && t[14].contains("bad argument"),
        "{t:?}"
    );
    assert_eq!(t[15], "800000 200000");
}
