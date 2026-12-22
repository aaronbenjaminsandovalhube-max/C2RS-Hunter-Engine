# Recipe settings and Play Vanilla

This document lists every setting that can change how a hunt plays: the
recipe's fields (`recipes/*.toml`) and the player's settings (`c2rs.cfg`).
For each one it states what **Play Vanilla** (classic mode) does with it.

Play Vanilla plays an instance's game (its base, overlays, standalones and
add-ons, with its prices and menu) without the enhanced rules. It does not
change the recipe file, the player's settings file or the enhanced pack, and
it uses the same saves as the enhanced game. The reasons are in
[DECISIONS.md](DECISIONS.md) ("Play Vanilla: a classic session of an
instance").

Treatments:

- **Kept**: the classic build or session uses the value as the recipe or the
  player set it.
- **Off**: the classic build leaves it out, or the classic session reads the
  built-in default (the original game's behaviour). Nothing is written back.

## Recipe fields

| Field | What it is | Play Vanilla |
|---|---|---|
| `[recipe] id` | instance identity; also the save instance | Kept |
| `[recipe] name`, `version` | display name; the author's free-text version (never compared) | Kept |
| `[recipe] schema` | recipe file format version (phase 1) | Kept |
| `[recipe] base` | expected base game | Kept |
| `[recipe.skip]` | base game areas, huntables and weapons left out | Kept |
| `[[overlays]]`, `[[standalones]]`, `[combine]` | releases and games combined with the base | Kept |
| `[[mods]]`, `[load_order]`, `[[resolve]]`, `[[patches]]` | add-ons, their order and conflict choices | Kept |
| `[[variants]]` | skin and character variants sharing a menu slot | Kept |
| `[settings] menu`, `mobile_card_layout` | which menu screens and layout | Kept |
| `[settings.pictures]`, `[settings.tuning]` | PC or phone pictures and game rules | Kept |
| `[settings] offer_survival`, `advanced_dhc_ui` | survival offered in the hunt menu; the Advanced DHC OS UI always on | Kept |
| `[settings.rules.survival] waves`, `animals`; `[settings.rules.locks] survival_budget` | Modded and Hardcore survival's wave source and animals; survival's starting budget (the launcher's Game modes) | Kept |
| `[settings.rules.survival] hardcore` | Hardcore survival offered | **Off** (no `survival_hardcore` line) |
| `[[settings.hands]]` | weapon hand rules (PC and Android) | Kept |
| `[settings] three_ds_target`, `ice_age_title` | console build options | Kept (not used on PC) |
| `[settings.balance]` | prices, base scores, starting points | Kept |
| `[[settings.weapon_restrictions]]` | per-weapon ammo and trophy eligibility | Kept |
| `[settings.rules] times` | times of day offered | Kept |
| `[settings.rules] hidden` | animals kept off the hunt menu | Kept |
| `[settings.species]` | the species registry: `registry` (active by default; shadow, off), skin placements (`[[skin]]`) and merges, rebinds, menu identity corrections, species scores, custom rarity and cross-mod links, Field Guide classes (`[[class]]`, D63), the `version`/`reviewed` markers and `legacy_confirm` ([SPECIES-VARIANTS.md](SPECIES-VARIANTS.md) §8.9-§8.26, D40-D54) | Kept (both record kills the same way; scores are kept as Balance's are) |
| `[settings.rules] scuba_gear` | scuba gear offered on the gear list (new equipment) | **Off** (no `scuba` line) |
| `[settings.predation]` | Advanced Dinosaur Behavior and AI: carnivores hunt herbivores | **Off** (no `_PREDATION.TXT`) |
| `[settings.flee]` | custom bounded-flee limits | **Off** (no `_FLEE.TXT`) |
| `[settings.behavior]` | Advanced Dinosaur Behavior and AI: awareness ([MODDING.md](MODDING.md#awareness-suspicion-investigating-searching)) | **Off** (no `_BEHAVIOR.TXT`) |
| `[settings.hunt]` | hardcore hunt ruleset, a separate DHC OS entry ([HARDCORE-HUNT.md](HARDCORE-HUNT.md)); its knife is experimental and needs `experimental_knife = true` as well | **Off** (no `hunt` lines in `_RULES.TXT`) |
| `[settings.dhc]` | DHC OS terminal rules: discovery, licence costs, island allow-lists, map groups (Worlds) and their exclusive animals and weapons ([MODDING.md](MODDING.md#dhc-os-terminal-rules)) | **Off** (no `_DHC.TXT`; the terminal never shows) |
| `[settings.world]` | zones, player starts and extraction points on the maps ([MODDING.md](MODDING.md#map-rules-zones-player-starts-and-extraction-points)) | **Off** (no `_WORLD.TXT`) |
| `[settings.world.ecosystem]` | which animals appear in which zone, caps and containment ([MODDING.md](MODDING.md#spawn-ecosystem)) | **Off** (no `eco` lines in `_WORLD.TXT`) |
| `[[settings.world.missions]]` | fixed challenges, easy or hard, on those points ([MODDING.md](MODDING.md#missions)) | **Off** (with `[settings.world]`) |
| `[settings.world.mission_rules]` | unlock, price, trophy, escape and colour rules on every mission | Hard after easy, hard price 200, easy free, trophies per mission, leaving early fails |
| `[[settings.rules.areas]]` | per-area huntable caps | **Off** |
| `[[settings.rules.secrets]]` | secret animals spawned per area | **Off** |
| `[settings.rules.locks]` | settings the instance fixes | **Off**, except `blood` and `death_animation`, which are **Kept** (see below) |

The classic `_RULES.TXT` holds only `times`, `hidden`, `advanced_dhc_ui`, the survival wave source and
animals, and the `blood`, `death_animation` and `survival_budget` locks, in the existing format. When none of them is set, the
classic pack has no `_RULES.TXT`.

The other locks are dropped. A lock that forces an enhanced feature on
(`dynamic_time`, `advanced_observer`, `multi_ammo`, `teleport`,
`all_huntable` set to true) is listed among the recipe's advanced sections.
The survival budget is kept: it is the launcher's survival setup and has no in-game setting to fall back
on. The others (`mobile_radar`, `secret_dinos`, `secret_radar`, or a feature forced off) do not make a
game enhanced; in a classic session the player's
own value applies to the settings they name, or the default where the table
below says **Off**.

## Player settings (`c2rs.cfg`)

| Key | Default | What it is | Play Vanilla |
|---|---|---|---|
| `render_distance` | 0 | render distance slider | Kept |
| `fog` | 0 | original view range and fog | Kept |
| `blood` | 1 | blood sprays and trails | Kept (an instance lock still applies) |
| `death_animation` | 1 | death camera | Kept (an instance lock still applies) |
| `model_distance` | 0 | model/sprite switch distance | Kept |
| `map_heading` | 0 | map shows the hunter's heading | Kept |
| `map_mobile` | 0 | mobile map style | Kept |
| `button_hints` | 0 | button hints | Kept |
| `high_end_view` | 0 | far ground levels, object fades | Kept |
| `pretty_underwater` | 1 | underwater fog and tint | Kept |
| `original_underwater_fog` | 0 | the original's depth-based underwater fog | Kept |
| `pitch_black_night` | 1 | darker night without night vision | Kept |
| `classic_filter` | 0 | point-sampled textures | Kept |
| `modern_waves` | 0 | animated waves on open water | Kept |
| `modern_water_tint` | 0 | underwater tint by depth, in the water's hue | Kept |
| `modern_sky_glow` | 0 | sun and moon halos, horizon band | Kept |
| `pretty_water` | 0 | mirrored, see-through water (formerly `modern_reflections`, still read) | Kept |
| `modern_fog_glow` | 0 | warm glow in fog zones towards the sun | Kept |
| `desaturated_night` | 0 | grey, dimmer night without night vision | Kept |
| `modern_underwater` | 0 | blue underwater view, drops after surfacing | Kept |
| `render_scale` | 255 | Android resolution slider | Kept |
| `pause_pickers` | 1 | pickers pause gameplay | Kept |
| `map_holsters` | 1 | map puts the gun away | Kept |
| `fire_reloads_empty` | 0 (Android 1) | fire reloads an empty MEE weapon | Kept |
| `secret_dinos` | 10 | unselected huntable animals per map | Kept |
| `secret_radar` | 0 | "Show secret dinosaurs on radar": huntable animals nothing marks, and picked ones marked `radar = FALSE`, show blue; 0 (default) is the original's radar | Kept |
| `narrow_flashlight` | 0 | flashlight beam | Kept (no effect without dynamic time or hardcore survival) |
| `half_tranq` | 1 | multi-ammo answer | Kept (no effect without multi ammo) |
| `teleport` | 0 | teleport by the map | **Off** |
| `advanced_observer` | 0 | free-flying observer | **Off** |
| `multi_ammo` | 0 | tranquilizer splits | **Off** |
| `bounded_flee` | 0 | bounded fleeing | **Off** |
| `all_huntable` | 0 | every huntable animal in the menu | **Off** |
| `radar_water` | 0 | fish and Mosasaurus on the radar | **Off** |
| `hardcore_survival_enabled` | 1 | the player's switch for a Hardcore survival the instance offers (shown only then); the earlier `hardcore_survival`, `survival_budget` and `survival_fixed_waves` keys are no longer read | Kept (no effect: Play Vanilla offers no Hardcore survival) |
| `dynamic_time` | 0 | day/night cycle, night vision, flashlight | **Off** |
| `map_zoom` | 0 | map zoom and panning | **Off** |
| `dhc_terminal` | 0 | the DHC OS terminal as main menu and hunt setup | **Off** (row hidden) |
| `dhc_crt` | 0 | the terminal's CRT effects | Kept (no effect: no terminal) |
| `dhc_crt_layers` | 7 | which CRT layers: 1 scanlines, 2 vignette, 4 noise | Kept (no effect: no terminal) |
| `dhc_beeps` | 1 | the terminal's beeps | Kept (no effect: no terminal) |
| `dhc_large_menu` | 0 | the terminal's large sizes on the PC (Android chooses by the screen) | Kept (no effect: no terminal) |

The classic session applies these as an in-memory override, the way instance
locks already apply (`c2-pc/src/instance_rules.rs`). The override is never
stored: `c2rs.cfg` keeps the player's own values.

An instance keeps its own `dhc_terminal`, `dhc_theme` and `touch_colour` in `instance.cfg` beside its saves; the
values in `c2rs.cfg` are the default.

## Locking blood and the death animation

An instance can fix both, for example to keep them off in a game a child
plays. In the launcher they are two rows of the Advanced page's locked
settings; in the recipe (these locks need `[recipe] schema = 3`):

```toml
[recipe]
schema = 3

[settings.rules.locks]
blood = false            # no blood sprays or wounded animals' trails
death_animation = false  # a black screen and the prompt at once
```

`true` locks them on, and a missing key leaves the player's own setting. The
built game's `_RULES.TXT` holds them as `lock blood 0` and
`lock death_animation 0`.

- The lock is applied in memory only. The player's settings file keeps their
  own value, and the in-game settings row is hidden.
- Both hold in every mode (hunts, hardcore hunts, survival, the trophy room)
  and in Play Vanilla. Neither makes a recipe enhanced.
- Blood off: no hit sprays (the experimental knife's included) and no trails.
- Death animation off: the hunter's death shows a black screen and the
  restart or leave prompt at once, in place of the death camera and the kill
  animation it shows. Dinosaurs killing and eating each other are not
  affected. The Wii U shows its death screen (on the menu's dark background)
  at once. VR has no prompt: the view goes black and the main menu comes up.
- PC, Android, 3DS, Wii U and VR obey them. VR reads them from the recipe it
  is started with, and from a built game's `_RULES.TXT`; it reads no other
  setting or lock (it draws no blood effects yet).

Limits. A lock is a setting, not tamper protection.

- A recipe with either lock is written as `schema = 3`, so a launcher or tool
  from before the locks refuses it instead of dropping them when it saves.
  When editing a recipe by hand, set `schema = 3` as well: without it an older
  launcher opens the recipe and removes the locks on its next save.
- A game built before the locks, or run by an app from before them, ignores
  them. Update the apps; for the 3DS and Wii U, rebuild the game too.
- Anyone who can edit the recipe or the built game, install another build, or
  play the game files outside the instance (another instance, or the launcher
  with the instance not in use) can remove or avoid them.

## Engine behaviour

Engine fixes and corrections (bug fixes, regression-verified behaviour) have
no switch, and Play Vanilla does not add one. A classic session runs the same
engine as an enhanced one.

## Rulings

- `times` and `hidden` are kept. They shape the menu a modpack presents, so
  they belong to the game rather than to the enhanced rules. Spawn rules
  (`areas`, `secrets`) are the advanced creature rules and are off.
- Dynamic time is off. It is described as visual, but it adds night vision and
  a flashlight as equipment, which changes play.
- `pause_pickers`, `map_holsters`, `fire_reloads_empty` and `secret_dinos`
  keep the player's values. They are comfort settings that default on (or a
  default count of 10), not opt-in enhancements.
- `[[variants]]` is kept. Variants are content (which character fills a menu
  slot), and trophies record them.

## Saves

A classic session uses the instance's save (`trophy0N.sav` under the recipe
ID). The two sessions are compatible:

- The score is one cumulative integer. Prices and base scores come from the
  balance, which stays applied, so earning and spending rates match.
- The rank is recomputed from the score when a hunt ends; there is no separate
  rank state.
- Trophy eligibility comes from the tranquilizer and the weapon's
  `c2rs_allow_trophy` flag in `_RES.TXT`, which weapon restrictions write and
  which stays applied.
- Trophies are stored by animal and weapon index. Classic builds keep every
  animal, weapon and their order, so the indices match.
- No unlock, licence or discovery state exists. If one is added (for example
  licences for secret animals), it must be revisited before classic sessions
  share saves with it.

## Pack folders

A classic build is written to `packs/recipe-<slug>.classic`, beside the
enhanced `packs/recipe-<slug>`. The pack cache replaces a folder whose inputs
changed, so sharing one folder would rebuild and replace the enhanced pack on
every switch. Recipe slugs contain only `a-z`, `0-9` and `-`, so the suffix
cannot collide with another recipe.

## Platform support

What each platform does with the enhanced rules today, and where Play Vanilla
is available. `c2-pc` and `c2-cook` warn when a recipe uses a feature its
target lacks (`c2_mods::validate`).

| | PC | Android | 3DS | Wii U | VR |
|---|---|---|---|---|---|
| Play Vanilla | Yes: launcher (Options), `play --classic`, `recipe build --classic` | No | No (planned) | No (planned) | No |
| Predation (`_PREDATION.TXT`) | Yes | Yes (the PC game) | Yes | Experimental | Yes |
| Custom flee limits (`_FLEE.TXT`) | Yes, with Bounded fleeing on | Yes (the PC game) | Experimental | Experimental (Settings) | With `--bounded-flee` |
| Awareness (`_BEHAVIOR.TXT`) | Yes (experimental) | Yes (the PC game) | No: the original's alarm | No: the original's alarm | No: the original's alarm |
| Times, hidden animals, locks, spawn rules (`_RULES.TXT`) | Yes | Yes (the PC game) | Yes | Yes | Only the blood and death animation locks |
| Blood and death animation locks | Yes, in Play Vanilla too | Yes (the PC game) | Yes (untested on hardware) | Yes (untested on hardware) | Yes (untested in a headset) |
| Hardcore hunt (`hunt` lines in `_RULES.TXT`) | Yes | Yes (the PC game; no touch buttons) | No: regular hunts | No: regular hunts | No: regular hunts |
| Variants | Yes | Yes (the PC game) | No: the cooker refuses them | No: refused at install | Not checked |
| DHC OS terminal (`_DHC.TXT`) | Yes, with its option on; island rules in the original menu too | Untested (the PC game; no touch layout yet); island rules in the phone pages | Yes, with Settings > DHC on (hunt setup pages); island rules in the hexagon menu too (untested on hardware) | No terminal; island rules in the original menu (untested) | No |
| Map rules (`_WORLD.TXT`) | Zones: spawn ecosystem. Starts and extraction points: missions and multiplayer | As PC | Missions only | Missions only | Not used |
| Spawn ecosystem (`eco` lines in `_WORLD.TXT`) | Yes (not in survival or the trophy room) | Yes (the PC game) | Not yet: validator warns | Not yet: validator warns | Not yet: validator warns |
| Missions (`mission` entries in `_WORLD.TXT`) | Terminal list, original-menu `MISSIONS` entry and play | As PC | Title-page list and play; the cooker leaves out missions the memory plan cannot hold (untested on hardware) | Title-page list and play (untested on hardware) | Hidden: no list (validator warns) |

Console Play Vanilla is planned as a separate task: a second, classic pack
built beside the enhanced one with `recipe build --classic`, in the existing
pack formats. It needs hardware testing.
