# Documentation

Grouped by who it is for. The project overview and install steps are in the
[README](../README.md); released changes are in the [changelog](../CHANGELOG.md).

Some documents cite paths under `pc-ver/(testing)/`. Those are
[local investigation artifacts](DEVELOPMENT.md#local-investigation-artifacts): they are not in the
repository.

## Players

- [Playing on PC](PLAYING.md): install, launcher, command line, controls and options.
- [Desktop bundles](BUNDLE.md): what the release archives contain and need.
- [Windows](WINDOWS.md): Windows builds and instance packages.
- [Nintendo 3DS](3DS.md): building, installing, controls and the memory budget.
- [Android](../android-ver/README.md): the APK build, install and touch controls.
- [Touch control themes](TOUCH-THEMES.md): restyling the on-screen touch buttons with a sprite sheet.
- [Wii U](WIIU.md): controls, the debug overlay and v-sync.
- [Dynamic time](DYNAMIC_TIME.md): the day and night cycle.
- [Sending games to consoles](LAN.md): the launcher's local network sharing, and its protocol.
- [Hardcore hunt](HARDCORE-HUNT.md): the opt-in ruleset.

## Mod and recipe authors

- [Modding](MODDING.md): mods, combining, recipes and instance rules.
- [Recipes](RECIPES.md): the recipe file format, keys, tools and troubleshooting.
- [Recipe settings and Play Vanilla](RECIPE-SETTINGS.md): every setting that changes a hunt.
- [Species and Variant manager](SPECIES-VARIANTS.md): the species registry, its specification and record.
- [File formats](FORMATS.md): the game files, as verified against the original source.

## Contributors

- [Development guide](DEVELOPMENT.md): the specification, conventions and legal rules. See also
  [CONTRIBUTING](../CONTRIBUTING.md).
- [Decisions and deviations](DECISIONS.md): why things are as they are.
- [Benchmark](BENCHMARK.md): the scripted frame-rate run for PC and Android.
- [Regression scenarios](REGRESSION.md): scripted hunts, captures and comparisons.
- [Test inventory](TEST-INVENTORY.md): every test entry point and what it needs.
- [Input and install hardening](SECURITY-HARDENING.md): limits on untrusted files.
- [Wii U port plan](WIIU.md#plan-original-research) and [hardware findings](WIIU-HARDWARE-FINDINGS.md)
  ([earlier review](WIIU-HARDWARE-REVIEW.md), replaced by the findings).

## Designs and investigations

- [Advanced dinosaur behavior](BEHAVIOR.md): design and phases.
- [Expansion features](EXPANSION.md): design, mostly not implemented.
- [Genesis vibrance](GENESIS-VIBRANCE.md): sky, fog, lighting and water against the original.
- [Texture detail](TEXTURE-DETAIL.md) and [texture review](TEXTURE-REVIEW.md): texture fidelity.
- [Predation performance](PREDATION-PERF.md): measurements per platform.
- [Diatryma movement](DIATRYMA.md): investigation.

## Maintainers

- [Releasing](RELEASING.md): versions, checks, tags and bundles.
- [Roadmap](ROADMAP.md): priorities and validation gaps.
- [Version history](releases/README.md) and the release notes for each version.
