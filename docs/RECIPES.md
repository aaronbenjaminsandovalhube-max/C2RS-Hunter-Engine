# Recipes

A recipe is a `.toml` file describing one modded game: which base game it needs, which downloads go on it and
how it is set up. It holds credits, links, file hashes and settings, never game or mod files. Everyone who
uses it supplies their own downloads.

This page is the reference for the file format. Each feature's behaviour is in [MODDING.md](MODDING.md); the
settings that change a hunt, and what Play Vanilla keeps, are in [RECIPE-SETTINGS.md](RECIPE-SETTINGS.md).

## Contents

1. [Two ways to make one](#two-ways-to-make-one)
2. [A minimal recipe](#a-minimal-recipe)
3. [File hashes](#file-hashes)
4. [Finding downloads](#finding-downloads)
5. [Finding names and IDs](#finding-names-and-ids)
6. [Loading rules](#loading-rules)
7. [Files: keys](#files-keys)
8. [Settings: keys](#settings-keys)
9. [Which tool applies what](#which-tool-applies-what)
10. [What the launcher writes](#what-the-launcher-writes)
11. [Errors and fixes](#errors-and-fixes)
12. [A complete example](#a-complete-example)
13. [Newer than the last release](#newer-than-the-last-release)

## Two ways to make one

- **Launcher (no hand editing):** New instance, choose the game, add folders, Save, then **Export**. The
  launcher hashes the files and writes the recipe.
- **Command line:** `c2-pc recipe new`, then edit the file.

```sh
c2-pc recipe new "downloads/Raptor Pack" --base PATH/TO/GAME --id my-pack --out recipes/my-pack.toml
c2-pc recipe verify recipes/my-pack.toml --base PATH/TO/GAME --mods downloads
c2-pc recipe build  recipes/my-pack.toml --base PATH/TO/GAME --mods downloads --out my-pack-game
```

`recipe new` leaves `credit` and `url` empty unless the mod has a `mod.toml` naming them: fill them in. The
validator and CI refuse a recipe without them. It sets `base = "c2-vanilla"` unless you give `--base-id`. `--overlay DIR` and `--standalone DIR` pin
those folders whole.

`verify` checks the base game and the file hashes, then makes the game in memory as `build` does and stops at
anything `build` refuses: an id in `load_order` that no mod has, a missing patch file, a weapon restriction
naming no weapon, custom rarity that does not total 100. A recipe that passes `verify` builds. It prints the
warnings of the load (unknown keys); the build's own setting warnings appear only when you build. For a recipe
with standalones, `verify` combines them in a scratch folder under the data folder and removes it.

## A minimal recipe

```toml
[recipe]
id = "my-pack"                 # required to play; saves are kept under it
name = "My pack"
base = "c2-vanilla"            # bases/c2-vanilla.toml; omit to allow any game

[[mods]]
id = "example-raptors"         # also matches a folder named "Example Raptors"
credit = "Original Author"     # credit and url are required; folder is optional
url = "https://example.com/mod-page"

[mods.files]                   # belongs to the [[mods]] above
"HUNTDAT/VELO2.CAR" = "sha256:0000000000000000000000000000000000000000000000000000000000000000"
```

Save it in `recipes/` (or any folder under it): `base` is looked up in a `bases/` folder beside the recipe or
above it. Changing `id` later starts a new set of saves.

Every file an add-on needs must be listed. An entry with no files installs nothing, without a warning.

## File hashes

A hash is `sha256:` followed by 64 hexadecimal digits, either case. Without the prefix every file reads as
"different". Paths use `/` and start at the folder that holds the mod's `HUNTDAT` (for a loose add-on,
`loose = true`, at the add-on's own folder). Path matching ignores case.

Linux, from the mod's folder, prints ready-made lines:

```sh
find HUNTDAT -type f -exec sha256sum {} + | sed -E 's/^([0-9a-f]{64})  (.*)$/"\2" = "sha256:\1"/'
```

macOS: `shasum -a 256 FILE`. Windows PowerShell: `Get-FileHash -Algorithm SHA256 FILE`. Add the `sha256:`
prefix yourself.

## Finding downloads

`--mods DIR` searches a downloads folder up to four folders down (`.zip` files too, for add-ons only).
`--mods ID=FOLDER` names the folder of one entry, so nothing else is searched. Repeat the flag as needed. A
recipe with any entry needs at least one `--mods`. An entry is found by its `folder` hint, a folder named like
its id, or the folder whose files match the most hashes.

An add-on is installed from its listed files only. An overlay or standalone game is used as a whole folder;
the listed files are the ones checked.

## Finding names and IDs

| You need | Where it is |
|---|---|
| area, animal and weapon names, with `#2` for repeats | `c2-pc balance BUILT_GAME` |
| species, variant and model IDs | `HUNTDAT/SPECIES.TOML` in a built game, or the output of `c2-pc recipe preview` |
| base ids | the file names in `recipes/bases/` |
| standalone ids (`game`, `menu = "game:..."`) | the `id` of the `[[standalones]]` entry |
| a weapon model's hash | the `model` lines of `c2-pc hands` ([MODDING.md](MODDING.md#weapon-hands-_handstxt)) |

`c2-pc balance` prints `[[animals]]`, `[[weapons]]` and `[[areas]]`. In a recipe write them as
`[[settings.balance.animals]]` and so on, with `start` under `[settings.balance]`. `#2` names the second of
two same-named entries; it works in balance, weapon restrictions, `rules.hidden`, `rules.secrets`, DHC islands
and map groups. Other sections match the plain name, so one entry covers every animal of that name.

## Loading rules

- Every top-level table is optional; an empty file parses. The launcher needs `[recipe]`. `c2-pc play` needs a
  non-empty `[recipe] id` of at most 100 bytes.
- `schema`: missing means 1; 0 or above 3 is refused. Write the oldest that holds the content: 3 for a lock on
  blood or the death animation; 2 for species scores, rarity, cross-mod links, merges, or a skin placed in
  another mod's species, left unused or given its own entry from a template; otherwise 1. A recipe with a
  newer schema than the build supports is refused with both numbers named. A recipe that uses a feature of a
  higher schema but declares a lower one still loads, and an older launcher drops what it does not know on
  its next save.
- Unknown keys load with a warning that names the key, except in `[[variants]]`, which refuses them. A key
  after `[[...]]` belongs to that entry. Capability names are map keys: unknown ones are reported by the
  settings check. Balance files given to `--balance` drop unknown keys silently.
- Enumerated values reject other spellings (`pictures` and `tuning` values, `registry`, `policy`,
  `legacy_confirm`, `guide`, skin `entry`, identity `menu`, radar `dot`: `"none"` or `"#rrggbb"`). Free strings (`menu`, `priority`, `diet`,
  `contain`, `time`, `shape`, `discovery`, `reaction`, `archetype`, `reset`) fall back to a default or drop
  the entry.
- `[missions]` at the top level is reserved: accepted, reported and ignored. Write
  `[[settings.world.missions]]`.
- A setting that needs `enabled = true` does nothing without it; the build warns for most, including
  `[[settings.dhc.map_groups]]` without `[settings.dhc] enabled`.
- Strings default to empty, lists and maps to empty, booleans to false, optional values to unset.

## Files: keys

| Key | Meaning |
|---|---|
| `recipe.id` | instance identity and save folder; non-empty, at most 100 bytes to play |
| `recipe.name`, `version` | display name; your own free-text version, never compared |
| `recipe.schema` | file format, see above |
| `recipe.base` | base id: `bases/<id>.toml` lists the expected game files; empty allows any game |
| `recipe.skip.areas`, `huntables`, `weapons` | base game parts left out, numbered from 1 ([MODDING.md](MODDING.md#standalone-games)); refused together with `[[variants]]` |
| `[[mods]]` | add-ons, installed from their listed files |
| `[[overlays]]` | a release copied over the base game as a whole folder (the Modder's Edition) |
| `[[standalones]]` | whole games combined beside the base |
| entry `id` | unique; the `ID=FOLDER` form needs no `/` |
| entry `credit`, `url` | required: the author and an `https://` download page, shown by the launcher and `verify`. Placeholders ("to fill in") count as missing. Only an entry made from your own APK uses `url = "none: ..."` (with a credit) |
| entry `folder` | optional folder-name hint |
| entry `loose` | add-ons only: the files sit at the add-on's own folder |
| entry `files` | map of path to `sha256:<hex>` |
| entry `skip` | `{ areas, huntables, weapons }`; read for standalones only |
| `combine.ambients` | `tied` (default) or `random` |
| `load_order.order` | add-on ids; once non-empty it must list every id once |
| `[[resolve]]` `path` or `entry`, `winner` | which source wins a conflicting file or `_RES.TXT` entry (`entry = "characters:Name"`); `path` wins if both are given |
| `[[patches]]` `target`, `patch` | a unified diff applied after merging; `target` is relative to `HUNTDAT/`, `patch` a file in the recipe's folder |
| `[[variants]]` | variant cards; `id`, `menu_owner`, `members` required ([EXPANSION.md](EXPANSION.md)) |

Base files `bases/<id>.toml` hold `[base] id, note, credit, url, apk` and `[files]`, and need files or `apk`.
A base of a downloadable mod or standalone game needs `credit` and `url` too; the stock bases (`c2-vanilla`,
`ice-age` and the two APK bases) have no download page and may omit them.
`c2-pc recipe base --base GAME --id ID` writes one.

Every entry needs a non-empty `id` that no other add-on, overlay or standalone uses (case ignored) and at least
one file. A recipe with an unnamed or repeated id, or an entry without files, does not load.

## Settings: keys

Defaults are in the table when they are not the empty value. Each feature's behaviour and its example are on
the linked page.

| Section | Keys |
|---|---|
| `[settings]` | `menu` (`mod`, `original`, `ice-age`, `mobile`, `game:<id>`), `offer_survival`, `mobile_card_layout`, `three_ds_target` (`o3ds`, `n3ds`), `ice_age_title`, `advanced_dhc_ui` |
| `[settings.pictures]`, `[settings.tuning]` | `auto`, `pc` or `mobile` for `scope`, `weapons`, `animals` (pictures) and `shotgun`, `scoring`, `animals` (tuning) |
| `[settings.balance]` | `start`, `[[areas]]` `name price`, `[[animals]]` `name price score health`, `[[weapons]]` `name price power prec rate shots` ([balance files](MODDING.md#balance-files)) |
| `[[settings.weapon_restrictions]]` | `name`, `allow_tranq`, `allow_trophy` ([MODDING.md](MODDING.md#weapon-restrictions)) |
| `[[settings.hands]]` | `model`, `note`, `keep_all`, `drop_owners`, `keep_owners`, `drop_pieces`, `keep_pieces` ([MODDING.md](MODDING.md#weapon-hands-_handstxt)) |
| `[settings.rules]` | `times`, `hidden`, `scuba_gear`, `advanced_dhc_ui`; `.locks` `dynamic_time advanced_observer multi_ammo mobile_radar teleport all_huntable secret_radar blood death_animation` (booleans), `secret_dinos` (0-255), `survival_budget`; `.survival` `waves` (`budget`, `scripted`) `animals` (`both`, `vanilla`, `modded`) `hardcore`; `[[.areas]]` `area max_huntable`; `[[.secrets]]` `animal count areas` ([MODDING.md](MODDING.md#instance-rules-times-of-day-locked-settings-spawn-rules)) |
| `[settings.predation]` | `enabled`, `carnivore_fights`, `priority` (`hunter`, `prey`, `custom`), `apex` or `chain` (`chain` wins), `[[animals]]` `name diet scavenger defensive prefers_hunter` ([MODDING.md](MODDING.md#predation-carnivores-hunt-herbivores)) |
| `[settings.flee]` | `enabled`, `max_distance` (4-200; 24), `max_duration` (2-300; 20), `chase_extension` (0-120; 10), `retrigger_lockout` (0-60; 4), `[[animals]]` `name` plus the four ([MODDING.md](MODDING.md#flee-limits-bounded-fleeing)) |
| `[settings.behavior]` | `enabled`, `awareness` (`enabled suspicion investigate_after search`), `[[animals]]` `name archetype capabilities friends foes juveniles juvenile_scale senses hunter` ([MODDING.md](MODDING.md#advanced-dinosaur-behavior-and-ai)) |
| `[settings.hunt]` | `enabled`, `no_night_vision`, `no_radar`, `no_cover_scent`, `max_firearms` (0-32), `ammo_drops` (0-32), `hesitation_s` (1-600; unset or 0 is off), `back_angle` (30-170; 90), `extraction` (`arrive_s hover_s cooldown_s min_distance`; the table enables it), `experimental_knife`, `knife.dodge`, `second_predator` (`window_s min_price`), `[[predators]]` `name reaction` ([HARDCORE-HUNT.md](HARDCORE-HUNT.md)) |
| `[settings.dhc]` | `enabled` (needed), `discovery`, `licence_cost` (0-100000; 200), `other_maps_color`, `[[animals]]`, `[[islands]]` `area animals weapons equipment times`, `[[map_groups]]` `name color game maps animals weapons game_animals` ([MODDING.md](MODDING.md#dhc-os-terminal-rules)) |
| `[settings.world]` | `enabled`, `min_extraction_gap` (0-1), `[[zones]]`, `[[spawns]]`, `[[extractions]]`, `[[areas]]` (`fixed_start`, `fixed_exit`: built; multiplayer hunts and missions read them, regular and hardcore hunts do not), `[[missions]]`, `[settings.world.ecosystem]` ([MODDING.md](MODDING.md#map-rules-zones-player-starts-and-extraction-points)) |
| `[settings.species]` | `registry` (`active` default, `shadow`, `off`), `[[skin]]`, `[[merge]]`, `[[rebind]]`, `[[dismiss]]`, `[[identity]]`, `[[score]]`, `[[rarity]]`, `[[link]]`, `[[class]]`, `[[radar]]` `id dot always same_color`; `confirm`, `reject` and `legacy_confirm` are legacy ([SPECIES-VARIANTS.md](SPECIES-VARIANTS.md), [MODDING.md](MODDING.md#the-variant-manager)) |

Entries that do nothing without a switch: `[[settings.hunt.*]]` and the knife without their enabling keys;
`[settings.world.ecosystem]` and missions without `[settings.world] enabled`; `hesitation_s` omitted means no
hesitation and `back_angle` is unused; `[settings.pictures] bullets` is read by nothing.

## Which tool applies what

| Setting | Launcher | `c2-pc` `play`, `recipe build` | `c2-cook --recipe` |
|---|---|---|---|
| `[settings.balance]` | applied | ignored; `play --balance FILE` | ignored; `--balance FILE` |
| `menu`, `offer_survival` | applied | ignored; `--offer-survival` | ignored; `--offer-survival` |
| `[settings.pictures]`, `[settings.tuning]` | applied | ignored | ignored |
| `[[settings.weapon_restrictions]]` | applied | applied | applied |
| `[[settings.hands]]` | PC, Android | applied | not written; consoles do not read them |
| `[settings.species]` | applied | applied | applied (registry on; not for standalones) |
| `[settings.behavior]` | PC, Android | applied | not written |

`recipe build --balance FILE` is refused. `c2-cook --recipe` applies weapon restrictions and species answers
(identities, scores, radar dots, skins, links, Field Guide classes) as `c2-pc` does, for a recipe without
standalones, and refuses the same wrong answers (rarity not totalling 100). A recipe with standalones is merged
by `c2-pc` first (`c2-pc recipe build`, then `c2-cook --game`).

Opening a recipe in the launcher replaces `offer_survival`, `[settings.rules.survival]`,
`locks.survival_budget`, `advanced_dhc_ui`, `pictures`, `tuning` and balance with the recipe's values, unset meaning off, automatic or empty. An unset `menu`, `three_ds_target` or
`ice_age_title` keeps the previous choice.

## What the launcher writes

| Part | Launcher | By hand only |
|---|---|---|
| `[recipe]`, entries, hashes, `[load_order]`, `[combine]`, parts left out | Base game, Add-ons and Advanced pages | |
| menu, survival (switch, `[settings.rules.survival]`, `survival_budget`), console choices, `pictures`, `tuning` | Base game, Balance and Build pages | |
| balance | Balance page | |
| rules, locks, restrictions, hands, predation, flee, behaviour, hunt, DHC, world, missions | Advanced page | hunter `time` and `reset`; time-of-day animal caps, allow lists and weights; world `areas` |
| species answers | Add-ons page, Variant manager | |
| `[[resolve]]`, `[[patches]]` | | yes |

Saving keeps comments and order. Keys the build does not know are removed. The launcher lists only recipes
that have a `[recipe]` table and load. A recipe that fails to load is left off the grid and named in red above
it with the reason; importing the recipe, or dropping the file on the window, shows the same error.

## Errors and fixes

| Message or symptom | Fix |
|---|---|
| `Not shown: FILE does not load` on the home screen | Fix what the reason names (it is the load error) and press Refresh |
| `lists no files` or `is used by more than one entry` | Give every add-on, overlay and standalone its own id and its files |
| `TOML parse error ... duplicate key` | A table such as `[settings.rules]` appears twice. Merge them |
| `unknown key '...' ignored` | Check the spelling and which table the line sits in: a key after `[[...]]` belongs to that entry |
| `missing field 'name'` (or `weights`) | The entry needs that key |
| `invalid type: integer, expected a string` | Quote it: `version = "1"` |
| `hash list bases/X.toml not found beside the recipe` | Move the recipe under `recipes/`, add the hash list (`recipe base`), or remove `base` |
| `The game isn't recipe 'X''s base` | Choose the game itself, without overlays copied into it; `--accept-base` for another version |
| `different FILE` under a mod | Another release or an edited file; or the hash lacks `sha256:` |
| `--mods DIR is required` | Say where the downloads are |
| `Overlay 'X' ... doesn't match` | Use the named release, or `--mods X=FOLDER --accept-overlay X` |
| `load_order names unknown mod` or `is missing from load_order` | List every add-on id once, or remove `[load_order]` |
| `a [[resolve]] needs 'path' or 'entry'` | Add one: `entry = "characters:Name"` |
| `[recipe] schema = N is newer than this build reads` | Update the apps |
| `must name a file inside the recipe's folder` | Put the patch beside the recipe; no `..` or absolute path |
| `Instance ID must be 1-100 bytes` | Set `[recipe] id` |
| A weapon restriction stops the build | The name matches no weapon; use `Pistol #2` for a second weapon of that name |
| A setting has no effect | Check its `enabled` key, the build warnings, and which tool applies it |

## A complete example

Every ID, name and hash is a placeholder. Take only the tables you need. The file loads without warnings, and
a test keeps it that way.

```toml
[recipe]
id = "my-pack"
name = "My pack"
version = "1.0"                # free text, never compared
schema = 3                     # needed here: blood and death_animation locks
base = "c2-vanilla"

[recipe.skip]                  # base game parts left out, numbered from 1
areas = [2]
huntables = [9]
weapons = [1]

[[overlays]]                   # copied over the base game
id = "modders-edition"
credit = "Author"
url = "https://example.com/me"
[overlays.files]
"HUNTDAT/_RES.TXT" = "sha256:0000000000000000000000000000000000000000000000000000000000000000"

[[standalones]]                # a whole game combined beside the base
id = "other-game"
credit = "Author"
url = "https://example.com/game"
skip = { areas = [2], huntables = [1] }
[standalones.files]
"HUNTDAT/_RES.TXT" = "sha256:0000000000000000000000000000000000000000000000000000000000000000"

[combine]
ambients = "tied"              # or "random"

[[mods]]
id = "example-raptors"
credit = "Original Author"
url = "https://example.com/raptors"
folder = "Raptor Pack v2"      # optional folder-name hint
[mods.files]
"HUNTDAT/VELO2.CAR" = "sha256:0000000000000000000000000000000000000000000000000000000000000000"

[[mods]]
id = "example-textures"
credit = "Other Author"
url = "https://example.com/textures"
loose = true                   # paths start at the add-on's folder
[mods.files]
"MENU/MENUM.TGA" = "sha256:0000000000000000000000000000000000000000000000000000000000000000"

[load_order]
order = ["example-textures", "example-raptors"]

[[resolve]]                    # this mod's copy of the file wins
path = "HUNTDAT/MENU/MENUM.TGA"
winner = "example-textures"

[[resolve]]                    # this mod's change to the entry wins
entry = "characters:Velociraptor"
winner = "example-raptors"

[[patches]]                    # unified diff in the recipe's folder
target = "_RES.TXT"
patch = "patches/my-pack/balance.patch"

[settings]
menu = "mod"                   # mod, original, ice-age, mobile, game:<standalone id>
offer_survival = true
three_ds_target = "o3ds"       # or n3ds

[settings.balance]
start = 500
[[settings.balance.animals]]
name = "Velociraptor"
price = 40
score = 12
[[settings.balance.weapons]]
name = "Shotgun"
price = 80
shots = 6

[[settings.weapon_restrictions]]
name = "Shotgun"
allow_tranq = false

[settings.rules]
times = ["dawn", "day"]
hidden = ["T-Rex"]

[settings.rules.locks]
blood = false
death_animation = false
secret_dinos = 4

[[settings.rules.areas]]
area = "Vengar Peninsula"
max_huntable = 3

[[settings.rules.secrets]]
animal = "T-Rex"
count = 1
areas = ["Vengar Peninsula"]

[settings.predation]
enabled = true
chain = ["T-Rex", "Spinosaurus", "Velociraptor"]

[settings.flee]
enabled = true
max_distance = 24

[settings.behavior]
enabled = true
[[settings.behavior.animals]]
name = "Velociraptor"
archetype = "pack_hunter"
senses = { sight = 1.2, smell_range = 30 }

[settings.hunt]
enabled = true
max_firearms = 2
hesitation_s = 10
extraction = { arrive_s = 5, hover_s = 30 }

[settings.dhc]
enabled = true
[[settings.dhc.map_groups]]
name = "Other game"
game = "other-game"
game_animals = true

[settings.world]
enabled = true
[[settings.world.zones]]
id = "marsh"
area = "Vengar Peninsula"
shape = "circle"
center = [512.0, 300.5]
radius = 40.0
[[settings.world.spawns]]
id = "beach"
area = "Vengar Peninsula"
at = [100.0, 200.0]
[[settings.world.extractions]]
id = "pad"
area = "Vengar Peninsula"
at = [900.0, 900.0]
[settings.world.ecosystem]
enabled = true
[[settings.world.ecosystem.zones]]
zone = "marsh"
no_spawn = true

[[settings.species.radar]]     # a species ID: every skin in its default skin's radar colour
id = "example-raptors:menu:velociraptor"
same_color = true
[[settings.species.radar]]     # a skin's variant ID: its own dot
id = "example-raptors:velo2.car"
dot = "#f064f0"                # or "none"
```

## Newer than the last release

The guides describe the current source. These behaviours are new in v0.8.6; v0.8.4 and earlier builds behave as in the right column:

| Behaviour | Older build |
|---|---|
| Blood and death animation locks, schema 3 | refuses the recipe |
| `--accept-overlay`, **Use this folder anyway** | no override |
| Cooker base check, `--accept-base` in `c2-cook` | no check, flag rejected |
| The base check ignores overlays; `recipe base` refuses `--overlay` | an overlay counts as differences |
| VR reads pinned overlays and locks | not read |
| Field Guide class (`[[settings.species.class]]`) | unknown key, ignored |
| Radar answers (`[[settings.species.radar]]`), including `same_color` | unknown key, ignored |
| `Name #2` in menu order in every menu | menus differ |
| Hidden World items leave every menu | shown as restricted |
| An emptied menu entry is hidden | stays listed |
| Unsafe recipe paths refused | narrower rules |
| `verify` stops at what `build` refuses; empty `files` and repeated ids refused; `c2-cook --recipe` applies restrictions and species answers; the launcher names a recipe it cannot load | each is passed silently |

New in v0.9.0; v0.8.6 and earlier builds behave as in the right column:

| Behaviour | Older build |
|---|---|
| A UI-only APK overlay (`c2-pc mobile-ui`; marker `HUNTDAT/MOBILE/phone-ui.txt`, no `_RES.TXT`) as a pinned overlay, every file pinned and an unlisted file refused | an overlay with no `_RES.TXT` is not found |
