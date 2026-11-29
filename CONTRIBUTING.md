# Contributing

All communication happens on GitHub Issues/PRs; don't email maintainers.

Search existing issues before reporting a bug, and use the bug report form.
Keep pull requests focused, explain what changed, and describe how you tested it.
Discuss major architectural or gameplay changes in an issue first. Follow the
conventions in [the development guide](docs/DEVELOPMENT.md).

All participation is covered by the [Code of Conduct](CODE_OF_CONDUCT.md).
Report security issues privately as described in [SECURITY.md](SECURITY.md).

## Build and check

Install stable Rust (1.95 or newer). On Linux, install the ALSA and udev
development headers listed in the [build guide](docs/PLAYING.md#build-from-source).

```sh
git clone https://github.com/isaiahboland-dotcom/Carnivores-Rust-Rewrite-and-ConsolePorts.git c2rs
cd c2rs/pc-ver
cargo build --locked --release
cargo run --locked --release -p c2-launcher --bin c2-launcher
```

Before submitting Rust changes, run formatting, Clippy and the tests from `pc-ver/`:

```sh
cargo fmt --all
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace --all-features
```

Dependencies are checked for licences, yanked versions and security advisories
with cargo-deny; the policy is in `pc-ver/deny.toml`. To run it locally, install
cargo-deny 0.20.2 (`cargo install cargo-deny --version 0.20.2 --locked`) and run
`cargo deny --locked check advisories licenses bans sources` from `pc-ver/`.
CI checks the other workspaces' lockfiles the same way; the comment at the top of
`pc-ver/deny.toml` shows the options to add.

Links between the Markdown files are checked by `python3 tools/test_doc_links.py`;
a new guide under `docs/` also goes into the [documentation index](docs/README.md).

## Releases

Release steps, versioning and bundle validation are in
[docs/RELEASING.md](docs/RELEASING.md).

## Gameplay regression scenarios

Unit tests do not show whether a change altered how the game plays. For any
change to gameplay, AI, rendering, file loading or performance, including
AI-assisted fixes and optimizations, run the regression scenario before and
after the change and compare the two, as described in
[Validating a change](docs/REGRESSION.md#validating-a-change). An optimization
or refactor must leave the checkpoint state hashes unchanged; a bug fix that
changes them must say which ones and why. Include the results in the pull
request.

## Console builds

Console builds need separate toolchains. Follow the [3DS guide](docs/3DS.md)
or the [Wii U build instructions](wiiu-ver/perf-probe/README.md#build-and-install-demo)
for nightly Rust and devkitPro setup. State which hardware or emulator you tested.

## Files you must not share

Do not commit or attach SDK files, SDK binaries, original game assets, mod files,
or the original C++ source to issues or pull requests. Users supply their own
game and mod files; keep generated packs local. Tests must use synthetic fixtures.
Recipes may share credits, download links and hashes, as described in the
[distribution rules](docs/DEVELOPMENT.md#2-legal--distribution-rules-hard-rules).

Contributions are licensed under the project's [MIT license](LICENSE).
