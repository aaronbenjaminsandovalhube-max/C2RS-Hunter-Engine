# Script API conformance tests

Five tests of the shared script API 1, copied unchanged from The Herbivores Project's conformance suite
(`tests/script/<name>` in its `Herbivores` repository, revision ceb2b24; MIT License, Copyright (c) 2026 The
Herbivores Project contributors, its notice in [LICENSE](LICENSE)): `core_basics`, `core_hunt`, `core_hunt_info`, `core_weather` and `core_misc`
(with its `conformance_beep.wav`, a made tone). The same files run in the HD edition, which is why their `mod.json`
names every base game and the HD edition's API number.

`script-api-1.json` is script API 1 itself, copied unchanged from the same revision (`api/script-api-1.json`). The
`api_coverage` test of `c2-script` reads it, looks up every function, field and method in a running mod, checks each
event's name against the events the runtime fires, and checks the counts (160, 152, 34, 18):
`cargo test -p c2-script api_coverage -- --nocapture` prints the counts and anything missing.

Each is a script mod that prints one `TEST PASS` / `TEST FAIL` / `TEST SKIP` line per check, then `TEST DONE`.
`c2-pc script-test` runs one ([MODDING.md](../../../../docs/MODDING.md#script-mods-lua)):

```sh
cargo run -p c2-pc --features lua -- script-test crates/c2-script/conformance/core_basics GAME
cargo run -p c2-pc --features lua -- script-test crates/c2-script/conformance/core_hunt GAME --hunt
cargo run -p c2-pc --features lua -- script-test crates/c2-script/conformance/core_hunt_info GAME --hunt
cargo run -p c2-pc --features lua -- script-test crates/c2-script/conformance/core_weather GAME --hunt
cargo run -p c2-pc --features lua -- script-test crates/c2-script/conformance/core_misc GAME
```

`--synthetic` in place of `GAME` runs them on a small game the runner writes itself (one map, one species, one
weapon, made by C2RS's own writers), as CI does: no game files are needed.

Update them from the shared suite as they are; a change made here would no longer test the same thing as in the
other edition.
