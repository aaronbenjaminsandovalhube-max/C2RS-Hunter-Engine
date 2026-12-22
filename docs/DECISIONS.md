# Decisions and deviations

The decision log is split by topic. Each topic has a folder under [decisions/](decisions/), with one file per half-month
(days 1 to 15 and 16 to 31). Within each file, entries are newest first. The entries are unchanged from the former
single log.

| Folder | Covers |
|---|---|
| [rendering](decisions/rendering/) | RT MODE, Overhauled graphics, shadows, water, fog, textures as drawn, the rendering stability stages |
| [gameplay](decisions/gameplay/) | Hunting, dinosaur behaviour, predation, missions, survival, weapons, balance |
| [content](decisions/content/) | File formats, recipes, mod packaging, species registry and variants, add-ons, map groups, map rules |
| [interface](decisions/interface/) | The launcher, the DHC OS and Advanced DHC OS menus, Field Guide, settings, touch layouts |
| [platforms](decisions/platforms/) | 3DS, Wii U, Android and phone builds, the consoles, the headset, GPU drivers |
| [multiplayer](decisions/multiplayer/) | Multiplayer work, network play, held weapons seen by other players, LAN transfer |
| [project](decisions/project/) | Regression tests and captures, benchmarks, parity tooling, CI, releases, policy |

## Finding an entry

Search the folders with `grep -rn "<words>" docs/decisions/`. Entries are headed `## YYYY-MM-DD - Title`. A few older
entries are headed by their identifier instead (for example `C5-C` or `D57`).

## Recording a decision

Add the entry to the top of the file for its topic and date. If the half-month has no file yet, create one with the
same header as its neighbours (`# Decisions: <Topic>, <period>`). Use the `## YYYY-MM-DD - Title` heading.
