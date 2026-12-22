# Benchmark

A scripted run that reports frame rates for the player's own video settings. PC and Android only; the 3DS and
Wii U builds have their own `benchmark.txt` install (unrelated).

## Running it

- **In the game:** Settings, Video: the *Benchmark* heading with two rows, **1 minute fast pass** and
  **5 minute full pass**. Press a row twice to start. The DHC OS terminal lists the same rows on its *DHC OS* tab
  (its Video tab has no room). Not offered over a hunt. Escape (Back on Android) stops the run and keeps nothing.
- **Command line (PC):** `c2-pc benchmark GAME_DIR [--pass fast|full] [--maps 1,3,5] [--seconds N] [--shots-only]
  [--window] [--out DIR] [--size WxH]`. Without `--window` it runs offscreen with a fixed 1/60 s simulation step, so
  the walk and the animals are identical on every run; the frame times are the machine's. `--window` runs the
  same scene as the settings row does, with the results screen at the end. `--shots-only` shortens the segments
  and writes only the screenshots.

## What it runs

| Pass | Maps | Segments | Length |
|---|---|---|---|
| 1 minute fast pass | the first of the list | day, dawn, night | one 5 s warm-up, then 20 s each: 65 s of play |
| 5 minute full pass | Areas 1, 3 and 5 | day, dawn, night on each | 5 s warm-up and 20 s each: 225 s of play plus nine loads |

Areas 1, 3 and 5 of the stock game; if the install lacks any, the first three `AREAn.MAP` present stand in (recorded in
the result). Dawn is the game's `Dusk`; the clock does not move within a segment. With Overhauled graphics off, each
segment is simply that time of day. With Overhauled graphics on, each segment runs a day cycle frozen at its time (noon,
dawn stop, midnight), so Overhauled graphics' sun and moon arc, shadows and fog are the same on every run.

Each segment loads the hunt with one fixed seed, the HUD and weapon hidden, and the player's current settings. The
hunter walks an out-and-back route over level, dry ground from the landing (his own movement and collision do the
walking). Seven animals are placed 15-55 cells ahead; the ones out of the view cone are put back ahead of him every
8 s, because a walking hunter leaves still or fleeing animals behind. They run their normal AI. Predators are left
out so the hunter is not killed mid-run.

PC presents without vsync during the run; Android stays at the display's rate and the report says *capped*. A
window's frame time is present to present.

## What it reports

`summary.txt` (and the results screen): the score (mean of the segments' average fps), the worst 1% low, the drift
over the last map (last segment against the first on that map: heat and throttling), a table per segment (average,
median, 1% low, 0.1% low, stutters, and GPU ms where the adapter reports timestamps), and the video settings
measured. `result.json` carries the same plus frame, update, draw-recording and GPU time statistics, the animals
in view and the walk's distance. Screenshots (`bench-areaN-time.png`, no overlays) are taken mid-segment, for
looking, not comparing: they are not bit-exact across GPUs.

Results go to `benchmarks/bench-<time>/` in the game's data folder; nothing is overwritten. The files carry generic
labels (backend, "discrete GPU", resolution, OS family), never an adapter name, so the summary can be shared as it
is. On Android the results screen has a **Share** button (the share sheet, with the summary text).

Runs are comparable only with the same settings and resolution; the settings are printed for that reason. Overhauled
graphics' setting and tier are printed (`on, Standard (clock frozen per segment)`, `off`, or
`on, but not run on this backend`), and `system.overhauled_graphics` carries the same text. The summary's *Clock*
section and each segment's `clock` field in `result.json` say how the day was kept: `static` (Overhauled graphics off)
or `frozen at day|dawn|night` (Overhauled graphics on). Overhauled graphics on and off runs measure different frames
(Overhauled graphics' lighting costs time, and the plain game's static light is not the frozen RT light), so compare
like with like.
