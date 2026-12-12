# Script API conformance tests

Three tests of the shared script API 1, copied unchanged from The Herbivores Project's conformance suite
(`tests/script/<name>` in its `Herbivores` repository; MIT License, Copyright (c) 2026 The Herbivores Project
contributors): `core_basics` and `core_hunt` from revision 030c239, `core_hunt_info` from revision 3750b5b (both
2026-12-10; the same files in 3de3317, where script API 1 was frozen). The same files run in the HD edition, which
is why their `mod.json` names its games and API number.

Each is a script mod that prints one `TEST PASS` / `TEST FAIL` / `TEST SKIP` line per check, then `TEST DONE`.
`c2-pc script-test` runs one ([MODDING.md](../../../../docs/MODDING.md#script-mods-lua)):

```sh
cargo run -p c2-pc --features lua -- script-test crates/c2-script/conformance/core_basics GAME
cargo run -p c2-pc --features lua -- script-test crates/c2-script/conformance/core_hunt GAME --hunt
cargo run -p c2-pc --features lua -- script-test crates/c2-script/conformance/core_hunt_info GAME --hunt
```

`--synthetic` in place of `GAME` runs them on a small game the runner writes itself (one map, one species, one
weapon, made by C2RS's own writers), as CI does: no game files are needed.

Update them from the shared suite as they are; a change made here would no longer test the same thing as in the
other edition.
