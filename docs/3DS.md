# 3DS port

> Status: nearly complete. The whole game in one pack, a touch menu, hunts
> with sound, saves, add-on and standalone packs. Bugs mostly show up with
> many add-ons in one pack; the Old 3DS performance pass is still to come.

## What you need
- devkitPro with devkitARM, libctru and citro3d (`$DEVKITPRO=/opt/devkitpro`;
  `picasso`, `3dsxtool`, `smdhtool` come with it)
- Rust nightly with `rust-src` (`3ds-ver/rust-toolchain.toml` selects it;
  pinned to nightly 2026-12-18 until upstream std builds for the 3DS target again; see
  [DECISIONS.md](DECISIONS.md), 2026-12-20) and `cargo-3ds` (`cargo install cargo-3ds`)
- `libclang` (bindgen builds the citro3d bindings)
- The rust3ds crates (`ctru-rs`, `ctru-sys`, `citro3d-sys`) come from git;
  `3ds-ver/Cargo.lock` pins the commits.

## Build and run

Packs cooked before v0.8.4 need cooking again: a pack now loads each weapon's model for the hunt it plays.
Its add-ons go in one recipe or on one `--mod` line over the base game; see [MODDING.md](MODDING.md).

From `3ds-ver/`:
```
# 1. Cook your game into a pack (runs on the PC): every area, animal and
#    weapon (~140 MB); the 3DS loads only what you pick.
cargo run --release -p c2-cook -- --game ../source/c2-original --target o3ds --out c2rs.c2pk
#    options: --target n3ds|o3ds  --areas 1,2 (fewer areas, smaller pack)
#             --mod DIR... or --recipe R.toml --mods DIR  (add-on mods)
#             (--mods repeatable; --mods ID=FOLDER for one entry; a recipe with
#             standalones: c2-pc recipe build ... --out DIR first, then --game DIR;
#             its add-ons go in that recipe: --mod over a built folder is refused)
#             (with --recipe, --game must be the recipe's base game; --accept-base
#             for another version of it)
#             (a pinned overlay must match too; --accept-overlay ID uses the
#             folder given as --mods ID=FOLDER although it differs)

# 2. Build the app.
export DEVKITPRO=/opt/devkitpro DEVKITARM=/opt/devkitpro/devkitARM
cargo 3ds build --release -p c2-3ds
#    -> target/armv6k-nintendo-3ds/release/c2-3ds.3dsx
```
3. On the SD card: `c2-3ds.3dsx` in `/3ds/`, the pack in `/3ds/c2rs/`
   (any name ending `.c2pk`; the first one alphabetically is used).
4. Start it from the Homebrew Launcher. To send just the app over Wi-Fi:
   press Y in the Homebrew Launcher, then `3dslink target/.../c2-3ds.3dsx`.

The pack is made from your own game files and stays on your SD card; never
share it (docs/DEVELOPMENT.md §2).

## The menu
The title screen shows the original's main menu art with your hunter's
record; the bottom screen lists **Play**, **Survival**, **Trophies** (the trophy
room), **Settings**, **Quit** and **Profile**, centred in one column.
**Survival** is there only when the pack offers it (the launcher's Survival mode
switch, `c2-cook --offer-survival`; [PLAYING.md](PLAYING.md#survival)); the rest
close up without it. **Trophies** is dimmed on a pack with no trophy room.

**Survival** is free and shows only the gun screen: the button where Tranq /
Observe usually are switches Survival / Hardcore (1–3 mods' animals join each
wave) / Custom (unlimited ammunition, the T-Rex from wave 15). The area, time
of day and up to three dangerous animals are picked at random; waves of them
come, bigger each time (at most 6), always after you, with health and
ammunition back between waves. **Classic** (with the mobile game's Survive
mode imported from your Carnivores 2 APK; launcher: Classic or Both) starts
at once: its waves on Mount Ravan, with the shotgun. No trophies; your kills
and best wave go in the record.

**Settings** (kept in `/3ds/c2rs/settings.txt`):
- **Dinosaur run speed**, 50–100%: every species' running speed times the
  same factor, so their differences stay; 100% is the original.
- **Ambient animals** auto/off: the small animals that score nothing
  (Moschops, Gallimimus, the flyers, Dimetrodon, Brachiosaurus). Auto: at
  most 5 small ones placed near you (the original places 5 + density/80;
  more than a handful in view caused lag on Old 3DS), and fewer, down to
  none, when the picked animals leave too little memory (see
  [Memory budget](#memory-budget)). Off: none, and they aren't loaded at
  all.
- **Secret animals** (hunt options, modded games with Modder's Edition
  rules): the most unpicked animals a map's own tables may bring (none, 1,
  3, 5, 10, 20, 50 or 255; 10 by default, as the PC's "Total number of
  secret dinos on map"). It is an upper limit: memory decides how many
  come, and the row says so when tapped. A recipe's `lock secret_dinos`
  fixes the count and hides the row.
- **3DS friendly** on/off (off by default): every animal, including modded
  and mobile ones, notices the hunter at 60% of the original distance and
  gives up the chase sooner (the PC's shortest view range, 42 cells), for
  the handheld's slower aiming and turning. Off: the mobile game's fixed
  76 cells for noticing, chasing and giving up.

**Play** walks through three touch steps (A = Next, B = Back, START =
back to the title); the top screen sums up the picks, the points left and
the hunt's memory plan: "Dinos up to N, ambient M, spare X MiB" (secret and
aquatic animals on a line of their own when there is room for any), or
which pick to drop when the hunt does not fit.
1. **Area**: a hexagon grid of the areas; the time of day as sunset (dawn),
   sun (day) or moon (night).
2. **Animals**: a hexagon grid of the huntable species; pick one or more.
3. **Weapons and gear**: weapons, camouflage, radar, cover scent, double
   ammo, **extra ammo**; Tranquilizer and Observer toggles; then **HUNT**.
   Extra ammo (3DS only) cycles x1 (10 points, 1 refill, kills score 5%
   less), x2 (50, 2 refills, -5%), x3 (150, 3 refills, no penalty), off.
   In the hunt, the **Ammo** button under the map (red number = refills
   left) refills every carried weapon.
   With **Multi ammo** on (Settings), tapping Tranq turns the two buttons
   into **Half tranq** / **Full tranq** until one is tapped. Half splits
   each weapon's rounds between lethal rounds and darts; Full is the
   original's tranquilizer.
   **Adv observer** (Settings) gives observer hunts unlimited instant
   teleports (tap the map), flying and stopping time.

**DHC OS terminal** (Settings > **DHC**, on by default; off there for the original menus): the same three
steps as pages of a DinoHunt Corp terminal. The bottom screen lists the
step's items (mark, name, price, or RESTRICTED when the recipe's island
lists leave it out; a [World](MODDING.md#worlds-map-groups)'s exclusives are
not listed off its maps); the top screen shows the focused item's picture, name,
price and description, the area and time picked, the budget meter, the
kill-score multiplier of the gear and the memory figure. D-Pad Up/Down moves,
Left/Right pages a long list, **A** or a tap picks, **X** (or the middle
button) changes the time of day, **R** / **R NEXT** goes on, **L** / **B** /
**L BACK** goes back (L on release, so L+SELECT still takes a screenshot),
START returns to the title. The gear page lists weapons, gear, extra ammo,
Tranquilizer and Observer; with Multi ammo, **A** answers Half tranq and
**Y** Full tranq. A short boot log plays once a run (any button skips). The
Settings take the terminal's colours too, and the hunt has the terminal's
[field menu and recaps](#hunt-screens-with-dhc-on). The title, Hunter, the
hunt options and Survival keep their look. With DHC off, the hexagon menu
follows the same island rules: barred items are dimmed and can't be picked,
a barred time of day is not shown, and a hunt with a barred pick is refused.
Another World's exclusives take no hexagon.

**Field Guide** (the DHC OS title's FIELD GUIDE): the bottom screen lists the
animals (the hunt menu's, those found beyond it, and `???` for species reported
but not identified yet) or, with **R**, the areas' surveys; the top screen shows
the focused one's picture, status and file. Pictures are 2D: the menu picture,
else the one the cooker draws from the model; each skin found is shown from its
own model, a skin not found yet as `???`. D-Pad Up/Down moves, Left/Right pages,
**A** opens the file (Up/Down scroll, Left/Right browse, **X**/**Y** or the
middle button step through the skins), **B** or **L** leaves the file and then
the guide, START returns to the title. On the animals list **X**, **Y** and
SELECT cycle the kind, status and map filters (the chips also take taps).
A skin shows the picture its mod ships for it, else the menu picture drawn
for its model, else one drawn from the model ([Modding](MODDING.md#field-guide-pictures-for-skins)).

Each hexagon shows its price; picks can't cost more than your score, as in
the original. Leaving a hunt saves your score and trophies to
`/3ds/c2rs/trophy00.sav` (the original's format; a new hunter starts with
`_RES.TXT`'s `prices.start` points). Dying saves no trophies or points: with
DHC off the game returns to the menu 12 s after the death.

Saves and the hunter's record (`.rec`) are written beside the file and renamed
into place, with the old file kept (`.old`) until the new one is there. A save
that is there but can't be read is left as it is.

With DHC off, a write that fails (a full or write-protected card, a damaged
save) is kept while the app runs: **Save failed - still trying** shows in the
top screen's bottom left corner, the game tries again every 5 s, and the menu
and new hunts read the hunter as if it were written. The title says **Not saved
yet** instead of **Saved**. Each failure, and the later success, goes to
`save.log` beside the packs (if it can be written) and to the debugger's log.

Whatever still can't be written when the app closes, with either look, goes
into a [recovery copy](PLAYING.md#recovery-copies): in `/c2rs-recovery/NAME/`
on the card, else in the app folder's `recovery/`. Quitting from the menu shows
where on the bottom screen until START; closing from the HOME menu only logs
it.

## Controls (hunting)
| | |
|---|---|
| Circle Pad | move / strafe |
| X / B | look up / down |
| Y / A | turn left / right |
| C-Stick (New 3DS), drag on the touch screen | look |
| R | fire |
| D-Pad up | run on/off |
| D-Pad down | next weapon |
| D-Pad left | binoculars |
| D-Pad right | show / hide weapon |
| L | jump / swim up |
| ZL / ZR (New 3DS) | crouch (hold; with stealth crouch on: press to toggle) / call |
| crouch button (Settings) | ZL (New 3DS default); Hold L, tap L jumps (Old 3DS default); D-Pad Up cycles walk, run, crouch |
| turning the console (stealth crouch, while crouched) | aim (gyroscope) |
| A / B at the leave prompt (DHC off) | yes / no; over a dead hunter both go to the main menu |
| Y or X at the leave prompt (DHC off) | restart; this hunt isn't saved |
| SELECT | pause (shows fps, memory, and ms per part of a frame) |
| X while paused | run the predation bench (see Measuring on the console) |
| L + SELECT | screenshot to `/3ds/c2rs/shots/` |
| START | leave the hunt: DHC off, A = yes saves and returns to the menu; DHC on, the field menu |

With DHC off, the prompt comes up 6 s after a death (at once with the death
animation off). There is nothing to resume: **B**, which then reads **main
menu**, **A**, or the bottom screen's **MAIN MENU** button end the hunt at once.
Y or X starts it again, and left alone the game returns to the menu 12 s after
the death.

### Hunt screens (with DHC on)
The top screen says what is happening, the bottom screen has the buttons.

- **Field menu.** START opens it while the hunt goes on (the animals are still
  active and you can't move); START or B closes it. SELECT or the **Pause**
  button opens the same menu with the hunt frozen, with the pause's fps and
  memory lines above it, and SELECT closes it. **Resume hunt**, **Pause** (live
  menu), **Leave hunt** and **Restart hunt** (which asks first). A hardcore
  hunt has **Forfeit hunt**, which asks too; a survival **End survival**.
- **Countdown.** The seconds left before evacuation show on the top screen.
- **Hunt Successful!** The kills with their weapon, range, trophy stand and
  points, and your account. The hunt is saved before this screen appears, so
  **Try again** starts the same hunt with everything you earned.
- **You Died!** It waits for you: **Retry** or **Exit to menu**. It comes after
  the death camera; A or a tap brings it at once. No trophies or points are
  kept; the record keeps the hunt.
- **Hunt not saved.** If a file can't be written, **Save again**, or leave
  (restart) without saving, asked twice.
- **Trophy room.** START or the **Leave** button leaves and saves.

| Do | Buttons | Touch |
|---|---|---|
| Move the focus | D-Pad, Circle Pad, L / R | |
| Choose | A | Tap the button |
| Resume, or answer a question with its safe choice | B or START | Tap the button |
| Pause or resume (field menu) | SELECT | **Pause** |
| Retry or Try again (recap) | Y | Tap the button |
| Exit to menu (recap) | B | Tap the button |
| Scroll the kill list (recap) | D-Pad or Circle Pad up / down | Drag the list |

A screen takes an answer a moment (0.6 s) after it opens, once every button and
the touch screen are up, and the hunt takes no button still held from it.

### Bottom screen (touch)
```
+--------+----------------------+--------+
| weapon |                      |  call  |
| weapon |   map: you, your     |  call  |
|  ...   |   view range, the    |  ...   |
|        |   animals in range   |        |
|        +----------------------+        |
|        |  status / message    |        |
|        | [Ammo][Binocs][Pause]|        |
+--------+----------------------+--------+
```
- Tap a weapon to draw it. Its card shows the picture, name and shots
  left.
- Tap a call to select it; tap the selected one to call (ZR also calls).
- Ammo: use an extra ammo refill (the red number is how many are left).
- A gun with two firing modes (semi and full auto): a **Mode** button in the
  same place, with the mode loaded under it. Multi ammo has the place first.
  Reloading and racking stay automatic.
- Half tranq (multi ammo): a **Switch** button left of Ammo, with the
  loaded kind under its label ("lethal" or "tranq"), swaps them; the
  weapon cards show both counts (`L7 T7`). When one kind runs out the
  other loads on its own.
- Advanced observer: **Fly** / **Walk** and **Stop** / **Go** (time) in
  the weapon column. Flying: L rises, the crouch button sinks.
- Tap the map to switch between close-up (follows you) and the whole area.
  Huntable animals in view range are bright green, others pale. With the
  radar, the hunted species show everywhere on the map.
- A kill shows a small box in the top screen's bottom right: the species
  and the points it earned.
- A drag anywhere looks around instead (for the Old 3DS, which has no
  C-Stick).

## `.cia` builds from the command line
The 3DS builder can make a `.cia` without its window (the packs are
`c2-cook`'s):
```
c2-3ds-builder --cia NAME --tools DIR --out SD_DIR [--target o3ds|n3ds] [--art-from GAME_DIR] [--icon PNG] [--banner PNG] [--sound WAV]
```
`DIR` holds `c2-3ds.elf`, `makerom` and `bannertool`; the result is
`SD_DIR/cia/NAME.cia`. Installed, it reads its packs from `sdmc:/3ds/NAME/`.

## Testing in an emulator
Azahar runs the `.3dsx` directly (`azahar c2-3ds.3dsx`); put the pack in its
SD folder (`~/.local/share/azahar-emu/sdmc/3ds/c2rs/`). Azahar gives a
`.3dsx` 96 MiB even in Old 3DS mode, so it won't show Old 3DS memory
problems; the cooker's measured peak is the check for those.

A test build drives itself from an `autotest.txt` in the same folder, without
input, and saves screenshots:
```
cargo 3ds build --release -p c2-3ds --features autotest
```
Only that build reads the file. A release build ignores it and says so on the
menu, so a script left on a card cannot take over a player's session; do not
ship a test build. The script is read strictly (format in
`c2-3ds/src/script.rs`): an unknown command or key, or a missing, extra or
unreadable argument, refuses the whole script. The app then runs none of it,
shows the line on the menu and writes it to `autotest-error.txt` beside the
script.
```
wait 120
shot start
hold left 40
press a
wait 150
shot weapon
quit
```

## Benchmark
A fixed test run for comparing frame rates between versions of the app, and
for finding its limits. Build it with the launcher's 3DS page (**Benchmark** >
Build benchmark, the original game), or:
```
c2-3ds-builder --benchmark --game <your Carnivores 2> --out SD_DIR [--tools DIR] [--target o3ds|n3ds]
c2-3ds-builder --benchmark --pack <pack.c2pk> --out SD_DIR [--tools DIR]
```
`--game` cooks the original game, with nothing added; `--pack` copies a pack
already cooked, with mods or a recipe (by the launcher or `c2-cook`), and
keeps the target it was cooked for. Either goes into `SD_DIR/3ds/benchmark/`,
apart from any install you play. Start `benchmark` on the console and press A
to run everything (about 25 minutes), X for the observer scenes only, Y for
survival and hunt only (B plays the pack normally). START stops it.

| Run | Mode | What it does |
|---|---|---|
| `area1-spin`, `area3-spin` | observer | a full turn at the landing spot |
| `area1-travel`, `area3-travel` | observer | a straight run over new terrain (chunk building) |
| `area1-crowd20`, `area1-crowd40` | observer | 20 and 40 animals about the camera |
| `survival` | survival | the Modded survival as the title page starts it |
| `survival-full` | survival | the same with points for a whole wave (`SURVIVAL_MAX`) |
| `hunt` | hunt | a day hunt on Area 1 with `MAX_PICKS` weapons and animals |
| `hunt-N` | hunt | that hunt with N animals gathered: 1/8, 1/4, 1/2 and all of `HUNTABLE_LIMIT` |

Survival and hunt go through the game's own setup and `Game::update`: a
scripted player walks, aims at the nearest animal, shoots, changes weapon,
uses the binoculars and calls, with the weapon and HUD drawn as in play. The
picks are the first in menu order that fit in memory and that the island
rules allow, over default settings.

**Invincibility.** In survival and hunt runs the player cannot die
(`Hunt::invincible`), so a run is not cut short. Animals notice, chase and
attack as in play. Only the benchmark sets it.

**The ladder** asks for more animals than a console holds. The memory plan's
limits still apply (`budget.rs`), so the first step that places fewer than it
asked is the last one run; the file says where it stopped. A pack without the
plan's figures has no ladder. Ambient animals are at most `AMBIENT_CAP`.

Every run uses a fixed seed, settings and script, and advances the game two
ticks per frame whatever the frame takes, so each run of a source simulates
and draws the same things. It reads no settings or saves and writes none.

Results go to `3ds/benchmark/benchmark/runNNN.csv`, one line per run and
part: `frame` (whole frame), `sim` (simulation and sound), `world` and `2d`
(CPU drawing), `wait` (for the GPU and vblank) and `gpu` (the GPU's drawing
time), each as mean, 50th, 95th and 99th percentile and worst, in ms. `state`
is a checksum of where the animals ended up: runs on the same console type,
source and mode with the same value did the same work. After it come:

| Column | Meaning |
|---|---|
| `mode`, `invincible`, `source` | `observer`, `survival` or `hunt`; 1 or 0; `vanilla` or `pack` (the pack's name is in the file's `# source` line) |
| `requested`, `placed`, `planned` | the step's count; main animals on the map as measuring starts; the plan's most picked animals |
| `skins` | picked characters loaded |
| `secrets`, `secrets_dropped` | secret animals planned; the instance rules' ones there was no room for |
| `ambient`, `ambient_dropped` | ambient animals planned; how many under the setting |
| `wave` | the survival wave reached |

`-` means not applicable (a survival has no memory plan). Frame times step in
multiples of the 16.7 ms vblank, so compare `sim`, `world` and `2d` for small
changes.

Compare runs only with the same console, pack target, source and benchmark
number (in the file's first line; 2 since survival and hunt were added).
Emulator timings say nothing about the console.

### Old 3DS speed-ups under test (`perf_ab.rs`)
For now the benchmark plays every run three times, so one file compares two
changes taken from the OoT 3DS port's Old 3DS notes:

| Rows | Settings |
|---|---|
| `<scene>` | both off, as released |
| `<scene>+flush` | `fast_frame_flush`: a frame's end flushes from the CPU cache only the GPU buffers written that frame, not the whole linear heap |
| `<scene>+both` | that and `split_animal_buffers`: an animal drawn by index writes only its posed positions each frame (12 bytes a corner, not 24); its texture coordinates stay in a buffer per species written at load |

The `state` checksum should match across a run's three rows. On the Old 3DS
the flush cost lands in `2d` (it ends with the frame end) and the animal writes
in `world`. To play with either on, set `fast_frame_flush = 1` or
`split_animal_buffers = 1` in `settings.txt` (no menu entry yet). Both are off
by default; once measured, the A/B goes and what helps becomes the default.

## Measuring on the console
In a hunt, SELECT (pause) then X runs the predation bench: 20, 40 and 60
animals, placed and then gathered about the player, with frame times for
each, then the herd stepped alone. Use an observer hunt (its health
refills). Results are appended to `bench.txt` beside the packs; method and
figures are in [PREDATION-PERF.md](PREDATION-PERF.md). The parts are also
test-script commands (test builds only), for use once a script has reached a
hunt:
```
animals 60          # make the main population 60 (as the game places them)
animals 60 12       # ... and move them within 12 cells of the player
prof NAME           # a line of frame times since the last command
bench 20,40,60 30   # the herd alone, 30 s per count, predation on and off
```

If an animal within view cannot be drawn (no model or texture, no pose, or no
linear memory for it), `draw.txt` beside the packs says which and why, once
per animal in each hunt. It is not drawn otherwise, and it can still attack.

## How it draws
- The cooker converts textures to the PICA200's tiled 16-bit formats
  (terrain RGB565 in one atlas, models RGBA5551 with 1-bit alpha), scaled to
  the target profile, so the 3DS uploads them as they are.
- Terrain is meshed on the 3DS in 16x16-cell chunks around the hunter (same
  triangulation and texture rotation as `terrain.wgsl`), built as they come
  into view and dropped two seconds after leaving it. A chunk is drawn when
  its box (ground, water and the tops of its objects) is inside the view's
  frustum. Out to the pack's `view` (New 3DS 76 cells, Old 3DS 56); past
  `detail` (42 / 34) a quad covers 2x2 cells, as the original's far ground,
  with skirts hiding the cracks against full-detail chunks.
- One vertex shader (`c2-3ds/shaders/world.v.pica`) for the world; light is
  per vertex (light map for terrain, `CalcLights` for objects). Fog is worked
  out in the shader from distance to the eye and blended in by the last
  texture-combiner stage (the GPU's fog table works on depth, which is too
  uneven here). Night vision (`BrightenTexture`: `(G/8, G, G/8)`) is the
  first combiner stage, so packs carry one set of textures for all times of
  day. The view model's depth is squeezed into the front 2% so the world
  never covers it.
- A second shader (`flat.v.pica`) draws coloured shapes: particles, blood,
  the map and menu shapes. Text is the font8x8 font, cooked into the pack.
- Animals and the view model are posed on the CPU each frame (as on PC) and
  written to per-character GPU buffers.

## Memory budget
- An Old 3DS app gets 64 MiB, a New 3DS app 124 MiB. The app keeps 24 MiB as
  linear memory (what the GPU and the DSP read: textures, vertex buffers,
  sounds) and the rest is heap: about 39 MiB on Old, 99 on New.
  Start the Homebrew Launcher through a game or Download Play (title
  takeover). Started as an applet, it has much less memory.
- `c2-cook` measures the loading peak of each area with every animal and
  weapon (heap budget o3ds 34 MiB, n3ds 96) and estimates linear memory for
  a typical hunt (budget 22 MiB). It writes what each area, animal and
  weapon takes (`cost.*`, `heap.*` in `C2RS/INFO.TXT`), each area's heap
  with the hunter alone (`heapbase.*`), its ambient models (`ambients.*`),
  whether it has water (`water.*`) and the vertex buffer one animal of each
  model takes while drawn (`inst.*`).
- **The memory plan.** From those figures the app plans each hunt
  (`c2-3ds/src/budget.rs`). Memory goes, in order, to: the area, hunter,
  weapons and calls; one animal of each pick (a hunt is refused only when
  this does not fit); the picks up to the population the density option aims
  for; the picks' other skins; one secret animal; the other secret animals;
  ambient animals; aquatic animals; and what is left raises the picks'
  limits. So ambient animals are the first to go, and no animal is placed
  for a model that is not loaded. A pack cooked before these figures (pack 4) loads as before.
- **Starting skin.** The hunt's seed (the system tick when it starts) chooses
  which of a pick's skins loads first, so hunts with the same pick differ; the
  same seed gives the same skins. Whether a hunt fits does not depend on it,
  and the menu's counts are for file order. Missions, and games without spawn
  tables, keep file order. The loaded skins share the pick's animal limit.
- **Weapon models by hunt.** A Modder's Edition game can give a weapon another
  model on some maps, at some times of day or with some animals picked (Fallen
  Kings, Triassic MEE, Dangergrounds). The pack keeps each such model once
  (`C2RS/WALT{n}`, with its texture, sounds and `cost.walt{n}`, `heap.walt{n}`;
  a file that matches an earlier one byte for byte is stored once), and
  `weapon_base.*` / `weapon_alt.*` lines in `INFO.TXT` say which model file is
  which. The app takes the one its rules name for the hunt and loads and
  charges that one only, so a hunt holds one model per carried weapon as
  before. A pack cooked before this has no view model on those maps: cook it
  again. The 0.7.1 app reads a new pack as it reads an older one. A model the
  game itself lacks leaves the weapon without a view model,
  as on PC; the cooker names it, and `--check` lists the hunts.
- **Variant skins.** Models that differ by their texture alone have the same
  stripped `.CAR` and sounds (`C2RS/SND/M/`), and the pack stores those bytes
  once, each model's entries pointing at them; textures stay per model. In
  `INFO.TXT`, `skin.m:KEY = BODY` names each model's body, and
  `body.m:BODY = HEAP,SOUNDS` gives the body's main memory and the linear
  memory of its sounds (KiB). The app reads `skin.m:` and loads a body's
  `.CAR` (with its animations) and sound clips once for all its skins.
  `cost.*` and `heap.*` are still per model. The plan charges a body once:
  each further skin takes only its texture and its own world mesh, the mesh
  bounded from `inst.*` (`c2-3ds/src/skin_cost.rs`).
- **Aquatic animals** (fish, sea animals and waders of Modder's Edition
  rules without a menu slot) come last, the cheapest species first, at most
  two of a species and four in all, on areas with water. Each is put in the
  closest water of its kind at least 200 m from the hunter, and one left
  more than 400 m behind is put back the same way unless no water is closer.
- `c2-cook --plan PACK.c2pk` prints the plan for every area of a pack (one
  pick, and the three costliest picks and weapons) without a console. Under
  each, a `skins` line per picked species counts the skins that plan loads and
  names the model keys of the others, for example
  `Rex: 2 of 3 loaded, dropped REX_C`. The figures are for file order, as in
  the menu; a hunt's seed changes which skin loads first, so which are dropped
  (and, where their sizes differ, how many) can vary. A refused or unplanned
  hunt has no `skins` line.
- An area's sound used for several slots is packed and loaded once.
- Packs carry the `.RSC`/`.CAR` without textures or sounds. The app reads
  one light map from the `.MAP` and frees the rest of what only the PC uses
  after loading.
- Vanilla, o3ds: pack 136 MiB. Loading peak 23 MiB in every area. Linear
  for a hunt with 2 animals and 2 weapons: 12 to 17.5 MiB, mostly sounds
  (the area's ambience, and every ambient animal's).
- **Hardware (2026-10-18)**: Old 3DS / Old 2DS, single-area o3ds
  pack: loads, ~58 fps, heap 15.1 MiB in use while hunting.
- Out of memory shows a message (press START) instead of crashing.
- What each tested game and mod can do on the Old 3DS (memory, survival,
  what `c2-cook --check` reports): [3ds-ver/README.md](../3ds-ver/README.md#tested-games-and-mods).

## Sound
Sounds play on the DSP, which needs the console's DSP firmware dump at
`sdmc:/3ds/dspfirm.cdc`. Most homebrew setups have it; if not, run the
**DSP1** homebrew app once. Without it the game runs silently and says so
on the bottom screen. In Azahar, any file at that path works (it emulates
the DSP).

The cooker writes every sound as 16-bit mono at 22050 Hz: the animals',
weapons' and ship's `.CAR` sounds, each area's random and ambient sounds
(`C2RS/SND/AREAn/`), steps, screams and calls. A hunt loads its area's,
its loaded animals' and carried weapons' sounds, and the targets' calls. Which
event plays what, and at what left/right level, is `c2_core::sound`, shared
with the PC. 16 voices as the original, plus two channels to crossfade the
ambience and one for the ship's engine.

## Not yet (M7)
Stereo 3D, an Old 3DS performance pass.
