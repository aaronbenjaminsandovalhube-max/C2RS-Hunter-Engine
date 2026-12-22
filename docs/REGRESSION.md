# Gameplay regression scenarios

Scripted, deterministic hunts that check a build still loads a map,
places the animals, fires every weapon and opens every screen, and that
it looks and performs as it did. The engine behind it is in this
repository. Recordings, screenshots and reports stay local
(`regression-sim-recordings/` is gitignored) because they are made from the
player's own game files.

For isolated animal texture captures from PC games, APKs and addons, see
[Texture fidelity review](TEXTURE-REVIEW.md). Its screenshots and review reports
stay local; its runner and configuration format are public.

## Contents

- [Master audit](#master-audit)
  - [Master report](#master-report)
  - [Findings and review](#findings-and-review)
- [Reference parity](#reference-parity)
- [Test catalog (`c2test`)](#test-catalog-c2test)
  - [Running tests (`c2test run`)](#running-tests-c2test-run)
  - [Sessions and history](#sessions-and-history)
- [Validating a change](#validating-a-change)
  - [What a passing run proves, and what it does not](#what-a-passing-run-proves-and-what-it-does-not)
  - [Steps](#steps)
- [Pieces](#pieces)
- [The canonical scenario: `vanilla_map2_four_dinos`](#the-canonical-scenario-vanilla_map2_four_dinos)
  - [Per game](#per-game)
  - [Test mode](#test-mode)
  - [APK-built bases](#apk-built-bases)
  - [Standalone games: `standalone_map2_four_dinos`](#standalone-games-standalone_map2_four_dinos)
- [Kill animations: `kill_animations`](#kill-animations-kill_animations)
- [Behaviours: `behaviours`](#behaviours-behaviours)
- [Commands](#commands)
  - [Deliberate faults](#deliberate-faults)
- [Recordings](#recordings)
  - [Build identity](#build-identity)
  - [Metrics](#metrics)
  - [Determinism](#determinism)
- [Published vanilla baselines](#published-vanilla-baselines)
- [Comparing with a baseline](#comparing-with-a-baseline)
  - [Making and approving a baseline](#making-and-approving-a-baseline)
- [CI](#ci)
- [Platforms](#platforms)
- [Automation feasibility (RT-1)](#automation-feasibility-rt-1)
  - [Isolated headless session](#isolated-headless-session)
  - [Original engine under Wine: go](#original-engine-under-wine-go)
  - [PC renderer: go](#pc-renderer-go)
  - [3DS in Azahar: go, with app changes](#3ds-in-azahar-go-with-app-changes)
  - [Wii U in Cemu: limited go](#wii-u-in-cemu-limited-go)
  - [Simulation across platforms](#simulation-across-platforms)
- [Original engines](#original-engines)
  - [Kill animations in the original](#kill-animations-in-the-original)
  - [Behaviours in the original](#behaviours-in-the-original)
- [Prepared games](#prepared-games)
- [Limitations](#limitations)
- [Bounded fleeing](#bounded-fleeing)
  - [Bounded flight scenario: `flee_bounds`](#bounded-flight-scenario-flee_bounds)
- [Hardcore hunt](#hardcore-hunt)
- [Awareness](#awareness)
- [World zones](#world-zones)
- [DHC OS terminal](#dhc-os-terminal)
- [3DS memory plan](#3ds-memory-plan)

## Master audit

`tools/regression_audit.py` runs configured tests, builds both current Rust
binaries and the native Wine hook, captures gameplay and isolated animals,
then creates original/Rust comparisons and one linked HTML report. Requires
Python 3.11+, the existing Rust/C toolchains, owned game data, a GPU, and the
Wine/Pillow/NumPy dependencies of the original capture tools. It runs locally;
it does not install dependencies or upload results.

```sh
cp -n tools/regression-audit.example.toml source/regression-audit.toml
# Edit the private game paths, texture inventories and desired coverage.
python3 tools/regression_audit.py --config source/regression-audit.toml
```

Keep an existing private configuration when rerunning an audit; the copy command
above does not overwrite it. Run the Python command from the repository root.
It prints the absolute path to the new master `report.html` before starting.
Open that file locally after completion, or during the run to see completed
steps. A full audit can take substantial time and disk space, especially the
exhaustive animation captures. The original-engine stages of one game install
(gameplay scenarios and native textures) share a Wine work folder, prefix and
game copy, in the audit's `native-work/`. These are working copies of several
gigabytes with no results in them, so the audit removes them when it ends,
also after a failure or an interruption. Set top-level
`keep_native_work = true` to keep them (the native scene review needs one).

To check configuration without starting tests or captures, or to choose an
explicit new destination:

```sh
python3 tools/regression_audit.py --config source/regression-audit.toml --dry-run
python3 tools/regression_audit.py --config source/regression-audit.toml \
    --out regression-sim-recordings/my-new-audit
```

The example includes all-features workspace tests with local C2 data, portable
core tests, Python tooling tests, cooker tests, format parity, portable Wii U C
tests (including legacy upload), the C2/Ice Age tours, kills and behaviours,
the Genesis standalone tour, compact/exhaustive textures and native texture
references. Add prepared APK bases and addon packs as `[[game]]` entries;
console hardware/emulator validation is separate. Every test/build entry
accepts `name`, an argument-array `argv`, optional `cwd` and `env`. Commands
run sequentially without shell expansion, so GPU tests do not compete.
`{repo}` and `{audit}` are available in command arguments and paths.

The Cargo test commands use `--no-fail-fast`: a failing test binary remains a
failure, while the other binaries still run. This prevents one early failure
from hiding the rest of the audit's coverage.

Native captures need a session that permits Wine's local server sockets and
display access. A restricted execution sandbox can reject `wineboot` with
`wineserver: bind: Operation not permitted`; this is an infrastructure error,
not an engine accuracy result. Run the audit with the appropriate execution
permission instead of disabling the original-engine checks. Wine startup,
desktop-configuration and path-conversion errors are fatal and retain their
diagnostics. Prepared addon packs must contain readable area/model files;
old pack symlinks into a cleaned `target/` directory must be rebuilt or the
private configuration pointed at a complete pack with the required models.
The native script is archived in its run directory and staged byte-for-byte
under a short relative filename in the private game copy. This avoids Win32's
260-character input-path buffer limit; unreadable or overlong hook script
inputs are rejected instead of running an unscripted hunt and reporting a
misleading gameplay failure.

For a focused rerun, add `--only PATTERN` (a glob on step names, repeatable):
`--only 'kill_animations-ice-age*'` runs that game's kill captures and their
comparison, `--only 'texture-original-*'` the native texture references.
Steps named in `capture_requires`/`original_requires` still run; everything
else is skipped. A top-level
`related_reports = ["{repo}/regression-sim-recordings/PRIOR_AUDIT/report.html"]`
adds links to prior audits without replacing their results or approvals; a
linked report that no longer exists is listed as missing.

The native adapters currently cover the supported PC executables, not the
Android games running on a device. APK Rust captures therefore do not imply
an Android-original visual reference. Add explicit native references only
when a capture adapter exists; do not substitute stock PC pictures for APKs.

Outputs use a fresh ignored `regression-sim-recordings/audit-<UTC>-<id>/`.
`audit.json` records commands, exit codes, duration, blocked prerequisites and
comparison coverage; `config.json` records requested coverage. The report
updates after each command; failures do not stop unrelated suites. Timeouts
terminate the command process group. Ctrl-C retains a partial report.
Existing destinations are refused. Use `--out NEW_DIRECTORY` to choose one.

### Master report

`report.html` is one page for the whole audit (`report-data.js` beside it holds
its data; both are regenerated, never edited). Its tabs:

| Tab | Contents |
|---|---|
| Overview | Totals, the coverage matrix (game × scenario × engine) and the pixel statistics of every screenshot set |
| Findings | Every failed command, failed stage, kill/behaviour parity difference, pixel-tolerance exceedance and coverage gap derived from the results, plus the tracked investigations declared in the configuration |
| Gameplay comparisons | Original and Rust captures of each checkpoint, paired by name |
| Matched screenshots | Native, Rust and difference pictures of isolated animals at the same pose and camera |
| Compact sweep / Full sweep | The routine two-sided sweep and the exhaustive all-animation sweep (Rust only) |
| Commands and files | Each command with its log, and every child report and JSON result |

Every gallery filters by game, scenario or capture set, asset/weapon/animal,
engines present, discrepancy type, capture validity, changed-pixel range and
review status; search takes several words and `-word` exclusions. Results sort
by name, asset, difference or review status, page instead of scrolling, and
show either as full comparisons (large pictures with details) or a compact
grid. Clicking a picture opens a viewer with previous/next (arrow keys) and a
blink comparison (`B`). Filters live in the address, so a view can be
bookmarked; findings link to the captures they describe.

Coverage states are separate from results. *Completed*: the run passed and
recorded captures. *Failed*: captures exist but a stage failed. *Invalid*: the
run recorded no captures. *Missing*: no run was recorded. *Blocked*: a
prerequisite did not pass. *Unsupported*: no native adapter is configured for
that game; nothing is substituted. A checkpoint captured by one engine only is
listed as unpaired, never as a comparison. Both engines' tours capture
`_ready`, `_fire` and `_after` for each weapon and `_open` and `_closed` for
each screen; audits recorded before the Rust tour gained `_ready`, `_after`
and `_closed` (2026-11-12) show those as original-only.

Capture validity, pixel parity and functional results are separate fields.
Gameplay pictures have no pixel metric (renderers and animal placement
differ) and say so instead of showing a percentage. For matched screenshots
the report shows each capture's changed-pixel fraction against the native
review's unchanged threshold, and mean, median, p95 and maximum per set with
equal weight per valid capture. These are not an engine accuracy percentage:
backgrounds, rasterization and asset selection affect them. An invalid
capture has no pixel score. A successful capture command establishes capture
validity only; do not read its exit code as a fidelity verdict. A missing
original capture is incomplete coverage, never replaced with Rust or
historical pictures.

Rebuild the report of an existing audit without rerunning anything (after a
tool update, or to refresh declared findings from the configuration):

```sh
python3 tools/regression_audit.py --report latest
python3 tools/regression_audit.py --report regression-sim-recordings/AUDIT --config source/regression-audit.toml
```

### Findings and review

`[[finding]]` entries in the private configuration (see the example file)
describe tracked investigations: id, title, summary, state, references, an
optional `view` selecting the related captures, and evidence pictures. Evidence
is copied into the audit's `evidence/` directory so it outlives the run it
came from.

Each finding and comparison has a review status (pending, investigating,
confirmed issue, explained difference, accepted) with notes and evidence.
Reviews are stored apart from the capture results, in `reviews.json`, and
nothing is accepted automatically. A review whose underlying result has since
changed is shown as pending with its notes kept. To save reviews straight
into the audit directory, open the report through the local review server:

```sh
python3 tools/regression_audit.py --serve latest
```

It listens on the loopback interface only and writes nothing but
`reviews.json`. When `report.html` is opened as a file instead, reviews stay
in that browser; use *Export reviews* and place the downloaded `reviews.json`
in the audit directory (or *Import reviews*) to keep them with the audit.

An audit exits nonzero for any failed, blocked, timed-out or interrupted command,
or missing comparison. It never approves/publishes baselines or archives/prunes
media. Review the report before following the existing baseline approval or
[texture archival](TEXTURE-REVIEW.md#compact-sweeps-and-disk-use) workflow.
`--dry-run` prints configuration without executing it.

Synthetic orchestration/report tests (no game data, GPU or Wine):

```sh
python3 -m unittest discover -s tools -p 'test_regression_audit.py'
```

CI runs every `tools/test_*.py` (packages in `tools/requirements-test.txt`).
These tests exercise continuation after failure, prerequisite blocking, timeouts,
`--only`, capture pairing, coverage states, findings, review storage and the
review server with synthetic fixtures. They do not establish visual fidelity
or replace a full audit on owned game data.

## Reference parity

The master audit also tracks how much of Carnivores 2 and the Modder's Edition
Engine the rewrite accounts for. It lists every function in both references and
every string their `Resources.cpp` compares data lines against. Full 1:1
correspondence is not the target: an intentional difference, such as a raised
limit, counts as accounted for.

```sh
python3 tools/parity_map.py check       # totals and validation, under a second
python3 tools/parity_map.py inventory   # regenerate the local inventory after updating a reference
```

The audit runs `check` as the `parity-map` step (`parity_map = false` turns it
off) and shows the results in the report's *Overview* and *Reference parity*
tabs, with history from earlier audits in the same folder.

| File | Contents |
|---|---|
| `source/parity/inventory.json` | Generated, local only and gitignored: file, name, line and body hash. Never committed |
| `docs/parity/map.toml` | Reviewed statuses, edited by hand. The format is described at its top |

| Status | Meaning | Required | Accounted for |
|---|---|---|---|
| `unreviewed` | Not looked at (anything not listed) | | no |
| `ported` | Same behaviour | Rust link, body hash | yes |
| `partial` | Some behaviour absent | Rust link, body hash, note | no |
| `diverged` | Different on purpose | Rust link, body hash, note | yes |
| `replaced` | Platform code with a different design | note | yes |
| `missing` | Wanted, absent | | no |
| `wont_port` | Not wanted | note | yes |

Evidence is recorded separately (`unit_test`, `scenario`, `compared_original`)
and names its tests. *No match* in the report means an unreviewed name that
occurs nowhere in our code. It is a lead for review, and a match is not proof
of a port.

The check fails when a linked Rust file or symbol is gone, a named test does not
exist, a reviewed reference function has changed, or the inventory differs from
the reference sources. Unreviewed and missing items do not fail it. Without
the inventory, as in CI, it prints a note that the inventory comparison was
skipped and still validates every claim in `docs/parity/map.toml` that does not
need it (statuses, notes, Rust links, symbols and tests);
`tools/test_parity_map.py` runs that validation there.

## Test catalog (`c2test`)

The catalog lists every test entry point with what it needs. `c2test` says which
can run on this computer and [runs them](#running-tests-c2test-run), captures
included. The linked report, findings and reviews still need the audit above.

```sh
cd pc-ver
cargo run -p c2-testkit -- list [--category NAME] [--platform NAME] [--json]
cargo run -p c2-testkit -- import-audit ../source/regression-audit.toml
cargo run -p c2-testkit -- doctor [--config FILE] [--platform NAME] [--json]
```

Entries are in `pc-ver/crates/c2-testkit/catalog/`; scenario entries
(`scenario/<scenario>/<game>`, with `/original` for the original engine) are
generated from the scenario files. To add a test, add an entry. A test that
reads a new game-data variable, or a new ignored test, fails `c2-testkit`'s own
tests until an entry covers it.

The private configuration is `c2test/config.toml` in the user's configuration
folder (`~/.config` on Linux, `%APPDATA%` on Windows), or `--config FILE`.
`import-audit` writes one from an audit configuration, lists what it left out
and never overwrites a file. Paths may start with `{repo}`; relative ones start
at the file's folder. Unknown keys are errors.

```toml
[games]                      # folders holding HUNTDAT, by the catalog's ids
c2 = "{repo}/source/c2-original"
ice-age = "/path/to/Carnivores Ice Age"
[data]
texture_compact = "{repo}/source/texture-review.toml"
wiiu_installs = ["/path/to/install"]
[3ds]
azahar = "/path/to/azahar"
[store]
path = "{repo}/regression-sim-recordings/lab"
```

`[data]` also takes `games_dir`, `fallen_kings_res`, `bilewaters_res`,
`texture_exhaustive`, `texture_original`, `pack_3ds` and `android_apk`. Further
sections: `[pc]` (`build_dir`, `wine`, `python`, `wine_prefixes`, `work_dir`,
`captures`), `[3ds]` (`app`, `pack`, `sd_dir`, `profile_template`, `captures`,
`models`) and `[wiiu]` (`cemu`, `app`, `install`, `profile_template`,
`captures`). `[store]` also takes `keep_per_test` and `keep_failure_days`.

Captures read these:

```toml
[pc]
repeat = 5             # scenario repeats; original_repeat for the original engine
size = "960x540"       # the render pass
[baselines]            # what a capture test is compared with
"scenario/vanilla_map2_four_dinos/c2" = "published"
"texture/compact" = "{repo}/regression-sim-recordings/approved-compact"
[env.original-wine]    # variables for one platform's tests, e.g. to keep a
DISABLE_LAYER = "1"    # graphics overlay out of the headless session
```

A baseline applies to scenario entries and to our engine's texture reviews:
`published` (scenarios only), or the folder of an earlier run. `import-audit`
brings over `repeat` and each game's baseline.

`doctor` prints tool versions, wrong paths in the configuration (including an
output folder inside a game folder) and one state per test:

| State | Meaning |
|---|---|
| `ready` | Everything it needs is there |
| `blocked` | Something is missing; each thing is named |
| `unchecked` | Nothing known missing, but something could not be checked |
| `manual`, `hardware-only` | A person runs it, with a console or headset if hardware |
| `planned`, `unsupported` | No runner yet, or it will not run (also: not on this system) |

`ready` is about prerequisites, not a result, and files named inside a texture
manifest are not checked. `doctor` runs no test or emulator and writes nothing.
It exits 1 when a configured path is wrong, 2 for a bad catalog, configuration
or command line.

### Running tests (`c2test run`)

```sh
cd pc-ver
cargo run -p c2-testkit -- run pc-workspace wiiu-c        # tests by id
cargo run -p c2-testkit -- run --group data --dry-run     # preview a group
cargo run -p c2-testkit -- run --category unit --label before-merge
cargo run -p c2-testkit -- run --all
```

`--group NAME` selects every `NAME/...` test; `--category` and `--platform`
narrow a selection, or make one alone. Nothing runs without a selection. Tests a
selected one `needs` are added and run first, and a test whose need did not pass
is blocked. `--dry-run` prints the queue with each test's `doctor` state and
writes nothing.

Runners exist for cargo tests, the Python tool tests, the Wii U C tests, the
real-data report, parity, the cooker checks, plain commands (the builds),
scenarios in both engines, texture reviews and menu parity. Scene reviews and
emulator runs are recorded as `unsupported`.

#### Captures

A capture needs `build/engines` (and, in the original, `build/original-hook`),
so selecting one builds first and uses that session's hook.

| Capture | Verdict |
|---|---|
| Scenario | `pass`; `fail` with the failed stages or differing repeats; with a baseline, `warn` for performance warnings and `not-compared` when the visual comparison did not run |
| Our texture review | `not-compared` without a baseline (the captures are valid, nothing judges them), else `pass` or `fail` |
| Original texture review | `needs-review` when captures differ from the original beyond the tolerance, else `pass` |
| Menu parity | `pass`, or `fail` when the menus start different hunts |

Each also needs its record (`metrics.json`, `review.json`, `menu_parity.json`):
a run that left none has not passed. Everything under the run's `out/` is kept
and hashed, except working data (`data/`, `models/`, `poses/`). The result
names the binaries, the original executable, the hook, the Wine version, the
renderer and the resolution the record names.

The original engine's tests share one game copy and Wine prefix per game in the
session's `shared/` folder, removed when the session ends (`--keep-work` keeps
it, for example for the native scene review). A run that does not finish keeps
the pictures and hook log captured so far under `out/partial/`.

They run in the [headless session](#isolated-headless-session): no window, no
input to this desktop, no screen reading and no network. It needs Linux,
gamescope, `xrdb`, `unshare` with unprivileged namespaces and
`XDG_RUNTIME_DIR`; without them the tests are blocked. `--visible` runs them on
the desktop instead, where a window opens.

| Exit code | Meaning |
|---|---|
| 0 | Something ran and nothing failed or was blocked |
| 1 | A test failed, crashed, timed out, was cancelled or hit an infrastructure error |
| 2 | Usage, catalog, configuration or store error; another run is in progress |
| 3 | Nothing failed, but a selected test was blocked, or none ran |

Each result has an outcome (completed, crashed, timed out, cancelled, blocked,
infrastructure error) and a separate verdict; only a completed run can pass.

- **Reading output.** A cargo or unittest run passes only with its summary
  printed and at least one test run. Output the runner cannot read fails.
- **Verdicts.** The real-data report with partial or skipped tests is `warn`. A
  successful performance entry is `not-compared`. A missing declared output
  turns a pass into a failure.
- **Retry.** Only an infrastructure error (a command that cannot start, Wine that
  cannot set up its prefix, a headless session that ends without the program's
  status) is run a second time, once; both logs are kept and the result says so.
- **Isolation.** Tests run one at a time. A lock in your configuration folder
  refuses a second session. A test inherits none of the variables catalog
  entries set (`C2_ORIGINAL_DIR` and the like), so it reads only what its own
  entry names, and none of the variables `cargo run` adds.
- **Stopping.** `c2test cancel` from another terminal ends the running test and
  records the rest as cancelled. Ctrl-C ends the run and `c2test` with it: the
  session stays partial and names the test that was running.
- **Processes.** On a timeout or cancellation, and after a test that leaves
  processes behind, they are ended. Linux finds them through `/proc`, including
  daemons that left the process tree (also a build cache or adb server the test
  started); Windows ends the tree with `taskkill`; macOS ends the command only.

On Windows, `cargo run` keeps `c2test.exe` open, so a test that rebuilds the PC
workspace cannot replace it. Build once and start a copy, or set
`pc.build_dir` to another folder.

### Sessions and history

Sessions are kept in `store.path`, `--store DIR`, or
`regression-sim-recordings/lab/` (gitignored, and the store writes its own
`.gitignore`). A store inside a game folder is refused.

```
sessions/<UTC>-<id>/session.json    the record, saved before and after each test
sessions/<UTC>-<id>/runs/NNN-<test>/log.txt, out/
index.json                          a cache; `history --rebuild` makes it again
```

A record names the checkout's commit and dirty flag, the definition's hash, tool
versions, the content hash of the game folders a test read (`HUNTDAT`), the hash
of a pack or APK it ran, and each kept file's hash. Records hold local paths:
do not publish them. Each test's `work/` folder is removed when it ends.

```sh
c2test show [SESSION]          # latest by default; --json for the record
c2test history [--test ID]
c2test import AUDIT_OR_RUN_DIR # an audit.json folder or one c2-regress run
c2test pin SESSION             # and unpin
c2test gc                      # preview; --apply removes
```

`import` reads the source and copies nothing: the session refers to its files,
and removing the session leaves them. Audit steps that are not scenario captures
appear as `audit/<step>`.

`gc` removes a session only if nothing protects it: it is not pinned, its record
can be read, it has no failure and is not partial within 30 days, and it holds
none of the last 10 runs of any test on a platform (blocked and cancelled
results do not count as runs). Only folders under `sessions/` are candidates.

## Validating a change

Much of this project's code is written with AI assistance. A fix or an
optimization can compile, pass the unit tests and still change how the game
behaves. The scenarios exist to catch that before it is merged. Use them for
every change to gameplay, AI, rendering, file loading or performance-sensitive
code, whoever wrote it.

### What a passing run proves, and what it does not

| Check | Catches | Strength |
|---|---|---|
| Functional (fails the comparison) | The map not loading, animals missing or dead, a weapon not firing exactly once, a screen that no longer opens, timeouts, panics, set-up errors | Strong, on any machine |
| Determinism (`--repeat 3` or more) | A change that makes the simulation depend on timing, threads or uninitialised state | Strong, on any machine |
| Checkpoint state hashes (manual, below) | A change to the hashed simulation state at any checkpoint: the hunter's pose, the weapon, the hunter's health, the open screens and the call, every animal's type, pose, clip, state, health and alarm and target timers, shots in flight, the ship, the effects (bursts, blood, water rings, snow) and the random stream (state hash version 2; hashes of another version, and original-engine runs, are reported as not comparable) | Strongest; only meaningful between runs on the same platform |
| Visual (fails the comparison) | A rendering change larger than the tolerance | Only against your own baseline, same GPU and driver. Published baselines have no screenshots |
| Performance (warns) | Slower frames or ticks, more memory | Only between runs on the same machine and settings. Published figures are reference only |

By default the comparison reports, but does not fail on, checkpoint state
hashes that differ from the baseline's: a change that moves an animal but
keeps all four alive still passes. For an optimization or refactor that must
not change behaviour, add `--same-state` (step 4 below).

Not covered by any scenario: the menus and hunt setup, the launcher, mod
merging and recipes, combined packs, sound, save files, animals stalking the
player over time (the kill scenario sets each killer down beside him),
Modder's Edition games beyond loading and the kills below, and every console
build. Changes there still need the unit tests and a hand-played check, as
described in the pull request.

### Steps

1. **Before the change**, on the base commit, record your own baseline (same
   machine, same game folder):
   ```sh
   cd pc-ver
   cargo build --release -p c2-pc -p c2-regress
   ./target/release/c2-regress run --scenario crates/c2-regress/scenarios/vanilla_map2_four_dinos.toml \
       --game-id c2 --game <DIR> --repeat 5 --label before
   ```
2. **After the change**, rebuild both binaries and run against it:
   ```sh
   cargo build --release -p c2-pc -p c2-regress
   ./target/release/c2-regress run --scenario crates/c2-regress/scenarios/vanilla_map2_four_dinos.toml \
       --game-id c2 --game <DIR> --repeat 5 --label after --baseline <BEFORE_RUN_DIR>
   ```
   Exit code 0 is required (5 means the visual comparison did not run: one
   of the two runs has no screenshots). Also run `--baseline published` to
   check against the public reference.
3. **Read `report.html`** of the candidate: every stage passed,
   `determinism.identical: true`, and the screenshots look right.
4. **Compare the state hashes**: add `--same-state` to the step 2 run (or to
   `c2-regress compare`), which fails on any difference and lists the
   checkpoints that differ in `comparison.json`; or by hand:
   ```sh
   diff <(jq -c '.checkpoints[]' <BEFORE_RUN_DIR>/metrics.json) \
        <(jq -c '.checkpoints[]' <AFTER_RUN_DIR>/metrics.json)
   ```
   - An optimization, refactor or cleanup must give **no output**: the same
     checkpoints at the same ticks with the same hashes. Any difference
     means behaviour changed; find out why before merging.
   - A bug fix that changes behaviour on purpose will differ. Say which
     checkpoints changed and why in the pull request, and check the
     screenshots for those checkpoints.
5. **Performance claims**: with `--repeat 3` or more on both runs, on the same
   machine, the comparison's performance section gives the change in median
   and p95 tick and frame times. Quote those figures; do not quote a single
   run or a different machine.
6. Repeat for every game the change can affect: Ice Age (`--game-id ice-age`)
   and the APK-built bases (`c2-apk`, `ice-age-apk`) when the change touches
   their code paths (mobile HUD, conversion, `HUNTDAT/MOBILE`).

When a change breaks a scenario on purpose (a new stage, a new check, a
different layout), bump the scenario's `version` and make new baselines
([Making and approving a baseline](#making-and-approving-a-baseline)). Never
edit a baseline to make a candidate pass.

To confirm the checks still catch problems after changing the runner itself,
run with `--inject` ([Deliberate faults](#deliberate-faults)): each fault must
make the comparison fail.

## Pieces

| Where | What |
|---|---|
| `pc-ver/crates/c2-core/src/scenario/` | The scenario run, shared by every frontend: set-up (`build`, `layout`), the scripts (`Director`; the kill script's steps and checks in `kills.rs`, the behaviour script's in `behaviour.rs`), pinning (`Hold`), state hashes, deliberate faults (`Inject`). No I/O. Compiles for the consoles' `portable-hunt` target. |
| `pc-ver/crates/c2-regress/` | `c2-regress` CLI: scenario files, the headless runner, recordings, comparison, `report.html` and the screenshot PDF. |
| `pc-ver/crates/c2-pc/src/regress.rs`, `hunt_view/regress.rs` | `c2-pc regress`: the same script through the PC renderer, offscreen. Started by `c2-regress run`. |
| `pc-ver/crates/c2-regress/scenarios/` | Versioned scenario files. |
| `pc-ver/crates/c2-regress/thresholds.toml` | Default comparison thresholds. |

## The canonical scenario: `vanilla_map2_four_dinos`

File: `scenarios/vanilla_map2_four_dinos.toml` (version 3).

1. Loads an area, daytime: the game's second (`HUNTDAT/AREAS/AREA2.MAP` /
   `.RSC`) for Carnivores 2, the fourth (`AREA4`) for Ice Age. Version 1
   used area 2 for Ice Age too, where terrain hid some of the animals from
   the first landing. The scenario id keeps its `map2` name so recordings
   and baselines stay where they are.
2. Seed 20261107. The hunter stands at the area's first landing
   (`Area::landings[0]`), looking along yaw 0, level.
3. Places four animals around one anchor, 12 cells out and 27° right of the
   line of fire, at fixed offsets. Set-up refuses a layout where any
   animal's edge is within 4° of the line of fire. Shots go straight ahead,
   so no animal can be hit.
4. Warm-up: 500 ticks (5 s).
5. Every weapon in `_RES.TXT` order: select, wait until ready (checkpoint
   `_ready`), fire exactly once (one tick of trigger), checkpoint mid fire
   animation (`_fire`), wait for it to finish (`_after`), put it away.
6. Binoculars, the map, the change-call icon (the original's call switch:
   press, switch, wait until it closes), the PC's weapon picker and call
   picker: each opened, checkpointed (`_open`), closed and checkpointed
   again (`_closed`). These are the original-engine script's checkpoint
   names, so every tour checkpoint pairs across the two engines (since
   scenario version 3; `standalone_map2_four_dinos` version 2).
7. Checks that the four animals are still there.

A game section may override `landing`, `yaw_deg` and `anchor_distance`
(an area whose first landing hides the animals, or larger animals).
Modder's Edition games are resolved for the scenario's area, by day, with
no menu slots picked, as the PC hunt does; their names and AI numbers
repeat, so their species are picked by character index (`index:N`).
Set-up refuses an animal with no model, or with a Modder's Edition
`blank.car` placeholder (the model such games give an animal on maps it
does not live on), since it would pass every check unseen.

Every wait has a timeout (600 ticks). A stage that times out fails and the
script goes on with the next stage. The whole run also has a tick ceiling.

### Per game

| Game | Status | Animals |
|---|---|---|
| Carnivores (C1) | **Unsupported**: the engine has no C1 loader (DEVELOPMENT.md §1 non-goal). `run` reports it and exits 3. | - |
| Carnivores 2 | **Supported** | T-Rex (AI 18), Allosaurus (13), Stegosaurus (12), Chasmosaurus (14). C2 has no Triceratops; Chasmosaurus stands in as its ceratopsian. 6 weapons. |
| Carnivores: Ice Age | **Supported** | Mammoth (17), Smilodon (16), Bear (18), Woolly rhinoceros (13): the four largest huntables, at 20 cells since they are up to twice the C2 animals' size. 6 weapons. |
| Carnivores: Dinosaur Hunter (Android 2.0.1), `c2-apk` | **Supported**, from a folder built with `c2-pc mobile-base` (below). Same four animals as Carnivores 2 (the rebuilt `_RES.TXT` keeps their AI numbers). 7 weapons (the phone adds the Revolver). The render pass draws the phone's HUD. |
| Carnivores: Ice Age (Android 2.0.1), `ice-age-apk` | **Supported**, likewise. Same four animals as Ice Age, at 20 cells. 7 weapons. |
| Fallen Kings (Beta 3.35, standalone) | **Planned**: Modder's Edition `_RES.TXT`, which the runner loads. Not yet baselined, so not part of public runs. | - |

### Test mode

Only a scenario run does any of this; nothing in normal play calls it.

- **Hold**: after every tick the hunter's place and view and the animals'
  places are restored, and the hunter's health is topped up. Animals still
  think, animate, hear the shots and react; they just stay put. Rendering
  and the sound logic run as normal. The render pass uses a silent audio
  output.
- **Fresh profile**: a new in-memory player save, not the player's own. The
  render pass uses default PC settings, not the saved ones. Its data folder is
  `data/` inside the run folder, empty at the start: it reads and writes nothing
  in the user's data folder and imports no hunter save from the game folder.
- Simulation time advances by fixed 10 ms ticks counted by the script. No
  wall-clock sleeps.

### APK-built bases

The Android games have no `HUNTDAT/` of their own. `c2-pc mobile-base`
rebuilds one from the APK, with `HUNTDAT/MOBILE/` holding the phone's HUD
files, and that folder is the `--game`:

```sh
./target/release/c2-pc mobile-base Carnivores_+Dinosaur+Hunter_2.0.1.apk --out <DIR>
./target/release/c2-regress run --scenario crates/c2-regress/scenarios/vanilla_map2_four_dinos.toml \
    --game-id c2-apk --game <DIR> --repeat 3 --baseline published
```

Build the folder somewhere outside the repository (it holds the game's
files). `HuntView` loads the phone HUD when `HUNTDAT/MOBILE` exists, so
these runs are the only ones that render the phone's compass and wind,
binocular mask, scope and painted map. Every `HUNTDAT/MOBILE` file is in
the run's content hashes.

The rebuild is deterministic: the same APK and the same `mobile-base`
code give byte-identical folders. Their hash lists are generated from it
(`pc-ver/crates/c2-regress/hash-lists/*-apk-2.0.1.toml`, with the APK's own
hash). `recipes/bases/*-apk.toml` stay APK-hash only, as the launcher
checks the APK, not the rebuilt files. When `mobile-base` output changes,
regenerate the lists (`c2-pc recipe base --base <DIR> --id ID --out FILE`,
keeping the header) and re-publish the APK baselines.

### Standalone games: `standalone_map2_four_dinos`

The same tour for Modder's Edition standalone games, in a file of its own
so that adding a game doesn't change the canonical scenario's text (and
invalidate its published baselines). Runs stay local; nothing from these
games is published. Genesis Redux (Beta 2.0) passes on our engine, headless
and rendered: four animals by character index (Tyrannosaurus, Carnotaurus,
Stegosaurus, Triceratops on area 2) and all 8 weapons. It also passes
under `--engine original`, with the game's own `v_soft.ren`: every weapon
fires, and binoculars, map and call switch open and close.

For Modder's Edition executables the driver:
- picks animals by menu slot: the hunt's command line is the stock one
  (`din` a bit per slot), and a character index is turned into its slot
  as our engine reads the game's `_RES.TXT`;
- pins `config.cfg` in the game copy to 800x600, exclusive fullscreen,
  the software renderer and no frame limit (the file's `resolution`
  overrides the profile's).

- ignores the game centring the cursor on (0,0): the fork does that once
  before its window has a size, then reads it back against its real
  centre, a one-off jump of half the screen that threw the view about
  25 degrees up at the start;
- waits for each weapon's own draw, fire and put-away animations (from
  its view model), never less than the stock games' waits: the fork's
  bow ignores a click while it is still being drawn.

The view still ends pointing up: each shot's recoil (`recoil` in the
weapon's entry) raises the view and nothing lowers it again, as a player
would with the mouse. Our engine applies the same recoil, but the tour
holds the hunter's view there, so the end pictures differ by design.

## Kill animations: `kill_animations`

File: `scenarios/kill_animations.toml` (version 1, `script = "kills"`).
Kills have broken before: a body frozen on one frame, a kill type naming
a clip the hunter model does not have, a synchronized body left behind by
its killer. This scenario plays each kill and checks it.

1. Loads the area by day, seed 20261108. The hunter stands at the first
   landing, pinned, looking along yaw 0.
2. Parks the animals 30 cells to the hunter's right, 6 cells apart,
   pinned (the first `[anchor] offsets`, one per animal).
3. Warm-up: 200 ticks (2 s).
4. For each animal, one stage `kill_NN_<name>`:
   - **Release**: the animal is set down 600 units ahead, facing the
     hunter, hunting him (as `c2-pc --die`), and is no longer pinned.
     The hunter's health is no longer topped up once he is dead.
   - **Kill**: waits up to 1500 ticks (a T-Rex finishes a sniff and roars
     before it charges). `killed_by`: the death names this animal.
   - Checkpoints `_start` (the tick of the kill), `_mid` (1 s later) and
     `_late` (3 s later). The state hash includes the body's and the
     killer's clip and frame time, so any change to either shows up in
     the hashes; the render pass takes a picture at each.
   - Checks over the 300 watched ticks:
     - `hunter_clip`: the body is a hunter model playing one of its own
       clips, with a length above zero.
     - `hunter_animates`, `killer_animates`: each one's (clip, frame time)
       changes on at least 20 ticks.
     - `body_with_killer`: the body falls within reach of the killer
       (3 x the killer's size x scale, at least 1024 units). After that,
       it may leave the spot where it fell only by staying with the
       killer (carried, or synchronized to the killer's clip). Killers
       that gore and run on (the Chasmosaurus AI, which Ice Age's Diatryma
       uses) leave the body where it fell, and that passes.
   - **Revive**: the body is removed, the death camera ends, the hunter
     gets full health, and the animal is calmed and pinned at its parking
     spot again. A kill that fails or times out is still revived, and the
     next stage runs.
5. Checks that every animal is still alive and in place.

| Game | Killers | Area |
|---|---|---|
| `c2` | T-Rex (scripted grab and carry), Allosaurus | AREA2 |
| `ice-age` | Woolly rhinoceros, Yeti, Diatryma | AREA4 |
| `c2-addons` | Diabloceratops (synchronized toss), Saurophaganax (its own hunter model) | AREA1 |
| `jphl` | JPHL Special Edition's own T-Rex (`t-rex.car`, not the Carnivores 2 one beside it) | AREA1 |
| `triassic-mee` | Gojirasaurus (Triassic, Modder's Edition) | AREA1 |
| `genesis-redux` | Tyrannosaurus, Carnotaurus (F), by character index. Our engine only (see [Limitations](#limitations)) | AREA2 |

`c2-addons` takes any pack that holds both add-ons, for example one built
from `recipes/c2-everything.toml`. The modded games pick their animals by
model file (`model:diablo.car`), since an add-on pack's character indices
change whenever its mod list changes. They have local baselines only:
add-on and standalone packs are never published.

```sh
./target/release/c2-regress run --scenario crates/c2-regress/scenarios/kill_animations.toml \
    --game-id c2-addons --game <PACK DIR> --repeat 3 [--baseline RUN_DIR]
```

Use it for any change to the AI's attacks, kill types, hunter-model
merging, the death camera, `.CAR` animation loading or the renderer's
character drawing. The functional comparison requires every kill to pass
(`functional.kills`). The state hashes and screenshots show *how* a kill
changed. `--inject freeze-body` holds the body on its first frame, and
every kill must then fail `hunter_animates`.

Results (2026-11-08, PC, Linux): all ten kills pass on all five games.
The original engines run the same scenario for `c2` and `ice-age`
([Kill animations in the original](#kill-animations-in-the-original)).
Three repeats are identical, and the render pass gives the same state
hashes as the headless run.

## Behaviours: `behaviours`

File: `scenarios/behaviours.toml` (version 1, `script = "behaviours"`).
How the hunter and the animals move, measured the same way in our engine
and in the original, so the two can be set side by side.

1. Loads the area by day, seed 20261109. The hunter stands at the first
   landing, looking along yaw 0.
2. Parks the animals 30 cells to the hunter's left, 6 cells apart, pinned.
3. Warm-up: 200 ticks (2 s).
4. `hunter_walk`, `hunter_run`: the hunter is no longer pinned (his view
   still is) and holds forward for 3 s, the second time in run mode. His
   ground speed over the last 1.5 s must be within 5% of the original's
   caps, 0.3 and 0.7 units/ms (`walk_speed`, `run_speed`: 300 and 700
   units/s). Then he is put back on the landing.
5. `run_NN_<name>`, for each animal: it is alarmed where it stands
   (`State = 2`, `AfraidTime` 20 s, as a shot or a heard hunter) and let
   go. Herbivores flee, predators charge. Watched for up to 10 s, or until
   it comes within 2048 units of the hunter (before a predator can reach
   him). `runs`: its fastest 1.5 s must average at least 400 units/s (a
   T-Rex first turns, looks and sniffs). Then it is calmed and pinned at
   its spot again.
6. `die_NN_<name>`, for each animal: its health goes to 0 from a
   standstill (the original's way into `Animate*Dead`), and it is watched
   for 4 s. `death_clip_plays`: its pose changes on at least 20 ticks;
   `death_pose_holds`: then holds for the last 0.5 s; `body_stays`: it
   ends within 256 units of where it was slain.
7. `animals_dead`: every animal is dead at the end. Each stage also checks
   `hunter_alive`.

Each stage records `functional.behaviours_detail`: the speed, the
animal's size (`scale`) and the speed per unit of size, the clips played,
how long the last pose held, and how far the subject got. An animal's
speeds are its species' times its size, and each engine draws its own
sizes, so `compare ORIGINAL_RUN OUR_RUN` compares animals' speeds per unit
of size (`behaviour_parity` in `comparison.json`: speeds more than 5%
apart, a different running or death clip, a body that slides more than 64
units further). Like kill parity, the differences do not fail the
comparison.

| Game | Animals | Area |
|---|---|---|
| `c2` | T-Rex, Allosaurus, Stegosaurus, Chasmosaurus | AREA2 |
| `ice-age` | Mammoth, Smilodon, Bear, Woolly rhinoceros | AREA4 |

Results (2026-11-09, PC, Linux, and the original under Wine 11): on `c2`
every stage passes in both engines, our three repeats and the original's
two are identical, and `behaviour_parity` lists no differences:

| Stage | Original | Ours |
|---|---|---|
| Hunter walk, run (units/s) | 300, 700 | 300, 700 |
| T-Rex, Allosaurus, Stegosaurus, Chasmosaurus run (units/s per unit of size) | 1625, 1201, 961, 1201 | 1626, 1200, 960, 1200 |
| Death clips (T-Rex, Allosaurus, Stegosaurus, Chasmosaurus) | 8, 5, 2, 5 | same |

The death poses hold 40-50 ms longer in ours: the original's first sample
is taken before the frame that starts the death clip, and its frames are
20 ms. On area 2's other side, 30 cells to the right, one spot stops a
Chasmosaurus from running in both engines; the scenario uses the left.

`ice-age` runs with the Ice Age rules play applies (since 2026-11-12; see
[Prepared games](#prepared-games)). Headless, its run clip (1) and death
clips (Mammoth 4, Smilodon 5, Bear 5, Woolly rhinoceros 5) match the
original's. Run speeds per unit of size, original against ours: Mammoth
1281 / 1073, Smilodon 1823 / 1867, Bear 1793 / 1792, Woolly rhinoceros
576 / 1536. The Mammoth's gap and the original's low Woolly rhinoceros
sample are not explained yet.

Not covered yet: eating and idling (random choices that differ between
engines), the spawn of a whole hunt, and the radar.

## Commands

Build both binaries (the render pass runs `c2-pc` from beside `c2-regress`;
rebuild both after changing either):

```sh
cd pc-ver
cargo build --release -p c2-pc -p c2-regress
```

```sh
# Games the scenario covers, and their status
./target/release/c2-regress list --scenario crates/c2-regress/scenarios/vanilla_map2_four_dinos.toml

# A game's characters as the runner loads them for an area: index (for
# index:N), AI number after Modder's Edition tuning, model, name
./target/release/c2-regress species --game <DIR> --area AREA1

# Run: headless (timed) N times, then the render pass once
./target/release/c2-regress run --scenario crates/c2-regress/scenarios/vanilla_map2_four_dinos.toml \
    --game-id c2 --game ../source/c2-original --repeat 3 [--label TEXT] [--size 960x540] \
    [--baseline RUN_DIR] [--thresholds FILE] [--same-state] [--no-render] [--inject FAULT]

# Compare a candidate with a baseline (writes comparison.json and diffs into the candidate)
./target/release/c2-regress compare BASELINE_DIR CANDIDATE_DIR [--thresholds FILE] [--same-state] [--fail-on-warn]

# Screenshot PDF: runs side by side per checkpoint, then metrics by run
./target/release/c2-regress pdf --out history.pdf RUN_DIR [RUN_DIR...]

# Rebuild report.html of a run
./target/release/c2-regress report RUN_DIR

# The commit a binary was built from and its hash, and the current checkout
./target/release/c2-regress build-info
```

`--game` is the folder that holds `HUNTDAT/`. No game path is built in.

Exit codes: 0 passed, 1 failed (functional, visual, or checkpoint state
with `--same-state`), 2 usage or set-up error (missing `_RES.TXT`,
unreadable scenario, an existing baseline without `--replace`), 3 the game
is unsupported or planned for the scenario, 4 performance warnings with
`--fail-on-warn`, 5 passed but the visual comparison did not run though it
could have (the baseline or the candidate was recorded with `--no-render`
or without `c2-pc`). A visual check that cannot run by design (a published
baseline, which has no screenshots, or the original engine against ours)
is noted and exits 0. `--no-render` with a `--baseline` other than
`published` warns at the start. `c2-regress compare` prints the JSON report
on stdout and the verdict on stderr.

### Deliberate faults

`--inject` proves the checks catch real problems: `drop-shot:N` (weapon N,
0-based, is never fired), `kill-animal:N` (animal N dies after warm-up),
`nudge-view:DEG` (the view turns, so screenshots differ), `freeze-body`
(kill script: the hunter's body is held on its first frame). The fault is
recorded in the manifest, and such a run is never used for performance
comparisons.

## Recordings

`regression-sim-recordings/<scenario>/<game>/<platform>/<UTC time>_<commit>[_<label>]/`:

| File | Contents |
|---|---|
| `manifest.json` | Scenario id, version and file hash; game and area; platform; the builds and checkout ([Build identity](#build-identity)); content hash and the hash of every game file read (`source_sha256`: the game folder's own file, where play generated the one read; see [Prepared games](#prepared-games)); seed; settings; hardware; renderer (adapter, backend, resolution). |
| `metrics.json` | Result; functional counts; UI screens; simulation tick and per-section timings; render frame statistics; memory; determinism across repeats; `state_hash_version` and the checkpoint state hashes. |
| `events.jsonl` | One line per stage start/end, action, check and checkpoint, by tick, from the headless run and the render pass (`source`). |
| `tick_times.csv` | Headless: each tick's sections (`prof::SECTIONS`) and total, ms. |
| `frame_times.csv` | Render pass: each frame's update, render (including the GPU wait) and total, ms. |
| `engine.log` | The engine's log during the run, set-up errors and panics, the render pass's log. |
| `screenshots/` | `<checkpoint>.png` from the render pass. |
| `comparison.json`, `comparison/` | Against a baseline, with difference images. |
| `report.html` | All of the above, readable in a browser. |
| `render.json`, `render.log` | The render pass's own results, folded into the files above. |

### Build identity

`c2-regress` and `c2-pc` are stamped with their commit when built, so a record
names the code that ran even after the checkout has moved on.

| Field in `manifest.json` | Meaning |
|---|---|
| `build` | The `c2-regress` binary: version, `commit` and `dirty` (uncommitted or untracked files) as built, profile, `binary_sha256`. The run folder's name carries this commit. |
| `render_build` | The same for the `c2-pc` binary that rendered. `null` without a render pass, or when `c2-pc` is too old to say. A build from other source than `c2-regress` prints a warning. |
| `checkout` | The git checkout the run was started in: commit and dirty flag. It says nothing about the binaries. |
| `original.hook_build` | Original-engine runs: the hashes of `c2hook.dll` and `c2launch.exe`, and the source `build.sh` built them from while its record still matches the hook. |

Records made before 2026-11-28 have only `build`, with the commit of the
checkout at run time.

No video is recorded (`recording.mp4`): the renderer has no encoder, and
adding one would add a heavy dependency.

### Metrics

Times are milliseconds. Percentiles are nearest-rank. "1% low FPS" is the
rate of the slowest 1% of frames (1000 / their mean time). A value that is
not measured is written as `{"unavailable": "why"}`, never as zero:

- **GPU memory and GPU time**: wgpu exposes neither without timestamp
  queries. The render frame time includes waiting for the GPU.
- **Process memory** (resident, peak): Linux only (`/proc/self/status`).
  The headless runner and the render pass are separate processes, measured
  separately.
- **AI update**: the `dinos` section of `Hunt::tick`'s profiler.
- **Render frames**: one scripted tick and one offscreen frame each, with
  no presentation or vsync. They compare builds; they are not the frame
  rate a player sees.

### Determinism

Each checkpoint records a hash of the hunt (tick, hunter, weapon, every
animal, shots, ship, effects, the random stream; `state_hash` in
`c2-core/src/scenario/setup.rs` lists the fields). `--repeat N` runs the headless hunt N
times; `metrics.json` `determinism.identical` says whether every repeat
reached every checkpoint at the same tick with the same hash; repeats that
disagree fail the run (exit code 1). One run reports determinism as
unavailable and does not fail on it. The render
pass runs the same script through `HuntView`; `metrics.json` `render_state`
compares its checkpoints with the headless run's by name, and a checkpoint
reached at another tick or with another hash, or missing from the render
pass, fails the run. Checkpoints only the render pass reaches (the weapon
and call pickers, which headless can't open) are listed under
`render_only` and not compared; `end` is then skipped too, since the render
pass ends later.

## Published vanilla baselines

`pc-ver/crates/c2-regress/baselines/` holds the scenario's results on the
vanilla Carnivores 2 and Ice Age data, verified file by file against
`recipes/bases/c2-vanilla.toml` and `recipes/bases/ice-age.toml`, and on
the two APK-built bases, verified against
`pc-ver/crates/c2-regress/hash-lists/`. These are
the public reference for pull requests: `run ... --baseline published`.
Only scores are published (manifest, metrics, events), with machine
details removed. Their performance figures are reference only (one
machine, not identified). See the README there.

`c2-regress publish RUN_DIR --hash-list LIST.toml [--to DIR]` makes one. The
list must be a file of this repository; the manifest names it by its path
from the repository root. It refuses failed runs, runs with `--inject`, runs
without agreeing repeats (`--repeat` of 2 or more, `determinism.identical`
true), runs of another text of the scenario than the one in
`crates/c2-regress/scenarios/`, and runs that read any file not matching the list (a generated rules file is checked by the game's own file it was generated from).
It does not overwrite a baseline already in the folder unless given
`--replace`; either way it lists what changes against it (scenario, game
content, build, results, determinism, checkpoint state). A test in the `pc` CI job checks the
published baselines (current scenario version, hash lists, no machine
details) without game files.

## Comparing with a baseline

- **Functional** (fails): different scenario/game/version, a different
  scenario file text (its SHA-256: edited without a version bump), failed run, a
  different map, animals missing at the end, a weapon not fired exactly
  once (none, for the kill script: `functional.weapons_to_fire`), a kill
  that did not pass (`functional.kills`), timeouts, panics, set-up errors,
  a screen that passed in the baseline and no longer does.
- **Visual** (fails): each baseline screenshot against the candidate's
  (`visual.ran` false and `visual.not_run` say why when none were compared). A
  pixel differs when a channel is more than `tolerance` (24) apart; a
  checkpoint fails when more than `max_differing_ratio` (1%) of its
  unmasked pixels differ. Masks are rectangles in fractions of the picture,
  per checkpoint or `*`. Difference images: red = differs, dimmed =
  same, blue = masked. Different GPUs and drivers rasterise differently,
  so keep baselines per renderer.
- **Performance** (warns): only between runs with the same platform, mode,
  OS, CPU, logical CPUs, GPU adapter, resolution, build profile, scenario
  version, game content and timing settings; otherwise it is skipped with
  the reason. Provisional limits: median frame time +10%, p95 frame time
  +15%, peak memory +15% (the headless tick times use the median and p95
  limits too). Use `--repeat` of 3 or more for both runs.

### Making and approving a baseline

Nothing is ever approved automatically, and no run writes to a baseline.

1. Run the scenario on the commit to approve, on the machine and settings
   the baseline is for:
   `c2-regress run ... --repeat 5 --label baseline`.
2. Check the run by eye: `report.html`, every screenshot, `PASSED`, and
   `determinism.identical: true`.
3. Keep the folder where your candidates can find it (for example
   `regression-sim-recordings/baselines/<scenario>/<game>/<platform>/`),
   and record why it was approved (commit, date, what was checked) in a
   note beside it.
4. Later runs: `c2-regress run ... --baseline <that folder>`, or
   `c2-regress compare`.
5. To replace a baseline, repeat 1–3 into a new folder. A changed scenario
   file needs a new `version` and new baselines.

## CI

The existing `pc` job's `cargo test --workspace` runs the scenario unit
tests (synthetic area and animals, no game data): parsing, the script,
determinism, injected faults, refused set-ups, metrics, image comparison,
the PDF writer and the CLI's exit codes. Full runs need the game files and
a GPU, so they run locally (or on a self-hosted runner with the files):
`C2_ORIGINAL_DIR=<folder with HUNTDAT> cargo test -p c2-regress` adds a
headless run of the canonical scenario on Carnivores 2.

## Platforms

| Platform | State |
|---|---|
| PC, Linux: Carnivores 2 | **Implemented and run**: headless and render pass, comparison, reports. |
| PC, Linux: Ice Age | **Implemented and run**: area 4 (since scenario version 2). All four animals are in view in the screenshots. |
| PC, Linux: Dinosaur Hunter and Ice Age APKs (phone HUD) | **Implemented and run**: both pass, 7 weapons, 33 screenshots, headless x5 identical. |
| PC, Windows | Should build as on Linux; not run. Process memory is unavailable there. |
| PC: Fallen Kings | **Planned** (no reference baseline yet). |
| Original engines (Wine): Carnivores 2, Ice Age | **Implemented and run**: `--engine original`; see [Original engines](#original-engines). |
| 3DS (Azahar) | **Planned**; automation shown to work ([Automation feasibility](#automation-feasibility-rt-1)). `c2_core::scenario` runs in the app with the PC's state hashes. `c2-cook --check` already plays cooked packs headless on the PC. |
| Wii U (Cemu) | **Planned**; automation shown to work with limits ([Automation feasibility](#automation-feasibility-rt-1)). Same core module. |
| Android | **Planned.** The app hosts `c2-pc`, so `c2-pc regress` is the likely route; storage paths and adb collection not yet worked out. |

Emulator timings would describe the emulator on the host, not the console.
They must never be compared with hardware runs or read as console
performance.

## Automation feasibility (RT-1)

What can run unattended, measured on a Linux test host on 2026-11-28 with
Wine 11.22, gamescope 3.17, Azahar 2126.2 and Cemu 2.6. The probes were
throwaway scripts and patched copies of the console apps, kept out of the
repository. `c2test` now implements the headless session for the original
engine; **the emulator parts are not implemented yet.** Every run started from
an empty profile. Emulator results say nothing about hardware
behaviour, performance or memory fit.

| Adapter | Verdict | Needs | Not covered |
|---|---|---|---|
| PC (`c2-regress`, offscreen) | **Go** | A private data folder | Repeat screenshots are not byte-identical |
| Original engine under Wine | **Go** | Headless session, add-on installers off, text smoothing pinned | Genesis kills (no hook support) |
| 3DS in Azahar | **Go**, with app changes | Completion marker, fixed seed, one step per frame | Old 3DS memory limit, audio |
| Wii U in Cemu | **Limited go**, with app changes | Interpreter mode (or accept a recompiler fault), CPU-copy capture, in-app exit marker | Menu input, audio, any hardware behaviour |
| 3DS and Wii U hardware | Not tested | A person at the console | Everything above on hardware |

### Isolated headless session

Used by the Wine, Azahar and Cemu runs. No window opened, no host input was
sent and the host screen was never read.

```sh
RUN=/path/to/a/new/run/folder          # gitignored
mkdir -p "$RUN/home"
RT=$(mktemp -d "$XDG_RUNTIME_DIR/c2-XXXXXX")
env -u DISPLAY -u WAYLAND_DISPLAY -u XAUTHORITY -u DBUS_SESSION_BUS_ADDRESS \
    HOME="$RUN/home" XDG_CONFIG_HOME="$RUN/home/.config" \
    XDG_DATA_HOME="$RUN/home/.local/share" XDG_CACHE_HOME="$RUN/home/.cache" \
    XDG_RUNTIME_DIR="$RT" C2_RUN_ID="$(basename "$RT")" \
    timeout -k 10 600 gamescope --backend headless -W 800 -H 600 -- \
    sh -c '"$@"; echo $? > "$0/status"' "$RUN" unshare -cn COMMAND...
```

- The child gets gamescope's own X display and no Wayland display. A private
  runtime folder also hides the host's Wayland, audio and input sockets. Keep
  it short: Unix socket paths are limited to about 107 bytes.
- `unshare -cn` gives the program an empty network namespace, without
  privileges. Both emulators then showed only a loopback interface.
- **gamescope's exit status is unusable**: it ended with 134 or 139 (its own
  teardown) after successful children, and 124 at the time limit. Record the
  child's status inside the session.
- At the time limit no process was left, including one started with `setsid`.
  To check, look for the run's variable in `/proc/*/environ` (verified to find
  every process of a live session).
- Third-party implicit Vulkan layers load into the session; disable the ones
  that interfere with their own disable variables.

### Original engine under Wine: go

Run `c2-regress run --engine original ...` as `COMMAND`, with:

- `WINEDLLOVERRIDES="winemenubuilder.exe=d;mscoree,mshtml=d"`. With a private
  home the first boot of a prefix hung (the cached .NET runtime installer is
  hidden from it) until `mscoree` and `mshtml` were disabled. With the menu
  builder enabled, first boot writes `.desktop` files and MIME entries into the
  home folder; disabled, it writes none.
- The desktop's X text settings, merged before the run with
  `xrdb -nocpp -merge FILE` (`Xft.antialias: 1`, `Xft.dpi: 96`,
  `Xft.hinting: 1`, `Xft.hintstyle: hintslight`, `Xft.rgba: rgb`). Without
  them GDI text is unsmoothed: Genesis Redux differed in 3 of 32 checkpoints,
  525 to 627 pixels of its top-left text. Wine's `FontSmoothing` registry
  values did not change this.
- `xrdb` runs before `unshare`; `-nocpp` is needed for paths with spaces.

Compared byte for byte with captures made earlier on a desktop session (same
scenario, game files, executable, Wine version and command line):

| Run | Checkpoints identical | Repeats |
|---|---|---|
| Carnivores 2 tour | 26 of 26, also with networking cut off | identical |
| Ice Age tour | 26 of 26 | identical |
| Carnivores 2 kills | 7 of 7 | identical |
| Genesis Redux tour, text settings pinned | 32 of 32 | identical |

The session's sound server was out of reach and the captures did not change.
Nothing was written to the host's menus, Wine prefix or app data. A run stopped
at the time limit leaves its script and screenshots but **no `manifest.json` or
`metrics.json`**: an orchestrator must record the partial run itself. The
non-identical Genesis repeats recorded on 2026-11-12 did not recur.

Through `c2test` later that day (headless, 5 repeats each), every original-engine
scenario of Carnivores 2, Ice Age and Genesis Redux repeated identically and all
125 checkpoints matched the desktop audit byte for byte, as did the 60 native and
Rust texture pictures of Carnivores 2. Our engine's 545 pictures of two runs were
identical, the published baselines passed, and each injected fault failed.

### PC renderer: go

`c2-regress run` (headless pass and render pass) works with no X or Wayland
display and no network, without gamescope. Audio falls back to none. Two runs
gave identical state hashes, but 28 of 30 screenshots differed from each other
by at most 4 levels per channel (up to 4% of pixels), inside the default
tolerance. The cause was the render pass animating by the wall clock; it now
uses the run's clock and repeats are identical (DECISIONS.md). (At that time `c2-pc regress` also
imported the game folder's hunter saves into an empty user data folder; it now
keeps its data in the run folder.)

### 3DS in Azahar: go, with app changes

- Extract the AppImage (`--appimage-extract`) and start
  `squashfs-root/usr/bin/azahar APP.3dsx`: an AppImage cannot mount itself
  inside the network namespace, and its `AppRun` hook fails on a path with
  spaces.
- Seed `$XDG_CONFIG_HOME/azahar-emu/qt-config.ini`, writing each key with
  `key\default=false`: `[Renderer] graphics_api=2` (Vulkan),
  `resolution_factor=1`, `use_vsync=false`, `use_disk_shader_cache=false`,
  `async_shader_compilation=false`, `async_presentation=false`;
  `[System] init_clock=1`, `is_new_3ds`; `[Audio] output_type=1`,
  `input_type=1`; `[Debugging] enable_rpc_server=false`;
  `[Miscellaneous] check_for_update_on_start=false`; `[UI] firstStart=false`,
  `confirmClose=false`, `enable_discord_presence=false`,
  `calloutFlags=4294967295`.
- The app must be built with `--features autotest` to read a script.
- Virtual SD: `$XDG_DATA_HOME/azahar-emu/sdmc/3ds/c2rs/` with the pack and
  `autotest.txt`, and any file at `sdmc/3ds/dspfirm.cdc`. Screenshots appear
  under `shots/` there; the log under `$XDG_DATA_HOME/azahar-emu/log/`.
- Vulkan and OpenGL both ran. OpenGL differed from Vulkan in 5 of 20 pictures
  by 1 or 2 pixels, so the renderer belongs in a baseline key. Switching to
  New 3DS with the same pack changed no picture or hash.
- **Completion needs the app.** When the app exits, the emulator stays open and
  its log does not say so. It ignored `SIGTERM` in every run: after the app's
  own marker file, `SIGKILL` (status 137).
- The log records host hardware and OS details: sanitize before keeping or
  publishing it.
- Neither the earlier OpenGL dialog nor the hang when started from a
  non-interactive shell occurred.

**Repeatability.** With a probe app that used a fixed seed and one 20 ms step
per frame while a script is loaded, two fresh profiles gave 20 identical
pictures and 41 identical state hashes through the menus and a hunt. The
unchanged app gave identical menu pictures and different hunt pictures (10 of
20): the emulator alone does not make a hunt repeatable.

### Wii U in Cemu: limited go

- Extract the AppImage and start `usr/bin/Cemu -g APP.rpx`, after sourcing
  `apprun-hooks/linuxdeploy-plugin-gtk.sh` with `APPDIR` set.
- Seed `$XDG_CONFIG_HOME/Cemu/settings.xml`: `check_update`,
  `use_discord_presence`, `vk_warning`, `gp_download`, `play_boot_sound` and
  `fullscreen` false; `Graphic/api` 1, `VSync` 0, `AsyncCompile` false; volumes
  0; `logflag` `2305843009750697988` (a value with Coreinit logging on).
  Without a settings file, and also with a missing RPX, Cemu stays up with no
  `log.txt` at all: check paths before launch and treat a missing log as a
  failed start. With `logflag` 0 no `OSReport` line reaches the log.
- Cooked install: `c2-cook --game DIR --target wiiu --out
  $XDG_DATA_HOME/Cemu/sdcard/wiiu/apps/carnivores-probe`.
- **Exit and failure behaviour.** `SYSLaunchMenu` and `OSFatal` are
  unsupported calls: the first leaves the emulator running, and `OSFatal`
  **returns**, so a Rust panic ends in the app's endless loop, not in an exit.
  Detect completion and panics from log lines with a heartbeat time limit. A
  guest memory fault ends Cemu with status 1 and a `PPC stack trace` in
  `log.txt`. `SIGTERM` ends it cleanly (status 0). SD files the app has not
  closed were empty after termination.
- With no controller configured, `VPADRead` returned one sample, no error and
  no buttons. A script protocol inside the app needs no controller.
- **Recompiler fault.** Running the shared scenario inside the app, 41 of 93
  `Director` records came out with their `name` string at address 1 under the
  recompiler, in every run, and freeing them crashed the app. The same binary
  under `--force-interpreter` produced none. Simulation results were the same
  in both modes. This points at Cemu 2.6's recompiler, not the compiler; it is
  not isolated to an instruction. The `c2-formats` `opt-level = 1` workaround
  (DECISIONS.md, 2026-10-30) was not retested this way. Whether shipped code
  paths are affected is unknown. An adapter should record the CPU mode and
  default to the interpreter.
- **CEMU-01** (hunt freeze after loading) did not reproduce: three 45-second
  launches of the unchanged auto-hunt build each reached the hunt and recorded
  about 2,000 profiled frames. The auto-hunt build skips the setup pages, which were not
  driven.

**Frame capture.** `GX2CopySurface` of the TV and GamePad colour buffers to a
`LINEAR_ALIGNED` surface left the guest memory untouched in Cemu, also 20
frames later. The same copy to a `LINEAR_SPECIAL` surface returned the picture
(Cemu 2.6's source forces a readback for a 2D-tiled source copied to that
destination). Sequence: `GX2DrawDone`, `DCInvalidateRange` on the source,
`GX2CopySurface`, `GX2DrawDone`, then write the file. TV 1920x1080 (pitch
1920), GamePad 854x480 (pitch 854), RGBA8. Neither method is verified on
hardware.

**Repeatability.** With a fixed seed and one 16 ms step per frame, three runs
(two recompiler, one interpreter) gave identical state hashes and identical
GamePad pictures. TV pictures were identical outside the on-screen timing
panel, which a script run must hide or mask. The shader cache was empty in
every run.

### Simulation across platforms

The canonical Carnivores 2 tour (10 ms ticks, seed 20261107) was run through
`c2_core::scenario` on the PC (standard maths and the portable `libm` build;
raw game folder, 3DS pack and Wii U install), in the 3DS app under Azahar and
in the Wii U app under Cemu. All gave the same 63-line log: 26 checkpoint
state hashes and animal positions every 50 ticks. So state hashes are
comparable across these builds **for this scenario**, which pins its animals
and exercises a limited part of the simulation. Hardware is untested, and
equality is a thing to check per scenario, not to assume. This does not make
hunts in the three frontends comparable: their step lengths, set-up and seeds
differ.

## Original engines

The same scenario in the original Carnivores 2 and Ice Age, under Wine:

```sh
pc-ver/crates/c2-regress/original/build.sh        # c2launch.exe, c2hook.dll (clang, lld-link, Wine headers)
./target/release/c2-regress run --engine original --scenario crates/c2-regress/scenarios/vanilla_map2_four_dinos.toml \
    --game-id c2 --game ../source/c2-original --repeat 3 [--hook-dir DIR] [--baseline RUN_DIR]
```

How it works (`pc-ver/crates/c2-regress/original/`, `src/original/`):

- The original's menu (`carn2.exe`, `IceAge.exe`) runs the hunt as a
  second program, the renderer's `.ren` (`v_soft.ren`: software), with
  `prj=huntdat\areas\area2 reg=0 din=284 wep=63 dtm=1`: area, profile,
  a bit per menu animal slot (AI - 10), a bit per weapon, time of day. The
  runner starts `v_soft.ren` that way directly, with a fresh profile in
  the original's save format (`trophy00.sav`: 5000 points, 800x600).
- `c2launch.exe` starts it suspended and loads `c2hook.dll`, which
  re-points the game's own imports in memory (nothing on disk changes):
  - `timeGetTime`: a virtual clock, a fixed start (the game seeds `rand()`
    from it, `Game.cpp: srand(timeGetTime())`, and picks the landing from
    it) and 20 ms per frame. Frames are counted on `PeekMessageA`.
  - Keyboard and mouse (`GetKeyboardState`, `GetAsyncKeyState`,
    `GetKeyState`, `GetCursorPos`, `SetCursorPos`, and posted window
    messages): a script of key presses by frame (`script.c`). The real
    devices are never read. A key polled over and over within one frame
    is let go (the original waits for a click's release in such a loop).
  - `MessageBoxA`: the text is logged and the run ends (no hang).
  - `HeapCreate`: the game asks for a fixed-size 64 MB heap, which Ice
    Age's data does not fit under Wine ("Heap allocation error!" with or
    without the hook); it is made growable. Memory only, no game logic.
  - `CreateProcessA`: if the menu is driven instead, the hunt it starts is
    hooked too (that is how the command line above was found).
  - `BitBlt`: the software renderer presents each frame with one blit
    from its own DIB (`RenderSoft.cpp`). The hook keeps a copy of the last
    presented frame, and screenshots are taken from it, not from the
    screen. Screen captures came out black when the monitor slept or the
    session was locked. The screen is still read before the first frame.
- A copy of the game folder (without wrapper DLLs, logs and saves) and a
  Wine prefix with an 800x600 virtual desktop are kept in
  `regression-sim-recordings/_original/<game>/`, or the folder `--work`
  names, and reused. `tools/texture-review-original.py` can use the same
  folder; it restores the install's saves in the copy first. A run whose screenshots
  are not 800x600 fails: the game did not run in the virtual desktop.
  The prefix starts no menu builder (it writes into the home folder) and no
  .NET or Gecko installer (`WINEDLLOVERRIDES`; your own value is added after).
- The stages are ours, as key presses with the original's default keys,
  with screenshots at the same checkpoint names. The tour does not read
  the original's memory, so its checks use the pictures: a weapon fired when its ammo
  display (top left) changed between its "ready" and "after" frames, and a
  screen opened when the frame with it open differs from the frame after
  closing it. The fire key is held two frames (40 ms), shorter than any
  fire animation, so each weapon fires once.
- Determinism: `--repeat N` compares every screenshot byte for byte.

Results (Wine 11): both originals pass every stage. All six weapons fire,
and binoculars, map and call switch open and close. Three repeats give
identical screenshots. The original has no picker screens (unsupported).

Comparing with our engine (`compare ORIGINAL_RUN OUR_RUN`, or both in
`pdf`): functional results are compared; pictures differ by design
(different renderers, and the original places its own animals), so the
visual check is skipped and the PDF shows them side by side; performance
is not comparable (virtual clock). Not yet published: the original-engine
dataset waits for approval.

### Kill animations in the original

`kill_animations.toml` also runs with `--engine original`, for the stock
games (`c2`, `ice-age`; killers by AI number). A kill can't be told
from pictures alone, and the original places its hunt animals 40 or
more cells away, so here the hook reads and writes a few of the game's
globals (`original/kill.c`):

- **Finding them.** `c2-regress` finds them in the copied `v_soft.ren`'s
  own code (`src/original/addrs.rs`), without hard-coded addresses.
  `MyHealth` is the variable most often set to `MAX_HEALTH` (128000).
  `AddDeadBody` starts by reading it. In that function the scan finds
  `ChCount`, `CameraAlpha`, `&Characters[0]` and the three `PlayerX/Y/Z`
  globals (the stores of the body's position), and it checks what it
  found. Both shipped renderers match `Hunt.h`'s `TCharacter` (156
  bytes). The addresses go to the hook as `addr` lines, and it checks
  each one against the executable's image before using it.
- **One hunt per killer**, with only that animal picked in the menu
  (`din`). After the warm-up, `release AI 600` sets the first living
  animal of that AI 600 units ahead of the hunter and sets it hunting
  (`State` 1, `AfraidTime` 20000, its target on the hunter), as our
  engine's kill script does.
- **The death** is `MyHealth` reaching 0. From then on, the hook logs the
  body (`Characters[ChCount-1]`) and the killer every frame: clip, frame
  time, position and scale. Script lines with a `D+N` frame run N frames
  after the death: the `_start`, `_mid` and `_late` screenshots (1 s and
  3 s, in 20 ms frames), then `exit`. An absolute `exit` ends a hunt in
  which nobody kills.
- **Checks** are our engine's (`KillWatch`) on the logged poses. The
  movement counts are in frames, so `min_moving_ticks` is halved.
  `--repeat` compares the screenshots and the logged poses.

### Behaviours in the original

`behaviours.toml` also runs with `--engine original`, for the stock games:
one hunt with every scenario animal picked in the menu. The hook
(`original/behave.c`) adds:

- `place X Y Z YAW`: the hunter on our engine's landing. The yaw goes to
  `PlayerAlpha`, which `c2-regress` takes to be the global just below the
  hunter's position (`PlayerX/Y/Z` lie 4 bytes apart, downwards, in both
  shipped renderers); the hook writes it only while it holds the same
  value as `CameraAlpha`, and logs whether it did.
- `alarm AI X Z`, `slay AI X Z`: the first living animal of that AI, set
  down on our engine's spot for that animal, then alarmed or slain as
  ours. A calmed one goes back to its spot.
- `track hunter`, `untrack`: the watched subject (hunter or animal) is
  logged every frame: clip, frame time, position and size. A runner that
  comes within 2048 units of the hunter is calmed there, as ours ends its
  watch.
- `pacify`: every other animal is calmed each frame (`State` 0, which no
  AI kills from). The original places many roaming animals of each picked
  AI, and without this one of them found and killed the hunter mid-run
  (the original then ends the hunt 12 s later); ours has only the four,
  pinned 30 cells away.

The checks and the summaries are our engine's (`Subject::verdicts`), on
the logged samples (20 ms frames). `--repeat` compares the screenshots
and the logs.

Each run records `functional.kills_detail`: per kill, the time from
release to kill, the body's and the killer's clips, and whether the body
lies on the killer. Ours records the same. `compare ORIGINAL_RUN OUR_RUN`
lists their differences under `kill_parity` in `comparison.json`. They
don't fail the comparison, because each kill's own checks already do
that.

Results (2026-11-08, Wine 11, `--repeat 2`, identical repeats): all
five kills pass in both originals.

| Kill | Original: body clip, killer clip, body | Ours |
|---|---|---|
| C2 T-Rex | 3, 9, carried; 7.9 s to kill | same; 8.0 s |
| C2 Allosaurus | 0, 6, 179 units from the killer | same, 182 |
| Ice Age Woolly rhinoceros | 6, 7, on the killer | same (2026-11-12) |
| Ice Age Yeti | 12, 7, on the killer | same (2026-11-12) |
| Ice Age Diatryma | 7, 8, on the killer; stays | same clips, on the killer (2026-11-12) |

Ice Age's `AddDeadBody` differs from Carnivores 2's. The body takes the
killer's position, heading and scale, and the hunter clip `AI - 7`. The
killer then plays a kill clip of its own. The 2026-11-08 column for ours
(Carnivores 2's generic kill: 0, 6, 150 units away) came from loading the
folder without Ice Age's rules; with them, as in play, the kills match
(headless, `--no-render`). Whether the Diatryma stays afterwards has not
been compared. See `docs/DECISIONS.md` (2026-11-12).

## Prepared games

`c2-regress run` and `species` read a game as play does. When play would
generate rules for the folder (`c2_mods::vanilla`: Carnivores: Ice Age's
AIs, an older Modder's Edition's rules, Triassic's compatibility rules,
default spawn tables), the run uses a temporary folder holding those rules
with the game's other files linked, for the headless pass and the render
pass, and removes it afterwards. The game folder is never written to. A
folder that needs none (Carnivores 2, a built pack) is used as it is.
`--engine original` always runs the folder as it is.

A game whose rules are rewritten onto other AI numbers keeps its own in
`sourceAi`; `ai:N` in a scenario names an animal by its own game's number,
as the original's menu does.

## Limitations

- C1 is unsupported (no loader). Fallen Kings is not yet baselined.
- Ice Age baselines recorded before 2026-11-12 ran Carnivores 2's AIs
  (the folder was loaded without Ice Age's rules) and are superseded; the
  published ones were recorded again with scenario version 3. Clip numbers
  in older baselines of Modder's Edition games are the dialect's phases,
  not the model's clips, and need recording again.
- Genesis Redux kills run in our engine only. Its hunt executable is a
  current Modder's Engine build: the kill hook's `AddDeadBody` scan finds
  no match in it and its `TCharacter` is not the stock 156-byte layout, so
  `--engine original` stops with an error for that game.
- The kill scenario has no published baselines yet. Under the original it
  runs the stock games only (the original's menu picks animals by AI
  number; add-on and Modder's Edition packs need their own executables).
  Killers are set down beside the hunter, so how an animal finds and
  stalks him is not covered.
- Screenshots and frame times come from the PC renderer only.
- The change-gun and change-call pickers exist only in the PC frontend:
  the headless run reports them as unsupported, and the render pass checks
  them.
- Pinned animals still run their AI. Frightened ones run on the spot,
  which is fine for checks and pictures but does not show natural motion.
- Render frame time includes the GPU wait but not presentation. GPU memory
  and GPU time are not measured.
- A render pass from a `c2-pc` older than `c2-regress` can disagree with it
  (for example, an older scenario parser). Build both together.

## Bounded fleeing

Automated, no game data (`cargo test -p c2-core --lib flee`,
`-p c2-formats flee`, `-p c2-mods flee`, `-p c2-launcher flee`,
`-p c2-pc bounded_flee`):

- **Target choice** (`dino/flee_tests.rs`): at every edge and corner of the
  playable square, fleeing outward never aims off it; a wall of `NO_WAY`
  cells is slid along; a spawn group's prohibited area is avoided; the pick is
  deterministic; with the setting off the target is the original's 2048 units
  straight away.
- **Timers**: ten repeated noises arm fear once and lengthen nothing, and the
  lockout expires; a flight ends at its duration or distance cap, and a hunter
  closing in extends it by exactly the chase extension, then it ends.
- **Lockout** (`dino/flee_tests.rs`, `game/tests/wildlife.rs`): after a flight,
  sight holds an animal for 25 s standing still, 15 s walking at it, 45 s
  walking away, and not at all while the hunter runs at it; the 3DS's hard
  lockout holds 15 s whatever he does; an animal that never fled is not held.
- **Sweep**: each fleeing AI family, re-frightened every second for a minute
  at an edge and a corner, stays inside the walkable square while fleeing.
- **Other AIs**: a retreating stock carnivore, and the dialect's ambient
  animal, wary flyer, land brachiosaur and shy fish
  (`dino/huntable/tests/bounded.rs`), aim off the map with the setting off
  and never past the margin with it on; a fish's and a wader's flight stays
  in water, a flyer's ignores the ground.
- **Vanilla table**: the launcher's "what the original does" numbers match
  the AI constants.
- **Parse/round trip**: `_FLEE.TXT`, the recipe's `[settings.flee]`, the
  launcher's per-animal edits and the `bounded_flee` option.
- The setting is `None` unless a player turns it on, so every existing
  baseline and the parity suites are unaffected; the unchanged `c2-core`
  suite passes.

### Bounded flight scenario: `flee_bounds`

File: `scenarios/flee_bounds.toml` (version 1, `script = "behaviours"` with
`[behaviours.flee]`). Needs game data: a pack built on JPHL Special
Edition (`--game-id jphl-pack`). Local runs only; packs are never published.

1. The hunter stands at cell (948, 812) of area 1 looking east; four
   animals wait 18 cells ahead, 14 short of the walkable square's edge.
2. The behaviour script's stages, with `flee_NN_<name>` between the runs
   and the deaths: bounded fleeing is turned on with the default limits
   (24 cells, 20 s), the animal is alarmed as in its run stage, and its
   first flight is watched until it ends, 25 s at most.
3. `clear_of_edge`: the flight ends at least two cells inside the walkable
   square. `flight_ends`: it ends before the watch runs out.
   `flight_bounded`: the animal gets at most 26 cells from where it stood.

A flight is over when the animal's flight record closes, not when it calms:
an animal that still notices the hunter is alarmed again at once and starts
another flight, which is not judged. The original engine skips these stages.

```sh
./target/release/c2-regress run --scenario crates/c2-regress/scenarios/flee_bounds.toml \
    --game-id jphl-pack --game <PACK DIR> --repeat 2 --no-render
```

Result (2026-11-16, headless, a JPHL pack with add-ons and Carnivores 2 as
a standalone): every stage passes and two repeats are identical.
Parasaurolophus, Stegosaurus, Ankylosaurus and Gallimimus end their
flights 11, 9, 3 and 11 cells from where they stood, clear of the edge.

## Hardcore hunt

Synthetic unit tests only so far (no scenario): see "Regression tests" in
[HARDCORE-HUNT.md](HARDCORE-HUNT.md). A hunt without the ruleset must keep its
state hashes: the ruleset draws from the hunt's random stream only when it is
on.

## Awareness

Synthetic unit tests, no game data: `cargo test -p c2-formats behavior`
(`_BEHAVIOR.TXT` round trip, inheritance, clamping), `-p c2-mods behavior`
and `-p c2-mods awareness` (the recipe section, validation, Play Vanilla),
`-p c2-core --lib awareness` (`game/tests/awareness.rs`):

- With the setting off no awareness state is kept and an alarm is the
  original's. The unchanged `c2-core` suite passes, and
  `vanilla_map2_four_dinos` on Carnivores 2 keeps the published baseline's
  simulation state (`--same-state`).
- A half-noticed hunter makes a herbivore suspicious, then investigating
  after its delay, aimed 12 cells short of him; suspicion lapses when he is
  no longer noticed; a look ends by its timer.
- A raptor that loses the hunter aims at where it last sensed him, then
  searches on rings 3 to 10 cells round it, and calms when its search time
  is up and not before; sensing him again resumes the chase; a heard shot
  moves the place.
- Crouching keeps a calm animal from being alarmed at a distance where
  standing alarms it, and changes nothing once it pursues or searches.
- In a ticking hunt the lost raptor's target is that place, and two runs
  end in the same position.

No scenario yet: the headless runner does not load `_BEHAVIOR.TXT`.

## World zones

Synthetic unit tests, no game data: `cargo test -p c2-formats zone` (point in
circle and polygon in either winding, a concave polygon, signed area, radius
range, degenerate and self-intersecting polygons rejected),
`cargo test -p c2-formats world` (`_WORLD.TXT` round trip, lookups by map and
id, junk lines, repeated ids, the gap clamped) and `cargo test -p c2-mods
world` (the recipe section to the side file, area names to map names, save and
load, mistyped keys reported, each validation warning by key, the gap rule,
off or empty writing nothing). `-p c2-mods classic` covers Play Vanilla
dropping the section.

Missions: `cargo test -p c2-formats mission` (a mission's lines round trip
inside their area; repeated or unusable `mission` lines take their own lines
with them, an unknown line does not end a mission, counts and limits clamped)
and `cargo test -p c2-mods mission` (the recipe section to the side file:
entries and exits resolved against the area's own points, missions without
them left out, requirements on missing missions dropped; each warning by key;
requirement cycles; the gap rule; the VR warning is in `validate`).
`cargo test -p c2-core mission` covers play: the terminal's list and unlock,
the per-hunter records, the mission hunt and the consoles' status screen.
`cargo test -p c2-launcher recipe_edit::missions` covers the editor: the
terminal-off warning, a new mission's id and points, duplicate and remove, and
a headless layout of a full mission. `cargo test -p c2-mods map_group` checks
that the editors offer the animals the built World rules allow, a group's
`game` and `game_animals` included.

The other Advanced panels: `cargo test -p c2-launcher recipe_edit::dhc`
(entries that set nothing are not kept; a headless layout that changes
nothing), `recipe_edit::weapons` and `recipe_edit::pick`.

The launcher's map editor: `cargo test -p c2-launcher world` (picture
position to cell and back at two picture sizes, positions kept on the map to a
tenth of a cell, fresh ids, grips found and moved, the entry under the
pointer, tags; and, with a headless UI, a circle dragged out, moved by its
centre, a polygon closed on its first corner, points placed and a zone picked
by a click; a picture for another area or of the wrong size is dropped).
Polygon editing is in the same run: what a press takes hold of (square, then
the selected polygon's edge, then the inside), corners added and removed with
the limits of 3 and 64, a polygon moved whole without drift and stopped at
the map's edge; and, with the headless UI, a polygon dragged from inside, a
corner dragged out of an edge and corners removed by right-click.
`cargo test -p c2-core --lib the_map_image` checks that the overview made
from the files alone (`c2_formats::overview`) is the hunt's map picture.

Spawn ecosystem: `cargo test -p c2-formats ecosystem` (a zone rule's and the
caps' lines round trip, bad values skipped, numbers clamped),
`cargo test -p c2-mods ecosystem` (the recipe section to the side file, the
`no_spawn` tag, off writing nothing, caps alone making the section active,
each warning by key), `cargo test -p c2-core --lib eco` (placement: no-spawn
zones, allow lists, zone/species/map caps, bodies not counted, weights
converging over 60 seeds, an impossible rule leaving animals out without
hanging; hard and soft containment against an uncontained control; a forward
replacement into a refused spot undone; caps across respawns, replacements
and the instance rules' extra animals) and
`cargo test -p c2-launcher recipe_edit::ecosystem` (the panel's rule storage).
Time of day, spawn safety and flee zones are in the same runs: overrides
merging key by key and caps inheriting by time (`c2-formats`), the recipe's
`dawn`/`day`/`night` and `safety` tables reaching the file (`c2-mods`); in
`c2-core`, night rules at placement and after a mid-hunt change with nobody
removed, the three distances and a species' own, replacements out of the
hunter's view, a flight routed round an avoided zone and kept in a hard one,
a wander target pulled out of an avoided zone, and a replacement without
room waiting and coming later. The launcher run lays out the filled panel
headless and checks drawing changes nothing.
Two tests lock the off path: rules that refuse nothing give the same placement
and the same replacements as no rules, with no draw from the random stream.

Hunts read `_WORLD.TXT` only for the ecosystem, and only when it has rules for
the hunt's map, so every baseline (none has the file) is unaffected. Further
parts that use the file must keep hashes unchanged when it is absent.

`cargo test -p c2-core --lib crouching_does_not_cancel_an_alarm` locks the
current behaviour ahead of the planned awareness states: with stealth crouch
on, an animal already alarmed keeps its fear timer and state when the hunter
crouches and backs away, in the original AIs and in the dialect's.

## DHC OS terminal

Synthetic unit tests, no game data: `cargo test -p c2-formats dhc`
(`_DHC.TXT` round trip, defaults, clamping, junk lines),
`cargo test -p c2-mods dhc` and `-p c2-mods classic` (the recipe section, the
area-name to map-name translation, Play Vanilla dropping it, validation
warnings), and `cargo test -p c2-core --lib dhc` (every terminal action, the
island filter, an empty rule set offering the original menu, budget and
area-swap pricing, platform limits, the deploy sequence and its loadout, the
original's earnings multipliers, and the same actions giving the same state).

The terminal is a menu: it never touches the simulation, so hunts started
from it carry the same state hashes as the same hunt picked in the original
menu, and every existing baseline is unaffected. Builds without
`[settings.dhc]` write no `_DHC.TXT`.

`cargo test -p c2-core --lib dhc` also covers the original menus' island
filter by name (`original_menus_filter_by_name_like_the_terminal`,
`a_forbidden_hunt_start_is_refused`) and which beep each action makes
(`beeps_follow_what_an_action_did`; `dhc::beep::tests` for the sounds).
`cargo test -p c2-launcher dhc` covers the once-per-instance recommendation
and its dialog.

**Terminal vs original menu** (needs your own game files; offscreen GPU):

```sh
cargo build --release -p c2-pc -p c2-regress
./target/release/c2-regress menu-parity --game <GAME_DIR> --game-id <ID> [--out ROOT]
```

It runs `c2-pc menu-parity` in a fresh run folder (its `data/` holds a
scratch hunter's save, never yours) and writes `menu_parity.json`. Nine
cases go through the terminal's actions, through the Advanced DHC OS UI's
stages and through the original hunt setup's picks: one pick of each, two
animals and two weapons with gear at night, an observer at dawn, nothing to
hunt, no weapon, and four on an area given made-up island rules (allowed
picks; a barred animal; barred gear; a barred time). Each must start the
same hunt from all three (map, time, targets, weapons, double ammo, lights,
observer, hardcore, accessories) or be refused by all three. Exit 1 when
any differ. It caught a disabled island check in the original menu (2 of 9
cases differ) when tried on purpose.

The Advanced DHC OS UI's path checks that previewing changes nothing: before
its picks it turns every carousel right round both ways, one frame per step,
with the 3D previews built and animated as in play, and it goes back to the
map stage and on again before launching. A case also fails when no preview
was built (`"previews"` in the JSON), so a broken preview path cannot pass
unnoticed. Each harness frame ends with a queue submit, as the app's frames
do; without it wgpu frees no dropped preview and a 37-map pack's run grew to
about 16 GB.

## 3DS memory plan

Unit regressions on synthetic data (no game files); the 3DS modules build
into `c2-cook` for them (`cargo test -p c2-cook` in `3ds-ver/`).

| Test | Guards |
|---|---|
| `budget::tests::one_of_each_pick_is_all_a_full_console_gets`, `picks_that_do_not_fit_are_refused_and_the_costliest_named` | The floor: one animal of each of three big picks, or a refusal that names the pick to drop |
| `budget::tests::ambient_animals_go_before_any_pick_does`, `ambient_animals_off_load_no_ambient_model` | Ambient animals are the first to go, species by species, down to none |
| `budget::tests::aquatic_animals_take_only_what_is_left` | Aquatic animals only with water, cheapest first, never at the cost of picks or ambient animals |
| `budget::tests::a_secret_animal_never_costs_a_pick_its_place`, `secrets_set_to_none_bring_no_roamer_of_the_map` | Secrets after the picks' floor; the instance's before the map's own; the setting at 0 |
| `budget::tests::the_same_hunt_gets_the_same_plan` | Determinism |
| `budget::tests::a_pack_without_the_figures_loads_as_before`, `a_survival_and_the_trophy_room_are_not_planned` | Pack 4, survival and the trophy room keep the previous loading |
| `budget::tests::the_herd_gets_the_plans_limits` | Limits as `Herd::caps`, the instance's secrets on top |
| `pack_budget::tests::the_3ds_reads_the_plan_figures_back` | INFO.TXT's `heapbase.*`, `ambients.*`, `inst.*`, `water.*` as the 3DS reads them |
| `area_sounds::tests::repeated_sounds_point_at_their_first_copy` | An area's repeated sound is packed once |
| `c2-core` `dino::tests::species_caps_stop_spawns_and_no_caps_change_nothing` | `Herd::caps`: limits hold at placement and later; `None` places exactly as before |
| `c2-core` `game::tests::aquatic::*` | Aquatic animals start in the closest water past 200 m, return when left 400 m behind, stay when no water is closer |

`c2-cook --plan PACK.c2pk` prints the plan for each area of a real pack.
