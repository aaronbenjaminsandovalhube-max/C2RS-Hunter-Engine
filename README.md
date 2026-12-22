<p align="center">
  <img src="assets/banner1.webp"
       alt="C2RS gameplay"
       width="100%">
</p>

*Actual gameplay captured from the Rust reimplementation of Carnivores 2 (1999). Not footage from the original PC release.*

# C2RS Hunter Engine

[![Latest release](https://img.shields.io/github/v/release/isaiahboland-dotcom/C2RS-Hunter-Engine?label=release&color=2ea043)](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/isaiahboland-dotcom/C2RS-Hunter-Engine/total?label=downloads&color=0969da)](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/releases)
[![CI](https://img.shields.io/github/actions/workflow/status/isaiahboland-dotcom/C2RS-Hunter-Engine/ci.yml?branch=main&label=CI)](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/actions/workflows/ci.yml)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%C2%B7%20Linux%20%C2%B7%20Android%20%C2%B7%203DS%20%C2%B7%20Wii%20U-8250df)](#status)
[![Rust](https://img.shields.io/badge/dynamic/toml?url=https%3A%2F%2Fraw.githubusercontent.com%2Fisaiahboland-dotcom%2FC2RS-Hunter-Engine%2Fmain%2Fpc-ver%2FCargo.toml&query=%24.workspace.package%5B%27rust-version%27%5D&prefix=%3E%3D%20&label=rust&color=b7410e&logo=rust)](pc-ver/Cargo.toml)
[![License: MIT](https://img.shields.io/github/license/isaiahboland-dotcom/C2RS-Hunter-Engine?color=lightgrey)](LICENSE)

**C2RS-Hunter-Engine** (short name **C2RS**) is an unofficial, fan-made, ground-up Rust rewrite of **Carnivores 2** (Action Forms, 1999), with a mod system that combines community add-ons automatically, and ports to **Android**, the **Nintendo 3DS**, **Wii U** and **PC VR** (early).

You need your own copy of Carnivores 2. This project contains **no game files and no mod files**: only code, documentation and recipes (credits, download links and file hashes).

**v0.11.0:** [Download Windows ZIP or Linux TAR](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/releases/latest) · [Release notes](docs/releases/v0.11.0.md) · [Changelog](CHANGELOG.md) · [Roadmap](docs/ROADMAP.md)

**Also:** [Project site and recipe directory](https://isaiahboland-dotcom.github.io/C2RS-Hunter-Engine/) · [Previous release notes (v0.10.1)](docs/releases/v0.10.1.md)

---

## Get started on PC

1. Download the bundle for your system from the
   [latest release](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/releases/latest):
   [Windows (64-bit)](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/releases/latest/download/windows.zip)
   or [Linux (x86-64)](https://github.com/isaiahboland-dotcom/C2RS-Hunter-Engine/releases/latest/download/linux.tar).
2. Extract the **whole archive** into a writable folder and keep its files together.
3. Open `c2-launcher.exe` (Windows) or run `./c2-launcher` (Linux).
4. Press **+ New**, name the instance, choose your own game folder on the **Base game** page (the folder that contains `HUNTDAT/`, or a game built from your own Android APK with **Build from my APK...**), press **Save and exit**, then press **Play**.

If a hunt cannot start, the game reports why instead of closing.

The download contains no game or mod files. Installation details, the launcher, the command line, controls and PC options are in [Playing on PC](docs/PLAYING.md). Windows specifics are in [Windows builds](docs/WINDOWS.md).

To build from source, install stable Rust and run `cargo run --release -p c2-launcher --bin c2-launcher` from `pc-ver/`. Linux needs the ALSA and udev development packages; see [Playing on PC](docs/PLAYING.md#build-from-source).

---

## Why this exists

Carnivores Classic is one of my favourite games. I grew up with it, and the tense feeling of hunting while possibly being hunted has stayed with me. This project is my way of showing how much I admire the game and the community that has kept it alive for over twenty-five years.

The goal is to make the game **more accessible while staying faithful to it**. The original behaviour is the vision: any difference is either a bug or a documented choice ([`docs/DECISIONS.md`](docs/DECISIONS.md)), never a quiet "improvement". If you want a fully modernized Carnivores, check out [Carnis](https://cce.carnivoressaga.com) (Carnis and C2RS are not affiliated).

The project also explores what AI can do when adapting code to very different systems, from the original C++ to the 3DS's PICA200 GPU and the Wii U's PowerPC CPU. Much of the work was done together with Claude and ChatGPT.

---

## Features

The core game is the original Carnivores 2. These optional features go beyond it. Most are off by default.

- **Modern graphics:** optional looks from the modernized Modder's Edition Engine (MEE) on PC, each with its own switch: animated waves, depth-tinted water, sun and moon glow, pretty water (reflections), sun through fog and desaturated night. See [PC options](docs/PLAYING.md#pc-options).
- **HD skins (PC and Android):** `.glb` character models can carry 512 or 1024 pixel textures. See [PC options](docs/PLAYING.md#pc-options).
- **DHC OS terminal:** the hunter list, main menu and hunt setup as a DinoHunt Corp terminal, with the game's pictures and prices, a field manual, optional CRT effects and UI beeps. Also on the 3DS and Wii U. See [Playing on PC](docs/PLAYING.md#with-the-dhc-os-terminal).
- **Advanced DHC OS UI:** an optional preparation screen for hunt setup on PC and Android, with a carousel of areas drawn in 3D relief, then dinosaur, gun and equipment stages. **Worlds** (map groups) are named sets of maps with their own exclusive animals and weapons, and the screen opens on a World stage. See [PC options](docs/PLAYING.md#pc-options) and [Worlds](docs/MODDING.md#worlds-map-groups).
- **Spawn ecosystem (experimental):** recipe-driven rules for which animals appear in which zone, how many, and how readily, with spawn-safety distances and per-species caps. Opt-in and off by default, on PC and Android. See [Modding](docs/MODDING.md#spawn-ecosystem).
- **Dynamic time:** an optional 60-minute day/night cycle, with night vision and a flashlight as equipment. See [Dynamic time](docs/DYNAMIC_TIME.md).
- **Advanced Dinosaur Behavior and AI:** an advanced setting, every part opt-in: predation (carnivores hunt herbivores), awareness, creature archetypes, senses, friend and foe lists, herds, and an optional hunter-trust slice. See [Predation](docs/MODDING.md#predation-carnivores-hunt-herbivores), [Modding](docs/MODDING.md#advanced-dinosaur-behavior-and-ai) and the [design](docs/BEHAVIOR.md).
- **Survival:** Classic and Modded wave modes, and an optional hardcore night. See [Playing on PC](docs/PLAYING.md#survival).
- **Mods, combined automatically:** add-ons, Modder's Edition games, standalone games and mobile-game animals in one install. Build a combined game and its add-ons together through the recipe workflow: an add-on is refused over a game that is already combined. See [Modding](docs/MODDING.md) and [recipes](#mods-and-recipes).
- **Multi ammo, advanced observer and map zoom:** PC options for tranquilizer splits, free-flying observer hunts and a zoomable map. See [PC options](docs/PLAYING.md#pc-options).
- **3DS handheld settings:** "3DS friendly" animal detection range and a dinosaur run-speed slider. See [3DS](#nintendo-3ds).
- **Script mods (Lua):** optional Lua 5.4 mods using The Herbivores Project's script API 1, run by the PC launcher and on Android from a `scripts/` folder. See [Script mods](docs/MODDING.md#script-mods-lua).
- **Multiplayer (groundwork):** builds record a content fingerprint and a network protocol version, and the engine can host remote players internally as non-AI "puppet" hunters. There is no multiplayer play yet; it is planned for v0.12.0. See the [roadmap](docs/ROADMAP.md).
- **Sending games over the local network:** games and app updates can be sent from the PC launcher to the 3DS, Wii U and Android. See [Sending games to consoles](docs/LAN.md).

---

## Screenshots

<p align="center">
  <img src="assets/features/predation.webp" alt="Carnivores 2 Rust rewrite: a carnivore hunting a herbivore, with predation enabled" width="100%">
</p>

*Predation (optional): carnivores hunting herbivores during a hunt.*

<p align="center">
  <img src="assets/features/night-vision.webp" alt="Carnivores 2 Rust rewrite: Area 1 at night in the dynamic day cycle" width="100%">
</p>

*Night on Area 1 (dynamic time): the view at night, with the night-vision tint the renderer applies at full dark.*

<table>
  <tr>
    <th width="50%">PC (max settings)</th>
    <th width="50%">Android (medium settings)</th>
  </tr>
  <tr>
    <td><img src="assets/platform-comparison/pc.png" alt="Carnivores 2 Rust rewrite gameplay on PC" width="100%"></td>
    <td><img src="assets/platform-comparison/android.png" alt="Carnivores 2 Rust rewrite gameplay on Android" width="100%"></td>
  </tr>
  <tr>
    <th width="50%">Nintendo 3DS</th>
    <th width="50%">Wii U</th>
  </tr>
  <tr>
    <td><img src="assets/platform-comparison/3ds.png" alt="Carnivores 2 Rust rewrite gameplay on Nintendo 3DS" width="100%"></td>
    <td><img src="assets/platform-comparison/wiiu.png" alt="Carnivores 2 Rust rewrite gameplay on Wii U" width="100%"></td>
  </tr>
</table>

*The same Carnivores 2 location from about the same viewpoint on each platform. These are screenshots of the Rust rewrite, not promotional renders. Differences come from rendering, resolution, draw distance and hardware, and the camera positions are not identical, so they illustrate the ports rather than benchmark them.*

---

## Status

| Platform | State | Notes |
|---|---|---|
| **PC** (Linux and Windows) | Playable, feature-rich, with MEE mod support | The full original game, plus add-ons, Modder's Edition and standalone games, Carnivores: Ice Age, mobile-game animals, survival and a balance editor. Bugs mostly appear when many mods are combined. |
| **Nintendo 3DS** (homebrew) | Playable, with MEE mod support | Full hunts, touch menus, bottom-screen map, sound, saves, trophy room, add-on and standalone packs, `.cia` installs. Earlier releases were tested on real 3DS and 2DS hardware; v0.10.0 introduced optimizations. Expect 30 fps or more depending on mods, with vanilla closer to 50 fps on the old 3DS. |
| **Wii U** (homebrew) | Playable, with MEE mod support | Stock Carnivores 2: HD menus (TV and GamePad), all five maps, nine animals, six weapons, calls, radar and GamePad map. Runs on real hardware under Aroma (`.wuhb`) and exits to the HOME menu. Any game can be installed as its own Wii U Menu entry. |
| **PC VR** (OpenXR) | Early first draft | Menus, hunt setup and walking the areas, with animals that hunt you. No weapons yet. Tested with a PS VR2 on Linux through Monado. |
| **Android** | Playable, feature-rich, with MEE mod support | The PC game in an APK, from your PC Carnivores 2 install or a game built from your own mobile APK (Dinosaur Hunter or Ice Age). Controller and touch controls work, and a PC base or a standalone mod plays with the phone's menus and touch HUD from a UI-only overlay of your own APK. Tested on an Android device; some v0.9.0 touch options are host-tested only (see its notes). Not yet 1:1 with the mobile game: the differences are mostly visual, as work so far has focused on gameplay and mod support. See [`android-ver/README.md`](android-ver/README.md). |
| **PS5 / PS VR2** | Not started | Research notes only: [`psvr2-ver/gameplan.md`](psvr2-ver/gameplan.md). |

Controller supported on PC and Android; the 3DS and Wii U are played with the console's own controls. The DHC OS menu also works with touch, a controller or a keyboard.

---

## Mods and recipes

Put a mod in its own folder (or a `.zip`) and add it to an instance. A **recipe** (`recipes/*.toml`) describes a modded game without containing any of it: each mod is listed with its author's credit, its download page and the SHA-256 of every file it uses, plus the load order and any conflict choices. Anyone can rebuild the same game from their own downloads.

| Recipe | What |
|---|---|
| `c2-mee-addons.toml` | ten add-on animals on the Modder's Edition Engine 1.1.1 |
| `c2-everything.toml` | the tested add-ons modpack: the add-ons tested with this project, plus the mobile Dinosaur Hunter's and Ice Age's animals (APKs needed) |
| `c2-android.toml` | Carnivores 2 with the mobile Dinosaur Hunter's animals (APK needed) |
| `ice-age-android.toml` | Carnivores: Ice Age with the mobile Ice Age's animals (APK needed) |

Every committed recipe is listed, with its credits and commands, in the [recipe directory on the project site](https://isaiahboland-dotcom.github.io/C2RS-Hunter-Engine/recipes/).

Recipe steps, verification (`c2-pc recipe verify`) and how to make your own are in [Modding](docs/MODDING.md#recipes); the file format is in [Recipes](docs/RECIPES.md).

---

## Handheld and console ports

### Nintendo 3DS

Homebrew for the Old and New 3DS, built from your own files. Build steps, the menu, controls and the `.cia` installer are in [3DS](docs/3DS.md). Two optional settings on the title screen help with handheld play:

- **3DS friendly:** animals notice and chase you from 60% of the original distance (within 42 cells), so a far-off animal is not a few pixels to snipe. Off by default.
- **Dinosaur run speed:** a slider from 50% to 100% that slows every species equally. 100% is the original speed.

With both at their defaults, the hunt plays as the original does at the mobile view range (76 cells). The New 3DS draws all of it; the Old 3DS draws 56 cells.

### Wii U

Runs in Cemu and on real hardware under Aroma. Build steps are in
[`wiiu-ver/perf-probe/README.md`](wiiu-ver/perf-probe/README.md#build-and-install).
Controls, the debug overlay and v-sync: [Wii U](docs/WIIU.md#controls-and-debug-overlay).

### Android and PC VR

- **Android:** see [`android-ver/README.md`](android-ver/README.md). Controller bindings are in [`pc-ver/CONTROLLER.md`](pc-ver/CONTROLLER.md).
- **PC VR:** an early OpenXR build with its own plan in [`pc-ver/crates/c2-vr/GAMEPLAN.md`](pc-ver/crates/c2-vr/GAMEPLAN.md).

---

## Testing

- **Unit tests** (`cargo test --workspace` in `pc-ver/`, run by CI) use synthetic data only.
- **Gameplay regression scenarios** (`c2-regress`) play a scripted, deterministic hunt on your own game files and compare screenshots, state hashes and timings with a baseline and the published vanilla baselines. An optimization must leave the hashes unchanged; a fix that changes them has to say why.
- **Original-engine runs** play the same script in the original Carnivores 2 and Ice Age under Wine for a side-by-side comparison.

Details and what these do and do not prove: [Regression](docs/REGRESSION.md#validating-a-change). Contribution rules: [CONTRIBUTING.md](CONTRIBUTING.md).

---

## Repository layout

| Path | Contents |
|---|---|
| `pc-ver/` | Cargo workspace (stable Rust): shared crates, the PC game, the launchers, PC VR and the regression runner |
| `3ds-ver/` | the 3DS app and pack cooker (nightly Rust), reusing `pc-ver/crates` |
| `wiiu-ver/` | the Wii U probes |
| `android-ver/` | the Android APK build of the PC game |
| `psvr2-ver/`, `steamdeck/` | PS VR2 research notes and the Steam Deck install script |
| `recipes/` | mod recipes: credits, links and hashes only |
| `docs/` | [guides](docs/README.md), decisions and the [spec](docs/DEVELOPMENT.md) |
| `site/` | the project site on GitHub Pages ([`site/README.md`](site/README.md)) |
| `scripts/` | `validate_recipe.py` and CI helper scripts |
| `tools/` | tooling: third-party notices, release bundles, regression audit, parity map |
| `.github/` | CI workflows and issue templates |
| `source/` | **gitignored**: your own game, mods and reference material |

Mobile conversion and mixed-mod compatibility still need gameplay testing. See the [roadmap](docs/ROADMAP.md) for current priorities.

---

## Contributing and security

- [Contributing](CONTRIBUTING.md): build and check steps, console builds, and the files you must not share.
- [Security policy](SECURITY.md): how to report vulnerabilities privately, and the in-scope and out-of-scope areas.
- [Code of Conduct](CODE_OF_CONDUCT.md): applies to all participation in this project.

---

## Legal

- This is an unofficial fan project, not affiliated with or endorsed by Action Forms, Tatem Games, or any mod author.
- The repository contains no game data, mod files or original source code, and never will. You supply your own copy of the game and download mods from their authors.
- The original Carnivores 2 C++ source ([mirror](https://github.com/videogamepreservation/carnivores2)) was consulted **as a reference only** to match behaviour and file formats. The mirror carries no license, and this project does not claim a public release or a license for that source. This is a rewrite, not a translation. The same goes for the Modder's Edition Engine's public source and manual.
- The code is under the [MIT License](LICENSE), which covers only the code in this repository. Carnivores 2 and all mods belong to their respective owners and are not included.
- Third-party crates and libraries keep their own licences; each release bundle includes `THIRD-PARTY-NOTICES.txt`.

## Thanks

- **Action Forms**, for Carnivores 2 and for releasing its source.
- **The Carnivores modding community**: every add-on, map, skin and standalone game author, and the creators of the **Modder's Edition Engine** and its modernized fork. The recipes credit each mod's authors and link to their pages; please download from them and support their work.
- The homebrew toolchains this builds on: **devkitPro** (devkitARM, devkitPPC, libctru, citro3d, WUT), the **rust3ds** project, **rust-wiiu**, and **Monado** for open-source VR on Linux.
