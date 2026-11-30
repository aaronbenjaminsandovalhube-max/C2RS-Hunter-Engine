# Species & Variant Manager: research and specification

**Status:** revision 11 (2026-11-20). Revision 11 adds D56 (Field Guide pictures); revision 10 added
D55 (the console Field Guide); revision 9
added D54 and §8.26 (the preview; earlier confirmations); revision 8 added D53 and §8.25 (P13, the
Variant manager).
P1-P4 are implemented in shadow mode (§8). P5-P9 are
implemented behind the active level of the registry gate, set per instance and **active by default**
on PC (D40): menu identity (§8.7), the record's variant identity, the Field Guide's skins and the
launcher's candidate confirmations (§8.9), and trophies with rebinds (§8.10). Revision 7 adds D48
onward, §8.18 onward and P10-P11; revision 6 added D40
to D47, §8.10-§8.17, P6-P9; revision 5 added D36-D39 and §8.9;
revision 4 added D30-D35, §8.7 and §8.8. Revision 3 added:

- decisions D18-D24, which resolve revision 2's remaining questions (§0, §7)
- the implementation record and the registry findings on real data (§8)

Revision 2 added the identity guarantees (§3.2), score scaling (§3.7), the Field Guide comparison
(§3.8) and the shadow-mode rollout (§5).

The decisions in force are recorded in `DECISIONS.md` (2026-11-19, "Species registry").

Paths under `pc-ver/(testing)/` are
[local investigation artifacts](DEVELOPMENT.md#local-investigation-artifacts), not in the repository.

**Terms:**

- **Character:** one `_RES.TXT` `characters` block.
- **Variant:** one character as one appearance of a species. A **subvariant** is a variant under a
  morph, as with Genesis sexes.
- **Species:** what the Hunt menu, the record and the Field Guide treat as one animal.
- **Source:** the base game, a standalone, or an add-on (or a collection child), named by its recipe
  source ID.
- **Source-native group:** variants that one source defines as one species.
- **Cross-mod link:** species from different sources joined explicitly by the user.

---

## Contents

- [0. Decisions in force for this design](#0-decisions-in-force-for-this-design)
- [1. Assessment of the current pipeline](#1-assessment-of-the-current-pipeline)
- [2. How each source encodes skins and rarity](#2-how-each-source-encodes-skins-and-rarity)
- [3. Canonical model](#3-canonical-model)
- [4. Migration](#4-migration)
- [5. Implementation phases](#5-implementation-phases)
- [6. Regression cases](#6-regression-cases)
- [7. Resolved questions](#7-resolved-questions)
- [8. Implementation record (P1-P4, shadow mode)](#8-implementation-record-p1-p4-shadow-mode)
- [Condition words that name nothing (D3)](#condition-words-that-name-nothing-d3)
- [Per-map hunters and missing models (C6-R1)](#per-map-hunters-and-missing-models-c6-r1)

## 0. Decisions in force for this design

| # | Decision |
|---|---|
| D1 | Genesis: male and female are **subvariants under each of the 8 morphs**. All 16 entries, stats and spawn rules are kept. |
| D2 | Roaming species: **original behaviour by default**. Grouping never adds spawns. |
| D3 | One Hunt menu entry per source species. Every skin has its own internal identity. Display names are never identity on their own. |
| D4 | Recipes: **schema 2** when new features are used. Schema 1 recipes load and behave as today. |
| D5 | Custom rarity is an opt-in skin redistribution that keeps the species' total spawn frequency. The launcher explains that it changes the original variant distribution and possibly the context a skin is met in. Skin stats are kept. |
| D6 | Rarity display: the source's rules and weights, plus optional simulated encounter estimates. **Raw ratios are never shown as percentages.** |
| D7 | Platforms: a platform-independent representation. PC first (Android shares the PC library), then 3DS and Wii U. |
| D8 | Ambient and water animals are in the architecture; huntables come first. |
| D9 | Legacy `[[variants]]` groups keep their behaviour, with explicit migration options. |
| D10 | The manager moves from the Balance page to the Add-ons page, organised by source mod. |
| D11 | Saurophaganax: investigate the model and portrait association and add regression coverage before fixing anything. |
| D12 | Original mode makes **identical spawn decisions for the same seed**. |
| D13 | A kill or trophy keeps the **actual variant encountered**, not only the species. |
| D14 | Identity must not collide and should survive mod updates. §3.2 explains where the first proposal failed this. |
| D15 | No menu, spawn or save behaviour changes until the new system is validated against Anachronous and Genesis (§5, shadow mode). |
| D16 | Score balancing keeps the author's relative scores between variants: multiplicative by default, fixed difference optional, per-variant manual override. Stats are never touched by a score change. |
| D17 | The Field Guide compares an alternate skin's gameplay stats with the default variant's. It warns only on meaningful differences and keeps difficulty, reward and rarity apart. |
| D18 | Score context: show the picked and unpicked scores when they differ, emphasising the one the current hunt configuration uses. The Field Guide stays understandable without advanced statistics. |
| D19 | Morph labels: raw morph identifiers are kept unless a reliable label exists. Users can set display labels. Names derived from file names are suggestions, never facts. |
| D20 | Encounter estimates: optional simulations in the launcher, sharing the `c2-parity spawns` implementation where possible, labelled as empirical estimates, never as exact probabilities. |
| D21 | Rebinds: unresolved model rebinds are shown during recipe verification and in the Variant Manager. A rebind is applied only after explicit confirmation. |
| D22 | Score precedence: a variant's pinned score beats the derived score, which beats the source's score. |
| D23 | Original mode keeps the original spawn RNG sequence and character order. Custom rarity keeps the initial species spawn decisions and placement where technically possible; it never claims later gameplay is identical when a variant's stats or AI differ. |
| D25 | `SPECIES.TOML` stays separate from `VARIANTS.TOML`: it holds resolved source identities and relationships; recipe-authored overrides stay in the recipe and `VARIANTS.TOML`. It is written only on request until activation is approved. |
| D26 | Detailed comparisons list every verified numerical difference, small ones too (26 vs 25 health). Prominent difficulty warnings appear only for meaningful differences the engine actually reads. |
| D27 | Genesis's secondary roster stays unresolved candidates unless more source evidence establishes a grouping. Grouping is never inferred from names or a reused `callNo` alone. |
| D28 | `smellK` is handled as a separate original-game parity fix with its own investigation and tests, not in the species-registry change. |
| D29 | Before gameplay activation: registry discovery covers add-ons, and the Saurophaganax investigation (P0b) and its regression coverage are done before menu or Field Guide resolution changes. |
| D24 | Every variant's original stats and score relationships are kept unless the user overrides them. Source character names are never changed to ease grouping. Species from unrelated mods are never merged automatically on shared names, rigs, models or spawn slots. P1-P4 stay observational only. |
| D30 | P5 starts with registry-backed menu identity only (F5). Registry-backed Field Guide, trophy, save and record resolution each need a separate approval. |
| D31 | The gate has three levels, set per build of an instance: off (default), shadow (`--species-registry`: writes `SPECIES.TOML`, nothing else changes) and active (`--species-registry-active`: also writes the registry's menu identities). Shadow builds are unchanged by P5. The gate stays off by default until P5's regression suite passes. |
| D32 | Menu identity has five categories: selectable (a slot), roaming (offered as a roamer), unselectable (never picked, never offered, still spawned by its own rules: `menuSlot = -2`), unresolved (today's identity kept) and disabled (left out by the recipe, replaced by a later add-on, or hidden by the instance). Only `menuSlot` is written, and only where the registry's identity differs from today's. |
| D33 | `callNo` is never treated as species identity. A huntable is unselectable only when its own source is a Modder's Edition dialect game (where `callNo` is just the call it answers), it has no S1/S2 binding, and its `callNo` names one of its own source's menu slots. Every other unbound slot stays unresolved and keeps today's identity. |
| D34 | Unrelated same-name add-on characters (the two Carcharodontosaurus add-ons) stay separate sources and are never linked automatically. Today's merge, where the later add-on replaces the earlier character, is unchanged and reported: in the build log of an active build, in `c2-pc mod species`, and in the launcher's Variant manager. |
| D36 | Skins no source declares are the user's call: the registry lists candidates (probable same-name characters, model-only files) and the user confirms or rejects each in the launcher's Variant manager, stored per instance in the recipe (`[settings.species]`). Confirmations change names in the record and the Field Guide only, never spawning, menu identity, stats or scores, and never join sources. A confirmed model-only skin is listed but stays undiscovered until it can spawn (P7). |
| D37 | The registry gate is a recipe setting (`[settings.species] registry`), so the launcher sets it per instance; the command line's flags still apply, and the higher level wins. Play Vanilla turns it off. It stays in recipe schema 1: older builds read it as an unknown key and ignore it. |
| D38 | Record and Field Guide names are unique across sources: a menu species takes its combined menu entry, a roamer its default variant's name, and a name an earlier source already has gets ` (<source>)` (then a number). The Field Guide names a menu slot's file after its registry species, so files, records and skins agree even when two menu entries share a name. |
| D39 | Roamer de-duplication by species is not done: the registry groups roamers only on S3 (same name), and the PC hunt menu already shows one entry per name. Re-slotting the hidden duplicates would renumber roamer pick slots for no visible change. Revisit if confirmed cross-name groupings ever reach the menu. |
| D40 | The registry is **active by default** on every PC instance (no key = active), Play Vanilla included, so both record kills the same way. `registry = "off"` in the recipe, or `--no-species-registry`, turns it off. A command-line level, when given, wins over the recipe's (replaces D37's "higher wins" and its Play Vanilla off). Spawning stays each mod's own (Original mode), so instances without DHC OS get the same skins as the mods intended; the skin viewer is the DHC OS Field Guide's. Console rebuilds pass `--no-species-registry` until P11 (their cookers read `menuSlot = -2` as roaming). Every PC build now writes `SPECIES.TOML`; R14 becomes "byte-identical apart from `SPECIES.TOML` and the registry's identity lines". |
| D41 | Trophies read the registry: a trophy of a registry character stores its variant's token (§3.9) with a registry mark, and a hunt resolves it to whichever character has that token or an alias of it. An original, index-based trophy keeps its index and takes its character's token the first time a registry game loads it. In a game without the registry, registry trophies keep their index, so turning it off hides nothing. Confirmed rebinds are recipe answers (`[[settings.species.rebind]]`, `dismiss`); a lost ID stays in each build's `SPECIES.TOML` until answered. A legacy `[[variants]]` group's token still wins. |
| D42 | Manual corrections live in the recipe so they can be shared: `[[settings.species.identity]]` sets a variant's menu identity (`roaming`, `unselectable`, or `{ with = "<SpeciesId>" }` to be picked with that menu species), applied over the registry's resolution in active builds and reported as "chosen by the recipe". The launcher's Variant manager lists the last build's decisions per source, species and variant, with the identity correction and the lost IDs' rebind or dismiss beside each; answers act at the next build. Corrections change `menuSlot` only, never names, stats or spawn tables. |
| D43 | P6 score scaling is a recipe answer, `[[settings.species.score]]` (species ID, `target`, `policy`, `pins` by variant ID), applied in active builds from source values (§3.7) over any legacy name-keyed Balance score for those variants. A recipe that uses it is written as schema 2, so older builds refuse it instead of silently ignoring a gameplay change (D4); every other recipe stays schema 1. Without the registry active it is not applied (a build warning). The launcher's last-build review edits it and offers to convert a legacy Balance score on a multi-skin species (R30). |
| D44 | A model-only skin gets a copy of its species' default entry with its model, so it spawns, without custom rarity: by default when its source has one huntable species (an add-on's alternate skins: Saurophaganax Variant A/B/C, Indoraptor `indo_alt`), and whenever the user confirms one into a species. "Not a skin" opts out. The copy keeps the default's name, stats, slot and spawn rules but never spawns by them: the default and its copies form a registry skin group, and each spawn of the default draws its skin, equal shares, from a skin stream separate from the main random sequence, so counts and placement are unchanged (D2, D23). Supersedes D36's "a confirmed model-only skin stays undiscovered until P7". |
| D45 | P7 custom rarity is a recipe answer, `[[settings.species.rarity]]` (percentages by variant ID, model-only skins with entries included, per-map overrides by the built game's map number), schema 2. Every variant keeps spawning by its own rules; each spawn redraws its skin from the map's weights on the skin stream, so spawn events, counts and placement stay the source's (R12) and each skin keeps its stats (D5). A distribution not totalling 100 refuses the build, naming the species and map (R13); unticking restores the source's rarity. Eligibility is not narrowed to where the source spawns each skin: the combine renumbers areas, so per-map weights are the tool for that, and the launcher says a skin may now be met where the mod never put it. Weights are per skin, not per morph with the source's sex split (D1): Genesis's 16 entries are weighed one by one. |
| D46 | P8: the species manager is on the Add-ons page ("Species and skins"), by source mod: skin candidates, then the last build's species with menu identity, lost IDs, score and rarity. The Balance page keeps the recipe's `[[variants]]` cards as "Cross-mod links" and points to the Add-ons page. Origin badges are words in the rows ("by default", "confirmed by you", "chosen by the recipe"); simulated encounter estimates (D20) came later (D51). |
| D47 | P9 cross-mod links are recipe answers, `[[settings.species.link]]` (a fixed `link:<name>` ID, an owner species, member species of other sources, optional weights by skin ID), schema 2. Members leave the hunt menu (their names join the build's hidden list; a name the owner shares stays, with a warning) and stop spawning by their own rules; each spawn of the owner draws from every linked skin on the skin stream; weights left out are seeded (each species an equal share, split evenly over its skins). Linked skins take the owner's slot (target and call) and keep their own stats, score, record name and trophies. A malformed link refuses the build. Converting legacy `[[variants]]` cards into links is not done yet; the cards keep working (D9). |
| D48 | P11: one hunt-load runtime for the registry on every platform. `c2_core::dino::registry::apply` acts on a cooked form (`c2_formats::species_reg`, `HUNTDAT/_SPECIES.TXT`): identities first, then skin groups (generated skin entries, custom rarity, links) in that order, each replacing the members of the ones before; a default in a recipe card keeps the card. The PC game cooks it in memory from `SPECIES.TOML`; `c2-cook` writes it into 3DS packs and Wii U installs from an active build (a shadow build's is not cooked). A console loads part of the characters, so a group's draws keep only loaded ones (`keep_loaded`). Registry trophies follow their animal on the consoles too (`remap_room`); index trophies keep their index. `menuSlot = -2` animals are never offered as roamers (`c2_core::mee::offered`, the cooker's roam list). Console rebuilds stop passing `--no-species-registry` (replaces that part of D40). The Field Guide's skin sets are not cooked. Recipe `[[variants]]` cards still refuse to cook (D9); converting them to links lifts that. |
| D49 | Custom rarity and link weights take a morph ID (`<species>/<morph key>`) as well as skin IDs: a morph's weight is split over its sexes in the mod's own proportion (each subvariant's unconditioned spawn and pack ratios, else all its ratios, else equal shares), replacing D45's per-skin-only limit. A morph weighed along with one of its own skins is left out with a note (the source's rarity is kept). Links gain per-map weights (`[[settings.species.link.maps]]`, by the built game's map number, like rarity's). The launcher edits both: weigh by skin or by morph, maps with their own weights, a link's weights (seeded until set). |
| D50 | A recipe `[[variants]]` card converts into a registry link (§4, D9) on the user's request, from the last build that had it: its `VARIANTS.TOML` gives each member's character, trophy token and maps as the built game names them; `SPECIES.TOML` gives species and skin IDs, through the source's known characters (`Known::species`) for a member the card's build moved out of the registry's reach. The link keeps the card's default weights, its map settings as per-map weights where the map is numbered, and its trophy tokens (`trophies`, aliases at hunt load, so trophies taken with the card stay found). Before converting, the launcher lists each difference: skins drawn on the skin stream (placement differs for the same seed), each skin's own score instead of the owner's, every skin of each species joining the link, record names by species. A card whose dinosaurs are one species is refused (custom rarity does that), as is one whose species are in another link. Cards are never converted automatically. |
| D51 | Encounter estimates (D20) are made on request: `c2-pc mod estimate <BUILT_GAME_DIR> [--hunts N]` places the built game's animals `N` times (seeds 1 to `N`, default 200) on every map, each time of day, with everything and with nothing picked, the way a hunt does (picked roamers' slots, recipe cards, the registry's groups, the skin stream from each seed), through the loop `c2-parity spawns` uses (`c2_core::dino::estimate::tally`). The result is `SPECIES-ESTIMATES.TOML` beside the game's `HUNTDAT`, by character and skin ID. The launcher's "Estimate encounters" runs it as a job and shows, under each skin, the share of simulated hunts it appeared in (averaged over maps and times, with and without picks), the best context on hover, and when the estimates are older than the last build. Labelled estimates; Modder's Edition-style games only (an original-style game places animals around the hunter by its own rules). |
| D52 | P12: ambient wildlife (AI 1 to 9) and a dialect game's waders and swimmers (AI 30 to 34; its land brachiosaur stays out, as on the consoles) are registry species of their own kind (`Kind::Wild`, IDs `<source>:ambient:<model>` and `<source>:aquatic:<model>`, `wild` in `SPECIES.TOML`), grouped by the roamers' rule (same name and AI sharing a selection), with skins, rarity, links and record names, and never a menu identity (identity resolution skips them, so nothing about them is written). A single-dinosaur add-on's skins stay automatic beside its own wildlife. In the Field Guide (`dhc::guide::Find`): an aquatic dinosaur (worth points) is found like a secret dinosaur (a kill, a death or a binocular sighting) and counted on its own map line, "AQUATIC DINOS DISCOVERED: n OF m", not among the unknown; ambients, aquatic (worth no points) and on land, are listed from the start (land ambients first needed a sighting or a kill; changed before v0.8.0 shipped). Neither ambient kind is counted on a map. A killed ambient is met (a sighting in the record), never a kill or score. Files say CLASS AQUATIC or AMBIENT WILDLIFE. |
| D53 | P13: the Variant manager replaces "Species and skins" (D46) on the Add-ons page: every hunt-menu entry with its skins beneath it (spawn shares by custom rarity, score, menu identity, Field Guide secrecy, Move and Remove per skin), the skins with issues first (a red mark while any is listed), cross-mod links, and the recipe's variant cards (moved from the Balance page; they keep their behaviour until converted, D9, D50). A skin's place is `[[settings.species.skin]]` (`entry` = a `SpeciesId` of any source or a merge, `own`, `unused` or `pending`; `secret`; `like`/`name` for a model's own entry), replacing `confirm`/`reject`, which still load and are kept as written until that skin's answer changes. A variant placed in another species takes its identity (picked with its slot; a roaming or never-picked species keeps it so) unless `[[identity]]` says otherwise, and keeps its stats, score and spawn rules; placing across sources is allowed only as the user's explicit choice (D24). `own` splits a variant into its own species (identity kept); for a model it adds a roaming entry copied from `like`, which adds spawns (previewed; not a classic hunt menu slot). `unused` keeps the block (indices unchanged) but writes `menuSlot = -2`, adds a cooked `unused` group (never spawned) and leaves it out of the record and the Field Guide; a menu entry with no skin left is hidden; mod files are never touched. `pending` builds as `own` and stays listed. `[[settings.species.merge]]` joins one source's species under `<source>:merge:<name>`, each member's morphs kept and single-sex entries paired by model stem (D1 shape), spawning and identity unchanged (roamers stay roamers). A secret skin has no Field Guide place until found. `version` (the section's format) and `reviewed` (the release reviewed for) are kept apart from the recipe schema; a recipe not reviewed for 0.8.0 lists its last build's registry changes (identities the registry changed, recorded as `before` in `SPECIES.TOML`; automatic model skins; same-source groupings under another name), each answer saved in the recipe, or all kept at once. Schema 2 only for what `confirm`/`reject` could not say (another source's species or a merge, `unused`, an own entry from a template, a merge). |
| D54 | The Variant manager needs no build: `c2-pc recipe preview` runs a build's steps on the pack in memory and writes only the registry into the launcher's cache, its mod files found by name (contents checked at build) and its status listing what leaves it incomplete; the launcher runs it on a thread from the recipe as edited, after changes settle, with a time limit, and never shows an incomplete preview as resolved. An earlier `[[confirm]]` keeps its pre-D53 meaning (record and Field Guide names only; never menu identity or spawning): D53's implied identity applies to `[[skin]]` placements only. The Variant manager lists each confirmed animal whose identity a conversion would change, with every difference, and offers Keep original behaviour (`legacy_confirm = "kept"`) or Convert (recipe backed up, keys moved into `[[skin]]`); nothing is rewritten by opening, reading or building. |
| D55 | The Field Guide on the 3DS and Wii U (`c2_core::dhc::book`) has no 3D view: each species' picture is its menu picture, else one drawn from its model (the 3DS reads the portrait `c2-cook` renders for every cooked model, `C2RS/MENU/R/<model key>.TX`; the Wii U draws it from the model file). Skins are shown the same way, each from its own model, so the console skin viewer needs no new pack data or recipe setting; a skin place not found yet shows `???`. The lists take the kind, status and map filters (`Book::rows`), no text search. DECISIONS.md 2026-11-20. |
| D56 | Field Guide pictures: a mod can ship a picture per model in its `MENU/PICS/SKINS/` (named like the model), which the build copies to `HUNTDAT/MENU/PICS/SKINS/<model key>.TGA`. A hunt menu picture belongs to the model it was drawn for, its menu species' default variant before the recipe's placements (`PackedVariant::menu`; `menu=<slot>` on the cooked `skin` line), and stays with that variant wherever it is placed; the entry's other skins never use it. A skin's picture: the modder's, then its own menu picture, then one drawn from the model, on every platform. DECISIONS.md 2026-11-20. |
| D57 | A packed variant is the source character the combiner placed, never a name or model lookalike. The standalone combine records `(source character index, combined index)` for every character it places (`standalone::Placed::indices`; the dialect conversion's dropped blocks are accounted for), a build carries them to the written game (`addon::follow`) and `packed::Mapping::Combined` maps by them. A block must still have its variant's model and, for a dialect source, top-level AI, else the variant is left out with a note and never searched for. Sources that keep their order (the base, a single source) map in source order (`Mapping::Prefix`), also requiring the model and AI. `packed::check_sources` compares each variant with its source registry (character, model, AI) and rejects one combined character claimed twice. `SpeciesId`/`VariantId` values, `SPECIES.TOML`'s fields and `VERSION`, recipes and saved answers are unchanged; no record or trophy is reinterpreted. DECISIONS.md 2026-11-23. |
| D58 | P0.1: `check_sources` also requires a source's characters to keep their order in the combined game (twins identical in name, model and AI are told apart only by it); the base is mapped by its own indices (the combiner's, else identity); a source it cannot check against its own registry is listed in `Check::unverified`; a short provenance list is an error, never a position. Add-on merge semantics and IDs unchanged. |
| D63 | Field Guide classes set by hand are a recipe answer, `[[settings.species.class]]` (`species` = a species ID, `guide` = `aquatic`, `water_ambient` or `ambient`); none keeps D52's rule, which does not change. `aquatic`: CLASS AQUATIC, unlocked by a find and counted on its maps; `water_ambient`: listed from the start under the aquatic filter, CLASS AMBIENT WILDLIFE; `ambient`: land ambient, listed from the start. The guide only: AI, spawns, score, trophies, records, grouping and IDs are unchanged. An active build writes it to its own file, `HUNTDAT/_GUIDE.TXT`, never to `SPECIES.TOML`, whose readers refuse a field they do not know; the PC game and `c2-cook` set it on the cooked registry (`guide=` on the species' `char` lines), read by every platform's guide through `dhc::wild_class`. All of the species' characters make one entry under its record name. An answer for a species not in the build, on one that is not ambient or aquatic, on one left out, or without the active registry does nothing, is reported and is kept. Schema 1; Play Vanilla keeps it with the other species settings (D40). A species the map rules name as a secret animal stays a secret dinosaur (§8.32). |
| D35 | The Saurophaganax reader fix is a separate change from P5. It first establishes which resource files each supported engine and dialect should use, without assuming that `C+` or `C2` wins, and keeps today's result as a documented baseline. |

---

## 1. Assessment of the current pipeline

### 1.1 Data flow today

| Step | Code | What it does |
|---|---|---|
| Authoring | `c2-mods/src/variants.rs` (`Group`, `Member`, `validate`) | Recipe `[[variants]]`. A member is `(source, child, character name)`; one member is `menu_owner`. |
| Percentages | `c2-mods/src/variants/distribution.rs` (`weight_on`, `check_totals`) | Each distribution (default, each overridden or limited map) must total 100. |
| Catalog | `c2-mods/src/variants/catalog.rs` (`catalog`, `standalone`) | Base and add-on huntables come from `_RES.TXT`. A standalone's come from **its menu names** (`standalone/skip.rs:113`). |
| Combine | `c2-mods/src/standalone/game.rs` (`add_res` 503-534, `add_menu` 581-586) | Appends a standalone's characters and renames name clashes to `Name (game)`. |
| Residents | `c2-mods/src/variants/resident.rs` (`resolve` 107-118) | Finds a member by canonical name, **first match**. |
| Preserve / finish | `c2-mods/src/variants/pack.rs` (`preserve` 83, `finish` 355, `token` 337) | Private asset copies, non-owner renames, `menuSlot`/`callNo`, `HUNTDAT/VARIANTS.TOML` (`Packed` v1), tokens. |
| Build gates | `c2-mods/src/recipe.rs:805-811`, `c2-mods/src/validate.rs:537` | No variants with `recipe.skip`; none on 3DS or Wii U packs. |
| Runtime | `c2-pc/src/hunt_view/variants.rs` (`load` 10-107) | Binds members. Copies the owner's **name and `base_score`** to every member. |
| Spawn | `c2-core/src/dino/variants.rs` (`select_variant` 38-62), `c2-core/src/dino/place.rs` (89, 400-413, 465-503, 629) | Only the owner's links take part (`variant_owner_enabled`). Each spawn redraws the member from the **main** RNG. |
| Score / trophy | `c2-core/src/game/trophies.rs` (181, 306-315), `c2-core/src/dino/variants.rs` (`remap_trophies`) | The owner's scoring rules; the trophy keeps a token. |
| Balance | `c2-mods/src/balance.rs` (`apply` 619-637, `set_score` 492-510) | Writes a score to **one** `_RES.TXT` block found by name (a repeated name is `Name #2`). Scales that block's `overwrite`/`addition` scores proportionally, rounded to 0.5. |
| Record | `c2-core/src/game/hunt_record.rs` (`record_name` 57-69), `c2-core/src/record.rs` | Kills are kept under the owner's name, with the member id as `skin`. |
| Field Guide | `c2-pc/src/menu/specimens.rs` (`def_of` 96-102, `read_skins` 406), `c2-core/src/dhc/guide.rs`, `c2-core/src/dhc/specimen.rs` (`Specimen`, `Skin`), `c2-pc/src/menu/terminal/skin_box.rs` | The model is the first character whose name equals the menu name. Skins come from `VARIANTS.TOML` only. A `Skin` holds id, name and file; there are no per-skin stats. |
| Hunt setup | `c2-pc/src/menu/load.rs:352-370`, `c2-pc/src/menu/roster.rs` (`hunt_scores` 44-73), `c2-pc/src/menu/terminal/prep.rs:246` | Portrait fallback, score line and carousel preview are matched **by name**. |
| Roamers | `c2-core/src/mee.rs` (`roamers` 257-278), `c2-pc/src/menu/roster.rs` (`animal_order`) | One slot per unslotted huntable character. Identical names are hidden from the visible list. |
| Menu slot | `c2-formats/src/mee.rs` (`menu_slot` 177-204), `c2-mods/src/pack.rs:1081-1118` | `menuSlot`, else `callNo`, else `charN` radar. The merge writes `menuSlot` by menu **name**. |
| Launcher | `c2-launcher/src/recipe_edit/instance/variants.rs` (+ `model.rs`, `window.rs`), mounted at `recipe_edit/instance.rs:428` | On the **Balance** page (`app.rs:636-643` lists the tabs). |

### 1.2 Worth keeping

- Recipe-side authoring, with no `_RES.TXT` extension.
- Exact-total validation.
- Private asset copies.
- Order-independent tokens.
- The record's `skin` field.
- `set_score`'s proportional scaling of picked-bonus scores.
- Console refusal until a console runtime exists.

### 1.3 Findings

Verified means checked against real data. Code-derived means read from the code, not yet observed in
the game.

- **F1. The combine picks the wrong character for a menu entry (verified; the Aerosteon defect).**
  - **Cause.** `add_res` renames every same-name character after the first to `Name (game)`.
    `renames[name]` is overwritten each time, so the **last** duplicate wins, and `add_menu` gives that
    name to the menu entry.
  - **Aerosteon.** In a combined build with Anachronous, `Aerosteon (anachronous)` resolves to
    `ALBINO/aerosteonalb.car`. The normal Aerosteon keeps the bare name and is off the menu.
  - **Ingentia.** `Ingentia (anachronous)` resolves to `ingentia2.car`; two characters share that name.
  - **What still works.** Spawning, because `callNo` gives the slot.
  - **What is wrong.** Every name lookup:
    - the Field Guide model
    - the carousel preview
    - the portrait fallback
    - the score line (the albino's 50, not 20)
    - the record name: kills split across `Aerosteon` and `Aerosteon (anachronous)`
- **F2. Duplicate roaming entries (verified from build data and code).** Anachronous's two Carnotaurus
  (ai 25, area 4, spawn group 7 at 0.85 / 0.15) become `Carnotaurus` and `Carnotaurus (anachronous)`.
  `roamers()` offers both, and the second is the rare `carnotaurus2.car`.
- **F3. Identity can't address duplicates (code).**
  - `Placed::characters` holds two `aerosteon` keys, and `resident::resolve` takes the first.
  - The catalog lists standalone menu names only.
- **F4. Genesis menu names never match its characters (code).**
  - **Cause.** The menu lists `Stegosaurus`; the characters are `Stegosaurus (F)`/`(M)`. Every name
    lookup in §1.1 misses.
  - **Field Guide and setup.** No model and no score line.
  - **Merge.** No `menuSlot` written.
  - **Balance.** A balance score for `Stegosaurus` finds no `_RES.TXT` block, so it is skipped.
- **F5. `callNo` is not species identity (code).**
  - **Cause.** Genesis Troodon (16 entries, night only on areas 1/4/5/6/8, measured with
    `c2-parity spawns`) has `callNo = 0`, which is Stegosaurus's slot. `menu_slot()` puts it in slot 0.
  - **Effect (confirmed 2026-11-18).** `spawn_picked_anywhere` brings Troodon to any map when
    Stegosaurus is picked: with slot 0 picked, every Troodon entry appears in 100% of hunts on every
    area and time (about 2 each); with nothing picked, at night on areas 1, 4, 5, 6 and 8 only.
    The earlier "not confirmed" came from `c2-parity spawns --picked all`, which before the fix in
    §8.3 left slots 0-9 unpicked.
  - **Where it comes from.** Not from the Modder's Edition: there `callNo` is the call number, and
    picking a slot only applies `charN` conditions, which Troodon has none of. Our "picked animals
    come on any map" rule (`c2_core::mee::spawn_picked_anywhere`, a project rule) finds a picked
    animal by `mee::menu_slot`, which falls back to `callNo` when no `menuSlot` is written.
  - **Fix (implemented behind the active gate, §8.7).** An active build writes `menuSlot = -2`
    for a huntable whose `callNo` names one of its own source's slots without a binding (D32,
    D33). `-1` would have made it a roaming animal on the hunt menu, which the source never
    offers. Names, character order, `callNo` (still its call) and spawn tables stay as they are,
    so the source's own spawning is unchanged; only our project rule stops treating Troodon as
    picked. On real data the same applies to the rest of Genesis's secondary roster
    (Amargasaurus, Gigantoraptor, Utahraptor (M)). It is not part of skin grouping.
- **F6. Recipe groups remove source rarity (code).** Non-owner links are dropped, and members are
  substituted at each spawn. That fits cross-mod links. It would destroy source-native rarity:
  - **Anachronous albinos** are in their own group 10 (rate 0.05, randomised, every map, picked or
    not).
  - **Genesis morphs** share links with their own ratios.
- **F7. Recipe groups flatten score (code).**
  - **Score is forced.** `hunt_view/variants.rs:85-89` forces the owner's `base_score`.
  - **Anachronous stats differ per skin.** Aerosteon albino: health 25 vs 26, `runspd` 1.9 vs 2.1,
    basescore 50 vs 14 (20 when picked). Ingentia and Aucasaurus also differ in `aggress` and the senses.
- **F8. Ratios are not percentages (measured).**
  - **Measurement.** Genesis area 2, day, nothing picked, 100 hunts.
  - **Result.** Stegosaurus (F) normal and (M) normal both have ratio 0.75, but are present in 43% and
    19% of hunts.
  - **Why.** Pack leaders are always the pack's first member, and non-random groups take entries in
    turn.
- **F9. Group identity is fragile (code).** The editor's `set_parent` (`model.rs:97`) changes the
  group id. Tokens hash the group id, so that card's trophies are orphaned.
- **F10. Balance breaks the author's score relationships (code).** A score edit reaches only the first
  same-name block. Setting Anachronous Aerosteon to 100 leaves the albino at 50: ratio 0.5 instead of
  the author's 2.5. Health edits behave the same way.
- **F11. Saurophaganax (investigated 2026-11-18, §8.6).** The add-on ships a `C+/` and a `C2/`
  copy (identical model and entry, different menu picture and text), an `ME_Res/` entry written for
  the Modder's Edition, a hunter, and `Variants/VariantA|B|C` (alternate models and pictures, no
  entries). Which copy wins depends on the folder the add-on is read from, not on which game a copy
  is for: read from its download folder it is one loose add-on and the first match in path order
  wins (`C+`); read from the folder with the copies it is a collection and `C2` (loaded after `C+`)
  wins. `ME_Res/` is never used. This is a lookup characteristic, not an intentional choice.
  **Corrected (§8.8, D35):** each base now uses the copy made for it, from either folder.
- **F12. Names feed behaviour (code).** Predation diets, `_WORLD.TXT` secrets and spawn-ecosystem
  lines look species up by name. Renaming characters to fix F1 would therefore change gameplay, which
  is why the fix must leave names alone (§3.9).

---

## 2. How each source encodes skins and rarity

All checked pairs share an identical rig: Anachronous Aerosteon, Carnotaurus and Rauisuchus; Genesis
Stegosaurus; all five Saurophaganax models. That is **supporting evidence only**.

| | Anachronous (release 5) | Genesis Redux 2.0 | Recipe `[[variants]]` | Add-on alternates (Saurophaganax) |
|---|---|---|---|---|
| Skin unit | A character | A character | A recipe member naming a character | A model file, no entry |
| Name | Same as the species | Species + `(F)`/`(M)`; the menu name has no suffix | Any | n/a |
| Species binding | Slotted: same `callNo` + `overwrite charN` on rare skins. Roaming: same name and AI | Same `callNo`; morphs and sexes share pack group 0 | The `menu_owner`'s slot | The add-on's one entry |
| Axes | normal / `2` / `male` / `ALBINO/…alb` | 8 morphs × 2 sexes | Free | A/B/C |
| Stats | **Differ** (health, speed, aggress, senses, score, survival index) | Identical apart from `file` and ratios | Member's own; score and name forced to the owner's | The main entry's |
| Rarity | Separate links. Albinos in group 10; normals often only under `overwrite charN`. Roamers: complementary ratios in one group (0.85/0.15) or different groups (`rauisuchus2` in group 1, siblings in group 3) | Ratios in shared links: 0.75/0.85 normal, 0.25/0.15 regional, 0.01 leucistic and piebald, 0.001 melanistic and albino | Percentages totalling 100 per map | None |
| Map / time | `overwrite areaN` (Carnotaurus area 4); `MAPEXC/` | Main roster: none. Secondary: `overwrite area… time2` | `maps`, `map_weights` | None |
| Hint | Purple radar (165,0,200) on rare skins | Shared radar colour | — | — |

---

## 3. Canonical model

### 3.1 Principles

1. **Source-scoped grouping** on evidence the source declares (§3.4). Nothing is grouped across
   sources automatically. Anachronous and Genesis Carnotaurus stay separate species.
2. **Source data is never rewritten to express a choice.** Choices are recipe overlays keyed by ID.
   Removing an overlay restores the original exactly.
3. **Each variant keeps its own gameplay block.** That covers stats, AI tuning, radar, spawn links and
   score relationships. Inheriting is an explicit choice.
4. **Two rarity modes**, never mixed silently (§3.5).
5. **One resolver** for the Hunt menu, runtime, record, trophies and Field Guide. Display names are
   labels only.

### 3.2 Identities and their guarantees

The first proposal, `<source>:<model path>`, **can collide**:

- 61 Fallen Kings characters in the combined build share `blank.car`, setting their real model per
  area.
- CClassic MEE has pairs sharing one model (`lifran3.car`, `coelu4.car`).

Anachronous (62 characters) and Genesis (123) have no shared paths and no per-area model overrides.
The revised scheme:

**`VariantId` = `<source>` `:` `<model key>` [`|` `<qualifier>`]**

- `source`: the recipe source ID (`base`, a standalone ID, an add-on ID, `addon/child`). It is unique
  within a recipe. Ad-hoc `--mod` runs derive IDs from folder names and rename clashes `id-2` in load
  order (`pack.rs:906-916`), so their IDs are stable only between identical runs.
- `model key`: the character's unconditioned `file`, lower-case, `/`-separated, relative to the
  **source's own** `HUNTDAT`. It is computed from the source's `_RES.TXT`, never the combined one, so
  the combine's `MODS/<slug>/` prefix and slug suffixes don't matter.
- `qualifier`: added only when the model key is shared within the source, or is a placeholder
  (`blank.car`). It is the first of these that is unique:
  1. the first per-area model (`overwrite areaN { file }`)
  2. the canonical name
  3. `#n`, the occurrence among the remaining ties. This is a weak identity, marked in the registry
     and pinned by the user's confirmation.
- **The build refuses** any source in which two characters end with the same ID. It never resolves
  silently.

**`SpeciesId`** = `<source>:menu:<canonical menu name>` for a menu species, or
`<source>:roam:<default VariantId>` for a roaming species. Roaming species are keyed by their default
variant rather than a name, so two same-name roamers that aren't grouped never share an ID.

**`MorphId`** (D1) = `<SpeciesId>/<morph key>`. The morph key comes from the file-name pattern
(`stego_<morph><sex>.car` → `moj`), else from the variant's own ID.

**`LinkId`** = `link:<slug>`. It is fixed when created and **never changes when the owner changes**
(fixes F9).

**Fingerprint:** each variant stores a hash of its source block and its model bytes. It is used for
change detection, **not identity**.

**How IDs fare under mod updates:**

| Mod update | ID |
|---|---|
| Entries reordered, renamed, re-statted or re-rated; entries added | Unchanged |
| Combine renames or renumbering; load order | Unchanged |
| Model content changed, same path | Unchanged; fingerprint flags "source changed" |
| Model file renamed or moved | **Lost.** The registry proposes a rebind (same source, name, AI, rig and texture similarity). The user confirms, and the old ID is kept as an alias |
| Qualifier changed (per-area model, name, tie order) | Lost for qualified IDs only; rebound the same way |

So IDs **cannot collide within a build**, because the build refuses ambiguity. They survive every
update except a moved model. That case is detected and needs one confirmation; nothing is ever bound
silently.

### 3.3 Data model (sketch)

The types are platform-independent: registry discovery in `c2-mods::species` (std), and the packed
form plus its runtime view in `c2-formats` / `c2-core` (`no_std` + `alloc`, so they build for the
3DS).

```rust
pub struct Registry { sources: Vec<SourceInfo>, species: Vec<SpeciesEntry>, links: Vec<Link>, candidates: Vec<Candidate> }

pub struct SpeciesEntry {
    id: SpeciesId, source: SourceId, kind: Kind,   // Huntable | Ambient | Aquatic | Flyer (D8)
    display_name: String,                          // the source's menu name ("Stegosaurus")
    record_names: Vec<String>,                     // names its kills were stored under (legacy aliases)
    menu_slot: Option<usize>,                      // the combined game's slot, from the registry, not callNo
    morphs: Vec<Morph>,                            // Morph { id, label, subvariants: Vec<VariantEntry> } (D1)
    default: VariantId,                            // §3.6
    grouping: Grouping,                            // Single | Confirmed { evidence }
    rarity: Rarity,                                // §3.5
    score: ScorePolicy,                            // §3.7
}

pub struct VariantEntry {
    id: VariantId, aliases: Vec<VariantId>, character_index: usize,
    label: String, sex: Option<Sex>, weak_id: bool,
    facts: VariantFacts,          // resolved gameplay stats per context (§3.8)
    source_rules: SourceRules,    // links, conditions, group mode, ratio among siblings: read only
    eligible: Vec<(AreaId, Time)>,// where the source can spawn it (derived)
    source_score: ScoreFacts,     // basescore + per-context sub-block scores, as the source has them
    fingerprint: u64, trophy_token: u64,
}

pub enum Rarity { Original, Custom { morph_weights: Weights, subvariant_weights: Option<Weights>, per_map: Vec<(AreaId, Weights)> } }
pub enum Grouping { Single, Confirmed { evidence: Vec<Evidence>, by_user: bool } }
pub enum Candidate { Probable { variants: Vec<VariantId>, evidence: Vec<Evidence> }, ModelOnly { source: SourceId, file: String } }
pub struct Link { id: LinkId, owner: SpeciesId, members: Vec<LinkMember>, legacy: bool }
```

### 3.4 Grouping evidence (inside one source only)

- **Prerequisites:** same source and the same `ai`. Huntables (AI 10-29) are grouped in the first
  phases. Ambient and water kinds use the same rules later (D8).
- **Declared by the source (any one confirms a group):**
  - **S1, menu binding:** a `callNo` ≥ 0 that is a slot on the source's own menu, **and** the name
    equals that menu name, optionally with a recognised sex suffix. This rules out Genesis Troodon.
  - **S2, slot condition:** an `overwrite`/`addition charN` block for a slot that S1 binds to a
    same-name character.
  - **S3, shared selection:** same name, and members of the same pack group, or of the same spawn
    group under the same conditions.
- **Supporting only** (shown, never sufficient):
  - identical rig
  - a block identical apart from file, score or radar colour
  - file-name patterns
  - the purple radar convention
- **Outcomes:**
  - **Confirmed:** grouped automatically.
  - **Probable:** same name and AI with supporting evidence only (`rauisuchus2`); needs user
    confirmation.
  - **ModelOnly:** offered as a candidate skin (Saurophaganax).
  - **Never grouped:** different source, AI or name.
- **Pairing subvariants (D1):** sexes are paired into a morph by the sex suffix plus the file
  pattern. If pairing fails, each sex stands as its own morph, so nothing is lost. Anachronous `male`
  files are labelled morphs until the user marks them as sexes.
- **Persistence:** user confirmations and rejections are stored by `VariantId`.

### 3.5 Rarity modes

| Mode | Spawning | Determinism | Launcher |
|---|---|---|---|
| **Original mod behaviour** (default) | Unchanged. Every variant keeps its links, order, conditions and selection logic. Grouping changes identity only. | **No new RNG draws, no character reordering.** The same seed gives the same spawn decisions (D12), checked by placement dumps and state hashes (R11). | Per variant: group, randomised or in-turn, ratio beside its siblings, conditions (picked or not, area, time). Optional measured column: "present in N% of simulated hunts" per context, with the hunt count and seed range, labelled **estimate**. Ratios are shown as ratios, never as %. |
| **Custom rarity** (opt-in per species; global, per-map overrides) | Species spawn events stay the source's: all links active, so count, placement, packs and map exclusivity don't change. Each spawned character of the species then has its variant redrawn from the user's weights over the variants eligible there. Weights are set per **morph**; the sex split stays the source's ratio unless subvariant weights are given (D1). Stats are the drawn variant's own (D5). | The redraw uses a **separate RNG stream** seeded from the hunt seed. The main stream and placement stay bit-identical to Original mode; only skins differ (R12). | Weights totalling 100 per distribution (`check_totals`). A notice: "A spawn the mod made as one skin can now be another. The species' total and where it spawns are unchanged, but a skin may now be met where or when the mod never put it (for example an albino-only spawn group producing normal skins)." Restore original deletes the overlay. |

- **Eligibility in Custom mode** defaults to where the source can spawn the variant. Widening it is a
  separate, explicit option.
- **Legacy and cross-mod links** keep today's semantics (D9): the owner's links, a flat member draw on
  the main RNG, and score forced from the owner.
- **New links** (schema 2):
  - Each member species expands by its own Custom weights. If none are set, they are seeded from the
    source's declared ratios and labelled "Custom (seeded)", since a linked species' own tables no
    longer run.
  - Scores stay each variant's own.
  - Redraws use the separate stream.

### 3.6 Default variant

1. The recipe's explicit `default`.
2. Otherwise the first S1-bound variant in source order with links active when its slot is picked.
3. Otherwise the first in source order.

This gives `aerosteon.car`, `ingentia.car`, `carnotaurus.car` and `stego_f.car`. The menu picture
stays the source's `DINOn.TGA` by slot. The 3D preview, portrait fallback, score line and Field Guide
model use the default variant.

### 3.7 Score scaling (D16)

**Source relationship.** At build time, for each species:

- `S_d` is the default variant's top-level `basescore` from the source.
- `S_v` is each variant's.
- Each variant's context scores (`overwrite charN { basescore }` and the like) are kept as the source
  has them.

**User input.**

- **Species score `T`:** the new score of the default variant.
- **Policy, per species:**
  - **Multiplicative** (default): `S'_v = T × (S_v / S_d)`.
  - **Fixed difference** (optional): `S'_v = T + (S_v − S_d)`.
- **Manual override:** a fixed `S'_v` for one variant. It is pinned and never rescaled. Clearing it
  returns the variant to the policy.

Example (picked context): normal 20, albino 50. `T = 100` multiplicative gives normal 100, albino 250.
Fixed difference gives 100 and 130.

**Context scores** follow their own variant by `k_v = S'_v / S_v`, as `set_score` already does within
one block.

**Edge cases:**

| Case | Rule |
|---|---|
| `S_d = 0` | The multiplier is undefined: use fixed difference for that species. The launcher says so. |
| `S_v = 0`, `S_d > 0` | The author gave no score: stays 0 under multiplicative. Fixed difference gives `T − S_d`, clamped (below). |
| Negative `S_d`, `S_v` or `T` | Multiplicative only when `S_d > 0` and `T ≥ 0`; otherwise fixed difference. Clamp at 0 only when every source score of the species is ≥ 0, so sources with penalties keep their signs. |
| Rounding | Compute from **source values**, never from earlier rounded results, so repeated edits don't drift. Round once at the end: to 0.5 in dialect games (as `scale_scores` does) and to whole points in original-engine games, which read `basescore` with `atoi`. |
| Display | Show the author's multiplier from source values ("2.5×"), not one recomputed from rounded scores. |

**Stats are never written by a score change.**

- Health and other balance stats are per-variant edits.
- A species-level health edit applies to the default variant only, unless the user ticks "scale every
  variant the same way". That option uses the same multiplicative machinery from source values.

**Storage.** Schema 2 `[settings.balance]` species entries keyed by `SpeciesId`, with `policy` and
per-variant overrides keyed by `VariantId`.

**Legacy.**

- Schema 1 name-keyed balance items keep today's behaviour: the first same-name block only. The
  launcher shows a notice where that breaks a relationship (F10) and offers "Apply to every skin
  (keep the author's ratio)". Accepting converts the item to schema 2.
- Legacy links keep forcing the owner's score.

### 3.8 Field Guide variant comparison (D17)

**Data.**

- `VariantFacts` comes from the registry, per variant and per context (picked or not). It holds
  `ai`, health, run, walk, jump and swim speeds, aggression, kill distance, smell, hear and look,
  mass, length, scale range, radius, danger flags, the effective score after balance, and trophy
  eligibility.
- It is handed to `c2_core::dhc` with each `Skin` (today `Skin` has id, name and file only).

**Comparison.** A pure `c2-core` function `compare(default, other, rarity) -> Comparison`, shared by
every platform.

- **Difficulty (verified).** Only stats the engine **reads for that animal's AI family** are compared.
  A test fails if a listed stat is not consumed by `DinoInfo`, `Tuning` or the family's parameters.
  Each has a fixed, factual phrasing: "4% less health", "10% slower when running", "detects scent
  sooner", "attacks from 20% farther".
- **Reward.** Score as a multiplier with both values ("scores 2.5×: 50 vs 20 when picked"), and
  trophy or tranquilizer rules if they differ.
- **Rarity.** In Original mode, the source rule in words ("its own spawn group, randomised; may appear
  unpicked on any map"), plus the simulated estimate if computed (labelled as such). In Custom mode,
  the user's weight.
- **Other differences.** Keys that differ but aren't verified to affect play: "other source
  differences (effect not verified)".

**Thresholds.** A difference is meaningful when it is ≥ 5% relative (≥ 0.5 absolute for small
integers), or any change for categorical values. No meaningful difficulty difference gives
"Appearance only: same stats as the default". That is the Genesis case.

**No assumptions.**

- Rarity and reward never imply strength.
- An overall word ("harder", "easier") appears only when every verified difficulty difference points
  the same way. Otherwise the summary says "mixed differences".

**Presentation.**

- The skin box strip shows one line when the focused or shown skin differs, for example: "Albino:
  4% less health, 10% slower; scores 2.5×; rarer (own spawn group)".
- The file lists the details.
- Undiscovered skins stay `???` with no facts.
- Comparison is always against the species' default variant. For Genesis, with sex subvariants,
  male vs male and female vs female are compared first.

### 3.9 Consumers

- **Combine.** Names and character order are **unchanged** (F12, D15). Registry slot bindings are
  written explicitly (`menuSlot`), so presentation and targeting stop depending on names or bare
  `callNo`.
- **Hunt menu.** One entry per source species (D3). Roaming species are offered per species, and
  picking one picks what the source's own pick did: only the character(s) the source binds to that
  slot. No new spawns (D2).
- **Runtime.**
  - `VARIANTS.TOML` version 2 holds species, morphs, variants, links, modes, weights, scores and
    tokens.
  - In Original mode it is identity only.
  - The PC loads it, and the 3DS and Wii U read a cooked form later (D7).
- **Record (D13).**
  - A kill, death or scan keeps `animal` = the species' display name (legacy readers) and `skin` = the
    full `VariantId` of the character actually encountered.
  - `record_names` aggregates older names (`Aerosteon (anachronous)`).
  - Existing kills with legacy member ids keep working.
- **Trophies (D13).**
  - Each variant has a token. For new IDs it is `hash("v2", VariantId)`, **excluding model bytes**, so
    a model update doesn't orphan trophies.
  - Legacy link tokens keep their derivation.
  - `remap_trophies` resolves the token, or an alias's, to the actual variant.
- **Field Guide.** Skin sets come from the registry, so skins from all origins appear, along with the
  comparison (§3.8).

---

## 4. Migration

| Area | Today | After | Migration |
|---|---|---|---|
| Tracked recipes | No `[[variants]]` in `recipes/` (verified) | Unchanged | None |
| Schema 1 recipes with `[[variants]]` | Flat groups | Same ids, tokens and semantics (D9) | Optional "Convert to a species-registry link" on the Balance page (D50, §8.20): each behaviour difference shown first; trophies kept |
| Schema 1 balance by name | First same-name block | Same (D9) | Optional "Apply to every skin" (§3.7) |
| New features | — | Schema 2, written only when used (D4). Older builds refuse schema 2 (`schema.rs`) | The launcher warns before upgrading a recipe |
| Vanilla and unmodified recipes | — | No registry data packed | None. Byte-identical packs (R14) |
| Anachronous or Genesis as base | Duplicates separate | Original-mode groups: identity only | Records gain the full `skin` going forward |
| Combined games | Albino named on the menu | Names unchanged; presentation via the registry | Kills under both names aggregate via `record_names`. Order unchanged, so index-based trophies stay valid |
| Trophies | Tokens for link members only | Tokens for every grouped variant | None for existing trophies; F9 fixed for new links |
| Saves | `trophy0N.sav` | Unchanged | None |

---

## 5. Implementation phases

**Rollout rule (D15).** Phases P1-P4 run in **shadow mode**: the registry is built and reported, and
the existing paths keep driving menus, spawning, records and saves. A per-instance developer setting
(`species_registry`, off by default) switches consumers over. It becomes the default only after P5's
validation gate passes on Anachronous and Genesis.

| Phase | Scope | Changes behaviour | Tests / gate |
|---|---|---|---|
| **P0a Fixtures and baselines** | Synthetic fixtures: Anachronous-like (duplicate names, `callNo`, `charN` albino in its own group, roaming pair with complementary ratios, per-skin stats), Genesis-like (sex suffix, 8×2 morphs, shared pack, Troodon `callNo` 0), Fallen-Kings-like (`blank.car` + per-area models), CClassic-like (shared model path). Local baselines under `pc-ver/(testing)/`: `c2-parity spawns` tables, placement dumps per seed, regression state hashes, for vanilla, Anachronous and Genesis, alone and combined | No | Fixtures parse; baselines recorded |
| **P0b Saurophaganax investigation (D11)** | Build the add-on alone and in a combined instance. Record which `.car`, `_Res` copy (`C+`, `C2`, `ME_Res`) and `DINO9`/`CALL9` win, against the readme's intent. Characterization tests pinning **today's** result. Findings to `DECISIONS.md`; a fix only as a separate, approved change | No | Characterization tests |
| **P1 Registry (shadow)** | `c2-mods::species`: discovery, IDs with qualifiers and collision refusal, evidence, morphs and subvariants, defaults, eligibility, facts, score facts. `c2-pc mods species <game>`: a report of species, evidence, candidates, and how today's name lookups differ from the registry's | No | R8, R9, R21, R22; ID stability tests (reorder, rename, stat change, moved model → rebind proposal) |
| **P2 Score scaling (pure)** | §3.7 as functions over registry score facts: policies, overrides, edge cases, rounding | No | R23-R26 |
| **P3 Comparison (pure)** | §3.8 `compare` with the consumed-stat test | No | R27-R29 |
| **P4 Packed v2 (shadow)** | `VARIANTS.TOML` v2 written beside v1 data. A runtime loader that reads it, maps it onto species, and **asserts** it matches today's slots, names and spawn links in a hunt (logged, not acted on) | No | R11 on all baselines; load and assert tests |
| **P5 Validation gate** | Switch consumers behind `species_registry`: presentation (preview, portrait fallback, score line, guide model) via the registry; roamer de-duplication by species; `menuSlot` from registry bindings (F5); record and trophy variant identity; Field Guide skins from all origins + comparison UI | Behind the flag only | R1-R7, R10, R11, R13-R20 against Anachronous and Genesis (alone and combined), hand tests in `testing-needed.md`. Then the flag defaults on, recorded in `DECISIONS.md` |
| **P6 Score scaling in builds** | Schema 2 balance by species; multiplicative and fixed-difference application; legacy notice and conversion | Recipes that opt in | R23-R26 on real data; R14 |
| **P7 Custom rarity runtime** | Separate RNG stream, morph and subvariant weights, per map, eligibility | Opt-in only | R12, R13 |
| **P8 Launcher: Species & Variant Manager on Add-ons (D10)** | Per source mod: species → morphs → subvariants. Origin badges (Detected / Confirmed by you / Candidate / Linked). Default, evidence, confirm or reject, maps and times, rarity mode with source rules and optional estimates, score policy with author multipliers, stats comparison, Restore original. "Cross-mod links" holds today's cards and their migration. Removed from the Balance page; Balance links here for animals with skins | UI | R18, R20, R30; editor model tests |
| **P9 Cross-mod links on the registry** | Links by `SpeciesId`, a fixed `LinkId`, seeded Custom weights, unlisting by ID | Links only | R15, link remove/restore round trip |
| **P10 Android** | Inherits the PC library; touch checks for the manager-made data in the Field Guide | — | Hand tests |
| **P11 3DS, then Wii U** | A cooked registry (identity, records, trophies, Field Guide where present). Lift `validate.rs:537` for Original mode first, then Custom | Per platform | Cook check, hardware tests |
| **P12 Ambient and water animals (D8)** | The same registry rules for kinds outside AI 10-29 | Per kind | Fixtures; R11 |

Each phase is its own commit, with a `DECISIONS.md` entry. Hand checks go in `testing-needed.md`.
P5-P7 touch the Field Guide files that currently carry uncommitted work (`skin_box.rs`, `guide.rs`,
`specimens.rs`). They start only after that work is committed.

---

## 6. Regression cases

| # | Case | Expectation |
|---|---|---|
| R1 | Anachronous combined: Aerosteon | Default `aerosteon.car` in the menu, preview and Field Guide; score line 20 when picked; albino listed as a skin |
| R2 | Same: Ingentia | Default `ingentia.car`; three skins |
| R3 | Same: roaming Carnotaurus | One Hunt entry; `carnotaurus2.car` a skin; area-4 exclusivity and spawn decisions unchanged |
| R4 | Anachronous + Genesis combined | Two Carnotaurus species, never auto-linked; separate groups, records, guide files |
| R5 | CClassic MEE's two `Carnotaurus (CClassic MEE)` | Grouped only on S1-S3; else flagged; IDs distinct despite shared names |
| R6 | Genesis: `Stegosaurus` | Model `stego_f.car`, score line, 8 morphs × 2 subvariants, all 16 entries' stats and links unchanged |
| R7 | Genesis: picking Stegosaurus | First characterise today's behaviour (F5). With the registry, Troodon is not grouped, and is not picked unless the source binds it |
| R8 | Synthetic same-name, same-AI pair without S1-S3 | Probable, not grouped |
| R9 | Synthetic identical rigs, different names | Not grouped |
| R10 | Anachronous albino after grouping | Health 25, `runspd` 1.9, basescore 50 kept; scored by its own rules |
| R11 | Original mode, every baseline | Identical placement dumps per seed, `c2-parity spawns` tables and state hashes (D12) |
| R12 | Custom mode, fixed seeds | Positions, counts and packs identical to Original mode; only variants differ; weights followed over many seeds |
| R13 | Custom weights not totalling 100; Restore original | Build refused naming the map; restore returns R11's results |
| R14 | Vanilla and every tracked recipe without new keys | Packs byte-identical; state hashes unchanged |
| R15 | Existing fixtures (`c2-mods/tests/variants.rs`, `standalone_variants.rs`, `variant_catalog.rs`, the `c2-pc` variant load test) | Pass unchanged; legacy tokens unchanged |
| R16 | Trophies saved before (token and index-based) | Same model; no `ctype -1` |
| R17 | Records with kills under `Aerosteon (anachronous)` | Counted in the Aerosteon file |
| R18 | Saurophaganax A/B/C | Candidates only; never spawned without a Custom choice; P0b characterization holds until a fix is approved |
| R19 | Field Guide | Every resolved skin from legacy links, user confirmations and source-native groups |
| R20 | Launcher, Original mode | No ratio shown as a percentage; estimates labelled with hunt count |
| R21 | IDs: `blank.car` sharers, shared model paths | Distinct IDs via qualifiers; an unresolvable tie refuses the build with both entries named |
| R22 | IDs under updates (synthetic) | Reorder, rename and re-stat keep IDs; a moved model yields a rebind proposal and an alias, never a silent bind |
| R23 | Score ×: normal 20 / albino 50, `T = 100` | 100 / 250; context scores scaled per variant; stats unchanged |
| R24 | Fixed difference, same input | 100 / 130 |
| R25 | Manual override on the albino, then `T` changes | The albino stays at its pinned value; clearing the pin restores the policy |
| R26 | `S_d = 0`; negative scores; whole-point vs 0.5 rounding; repeated edits | Falls back to fixed difference with a notice; signs kept; no drift after N edits |
| R27 | Comparison: Anachronous albino vs normal | Lists health and run-speed differences, reward 2.5×, rarer (own group); no overall "harder" unless all verified differences agree |
| R28 | Comparison: Genesis morphs | "Appearance only"; rarity line from the source rule |
| R29 | Comparison: a stat not consumed by the engine | Under "other differences (effect not verified)", never as difficulty |
| R30 | Balance UI, schema 1 recipe with a name-keyed score on a multi-skin species | Notice shown; conversion keeps the author ratio |

---

## 7. Resolved questions

Revision 2's questions are decided:

1. Context for the comparison and the score line: D18.
2. Morph labels: D19.
3. Measured estimates: D20.
4. Rebinding after a moved model: D21.

---

## 8. Implementation record (P1-P4, shadow mode)

### 8.1 Where it lives

| Phase | Code | Tests |
|---|---|---|
| P1 registry | `c2-mods/src/species.rs` and `species/` (`ids`, `group`, `morph`, `facts`, `rebind`, `report`) | `species/tests.rs` (P0a fixtures: Anachronous-, Genesis-, Fallen-Kings- and CClassic-like), `ids`, `morph`, `facts` unit tests |
| P2 score scaling | `c2-mods/src/species/score.rs` (`scale`, `Settings`, `Policy`, `Rounding`) | `score/tests.rs` (R23-R26) |
| P3 comparison | `c2-core/src/variant_compare.rs` (`facts`, `compare`, `score_line`, `Rarity`) | `variant_compare/tests.rs` (R27-R29, the consumed-stat check, D18 score line) |
| P4 packed v2 | `c2-mods/src/species/packed.rs` (`pack`, `check`, `infer_prefix`); `c2-pc/src/species_cli.rs` | `species/tests.rs` (mapping, round trip, load check) |

Commands:

- `c2-pc mod species [ID=]GAME_DIR... [--combined BUILT_GAME_DIR]`: the registry report; with a
  built game, where today's name lookups differ from the registry.
- `c2-pc recipe build R.toml ... --species-registry` (also `play --recipe`): writes
  `HUNTDAT/SPECIES.TOML` and prints unresolved rebinds against the previous build's file.
  `recipe verify` prints them too when the recipe's pack folder has one (D21).
- At hunt load, a pack's `SPECIES.TOML` is checked against the loaded `_RES.TXT` and the result is
  logged. Nothing acts on it.

### 8.2 Choices made while implementing

- **Packed v2 is its own file.** `HUNTDAT/SPECIES.TOML`, beside `VARIANTS.TOML`, written only with
  `--species-registry`. Packs stay byte-identical by default (R14); verified on Anachronous: the
  only difference between the two builds is that file. It is serde TOML in `c2-mods`, like v1. The
  `no_std` cooked form waits for P11.
- **Facts come from the engine's own path.** `variant_compare::facts` runs `DinoInfo::from_def`,
  `mee::tune` and the family's parameters (`HerbivoreParams`, `CarnivoreParams`, `SmallParams` with
  `Tuning`, or `MeeInfo` for ported AIs). A stat the family does not read is `None`; a key that
  reaches no read stat is an "other difference". The registry keeps each variant's resolved block
  per context (no area or time condition; nothing picked / its slot picked).
- **Details and warnings (D26).** `Comparison::details` lists every verified difference;
  `difficulty` keeps the meaningful ones (≥ 5% relative, or ≥ 0.5 absolute when the default is 0
  or an integer under 10). R27's albino lists 26 → 25 health in the details and warns only about
  the 10% slower run. Verified differences that are all below the threshold read "minor stat
  differences only".
- **Pack leaders.** As `Herd::place_mee` places, a pack type's first member leads it whatever its
  `ratio` (Anachronous normals use `ratio = 0`). Eligibility and S3 follow that.
- **Fingerprints** hash the block without its top-level `file`, plus the model bytes, so a moved
  model with unchanged content is reported as "same content, moved" in a rebind proposal.
- **Combined builds.** The combine's file prefix is inferred, including nested ones
  (`mods/files/mods/<slug>` when a combined game is combined again). The load check compares names,
  files, menu slots and every source link without an area condition (kinds and ratios, under any
  condition), because the combine renumbers groups and slots, ties links to its areas and drops
  links of areas a recipe leaves out.
- **Defaults** (§3.6) use the picked context for "links active".
- **Rarity text** never calls a skin rarer without a simulated estimate; the source rule is shown
  in words.
- **Not yet registry sources:** add-ons (loose and collections). P1-P4 cover the base game and
  standalones.

### 8.3 Registry findings on real data

Run locally on Anachronous release 5 and Genesis Redux 2.0, alone and in a combined build (reports
under `pc-ver/(testing)/species-registry/`).

- **Anachronous:** 62 characters, 36 huntable, 20 species, 13 of them grouped, no weak IDs. Every
  menu species' default is its normal skin (`aerosteon.car`, `ingentia.car`, ...). One probable
  candidate: `rauisuchus2.car` (own spawn group 1; supporting: file pattern, purple radar, same
  rig). The roaming Carnotaurus pair groups on spawn group 7 under `overwrite area4`. One unused
  model, `models/ambients/kyhytysuka.car`.
- **F1 is wider than Aerosteon.** In a combined build, six Anachronous menu entries resolve by name
  to an alternate skin: Aerosteon (albino), Bonapartesaurus (`bonapartesaurusmale.car`),
  Austroraptor, Irritator, Mapusaurus and Agustinia (their `2` skins).
- **Genesis:** 123 characters, 108 huntable, 30 species, 8 grouped. The main roster pairs into
  8 morphs × 2 sexes for Stegosaurus (keys `stego`, `moj`, `cin`, `jung`, `leuc`, `pie`, `mela`,
  `alb`), with every menu name missing from the characters (F4: today's lookup finds nothing for 7
  of the 9 menu species). The secondary roster (Troodon's 16 entries, Amargasaurus, Gigantoraptor)
  is **not grouped**: each entry has its own inline spawn group, so S3 does not apply; they are 17
  probable candidates awaiting confirmation. Utahraptor's sexes group on pack group 3. Six
  unreferenced models: `stego_df/dm`, `anky_hf/hm`, `dilo_tf/tm`.
- **Genesis inside a nested combined game:** its menu entries (`Stegosaurus`, listed twice) resolve
  by name to the base game's characters, so its Field Guide model, preview and score line come from
  another source.
- **Fallen Kings Beta 3.35** (standalone, local install; measures and fixes in §8.27): 113 characters,
  87 huntable, 91 species. It exposed four detection limits, all fixed: repeated `/` in model paths
  (`A//b.car`), 61 characters sharing the `blank.car` placeholder, skins that exist only on areas the
  game lacks, and hunt menus declared as categories (`callNo = -5`, no species-owned slot), which
  left 64 identities unresolved (now 6). Candidates 152 → 53, 44 of them model-only files no character
  names, which are optional content rather than defects. Eleven blocks change name, AI or model per
  area (VM-CONTEXT, not done); that mods ship models no entry uses is a property of the mod, not a
  detection error.
- **Determinism (D12):** the same seeds give identical placement with and without `SPECIES.TOML`
  (Anachronous, area 1, seeds 3 and 11).
- **Engine reads (fixed separately, D28):** `CharacterDef` read `smell` but not `smellK`, which the
  Modder's Edition reads (`ReadCharacterLine`, default 0) and our Ice Age, Triassic and standalone
  conversions write. Every dialect animal therefore had smell 0 and never smelled the hunter. It
  now reads both spellings, last one wins, as the original's `strstr(line, "smell")` did; the
  comparison treats `smellK` as the smell stat.
- **Tooling (fixed separately):** `c2-parity spawns` and `mee-sim` passed menu slot + 10 as
  `Hunt::picked`, which takes plain slot bits, so `--picked 0` picked slot 10 and `--picked all`
  left slots 0-9 unpicked. Now plain slots, out-of-range slots refused, and the placement loop is a
  tested function (`spawns::simulate`). Revalidated: F8 (nothing picked) is unchanged, 43% and 19%;
  F5 is now confirmed (above). The `mee-sim` checks cited in `DECISIONS.md` ran with nothing picked
  and are unaffected.

### 8.4 Pending

- **D28, `smellK` (fixed in `d5d99a3`):** its gameplay still needs testing against the original
  Modder's Edition, in particular scent detection distances and AI reactions (who notices, from how
  far, and whether they flee or charge), on the same maps and wind.
- Roamer de-duplication is decided against for now (D39).
- Rebinds and identity corrections are recipe answers, listed in the launcher (D41, D42).
- The gate is active by default (D40); P5's hand checks (`testing-needed.md`) still need doing.
- Add-on `ME_Res`-style entries: paired with the Carnivores 2 copy's files on a Modder's Edition
  base (§8.8).

### 8.5 Add-on discovery (D29)

- **Provenance.** The written `_RES.TXT` has none, but the build does: `Pack::merged.applied` lists
  each mod's changes in order, base characters keep their indices, a replacement takes the replaced
  character's index, new characters are appended in load order, and later steps only append keys
  (`menuSlot`, `nativeAI`) or, with a recipe `skip`, remove blocks without reordering. The registry
  therefore reads add-ons from the in-memory `Pack` at build time
  (`c2-mods/src/species/addon.rs`, `discover_addons`), and `follow` carries the merge's indices onto
  the written file by an in-order match of name and file. The combine's output is unchanged.
- **IDs.** `<recipe source ID>` or `<recipe source ID>/<collection child folder>`, from
  `ModSource::variant_origin`, so load order never changes them (tested by swapping the order).
  Without a recipe (`--mod` builds) the folder's slug is used and the report says so. Source-ID
  collisions are named (`id_collisions`), never resolved silently.
- **Characters.** The blocks an add-on adds or replaces, exactly as written, read against the
  combined game's spawn and pack tables. Grouping stays inside the add-on: its two same-name
  characters without S1-S3 are a probable candidate. Its `.car` files no entry uses are model-only
  candidates.
- **Relationships, reported only** (huntable animals): replaces a combined character; superseded by
  a later source that changed the same character; a model file also provided by other sources (with
  the one the game loads); a character with the same name in another source.
- **Packing.** `packed::Mapping::Indices` places add-on variants by the merge; they are claimed
  before prefix matching, so a stats-only replacement (same model file) is never also mapped to the
  base character it replaced.
- **Commands.** `c2-pc mod species --base GAME [--overlay DIR] --mod ADDON...` builds in memory and
  reports the base and each add-on; `recipe build --species-registry` includes add-ons.

Real data (reports under `pc-ver/(testing)/species-registry/addons/` and `multi/`):

- Seven add-ons (Saurophaganax, Anatotitan, Majungasaurus, Indoraptor, two Carcharodontosaurus
  add-ons, Dracorex) over Carnivores 2 and over the Modder's Edition: every add-on its own source,
  no source-ID collision, no weak ID, 0 check mismatches.
- **Two unrelated Carcharodontosaurus add-ons** share the character name, so the merge keeps only
  the later one; the earlier is reported as superseded. Today's merge behaviour, not changed. The
  launcher's Variant manager lists such characters above its cards ("Replaced by a later add-on"),
  from `variants::Catalog::replaced` (`species::addon::superseded`, the same replay of the merge);
  both stay listed as their own sources and are never linked (D34).
- On Carnivores 2, original-engine add-ons take over a slot (Saurophaganax replaces the T-Rex,
  Indoraptor the Spinosaurus, Dracorex the Ankylosaurus), reported as replacements.
- Model-only candidates: Saurophaganax's three variant models, Indoraptor's `indo_alt.car`.
- A recipe build with the base, Anachronous and Genesis as standalones and four add-ons: 156
  variants, 0 check mismatches; the only difference from a plain build is `SPECIES.TOML`; same-seed
  placement identical; the hunt-load check logs "156 variants match the loaded game".

### 8.6 Saurophaganax (P0b)

Reproduced with the real add-on over Carnivores 2 and over the Modder's Edition, and in a recipe
build:

| Read from | Model (`Phaganax4.car`) | Menu picture and text | Entry | `ME_Res/` |
|---|---|---|---|---|
| Download folder (one loose add-on) | `C+` copy (first in path order) | `C+` copy: the Carnivores+ art | `C+` | Not taken |
| Folder with the copies (a collection of 5) | `C2` (loaded after `C+`) | `C2` copy | `C2` | Left out: no model of its own |

- The real `C+` and `C2` models and entries are byte-identical; only the pictures and menu text
  differ. On the Modder's Edition the original-engine entry (health 257) is used, with the T-Rex's
  animations and spawn tables, instead of `ME_Res/`'s (health 1024, the dialect's own keys).
- The runtime model and the Field Guide model are both the entry's `phaganax4.car` (the winning
  copy); the menu portrait is the winning copy's `DINO9` (renumbered on a Modder's Edition base).
- The variants' models are added as new files with no entry; their pictures are left out.
- Classification: a merge/lookup characteristic. The loose reader recognises "Carnivores+" and
  "Carnivores 2" folder names, not `C+`/`C2`, so it neither drops the `C+` copy nor prefers `C2`.
- This table is the baseline before the correction in §8.8 (commit `b2dd1ef` pinned it); the
  header of `c2-mods/tests/saurophaganax.rs` keeps it for review.

### 8.7 P5: registry-backed menu identity (F5)

**Code.**

| Part | Code | Tests |
|---|---|---|
| Identity type, `-2` marker | `c2-formats/src/mee.rs` (`MenuIdentity`, `menu_identity`, `MENU_SLOT_UNSELECTABLE`) | `mee.rs` `identity_tests` |
| Roamers skip unselectable | `c2-core/src/mee.rs` (`roamers`) | `mee.rs` (`an_unselectable_animal_is_never_picked_by_a_reused_call_number`) |
| Resolution | `c2-mods/src/species/identity.rs` (`resolve`, `Resolution::apply`, `report`) | `identity/tests.rs` (Genesis base and combined, unresolved, disabled, superseded, no-op game) |
| Build gate | `c2-pc/src/mods_cli.rs` (`SpeciesMode`), `c2-pc/src/species_cli.rs` (`apply_identity`) | `c2-pc/src/species_identity_tests.rs` (off, shadow and active builds; R7 on the built game) |
| Placement fingerprint | `c2-parity spawns --hash` (per column, every seed's type, position, heading and scale) | `spawns/tests.rs` |

**How it works.** An active build reads the final `_RES.TXT` before it is written, maps the
registry onto it as `SPECIES.TOML` does, and compares each huntable's identity today (with no
area, time or slot condition) with the registry's (D32, D33). A menu species' combined slot is the
one its variants share today, because the combine renumbers slots. Changed identities go into a
`_RES.TXT` layer; the build log lists every change, unresolved entry and disabled variant. At
hunt time `spawn_picked_anywhere` already turns a slotless animal's identity into `-1`, so an
unselectable animal is not a target, not on the radar as picked, not in the target list, and
answers calls by its own `callNo` as before. Radar presentation is a separate layer (authored `radar`, `radR/G/B`, `Mystery`, and the "Secret dinos on radar" setting, DECISIONS D60/D61): it never decides identity, so a picked animal with `radar = FALSE` (Bilewaters' Hornet, Fallen Kings' Callovosaurus) keeps its binding and is only drawn blue, or hidden with the setting off.

**Real data** (results under `pc-ver/(testing)/species-p5/`). Each recipe was built off, shadow
and active from a clean worktree.

| Build | Identities | Changed | Files that differ |
|---|---|---|---|
| Anachronous (standalone, as base) | 23 selectable, 13 roaming | 0 | Shadow and active byte-identical; off differs by `SPECIES.TOML` only |
| Genesis Redux 2.0 (standalone, as base) | 86 selectable, 1 roaming, 21 unselectable | 21 | Active vs shadow: 21 added `menuSlot = -2` lines in `_RES.TXT` |
| Base + Anachronous + Genesis + 4 add-ons | 121 selectable, 13 roaming, 21 unselectable, 1 unresolved, 1 disabled | 21 | Same 21 lines (Genesis's slot is 19 there) |

- **The 21 unselectable entries** are Genesis's secondary roster: Troodon (16 entries),
  Amargasaurus (2), Gigantoraptor (2) and Utahraptor (M). Each has `callNo = 0` (the Stegosaurus
  slot) and no binding. Utahraptor (F) has no `callNo` and was already a roaming animal; it stays
  one, so the hunt menu is unchanged.
- **Unresolved (kept):** in the mixed build, Anachronous's map-exclusive Carnotaurus
  (`models/mapexc/carnotaurus.car`) was slot 26. The merge wrote that slot by menu name, not
  its own `callNo`, so the registry did not change it. This was a merge bug, fixed in §8.11; the
  mixed build now has 0 unresolved and 14 roaming identities.
- **Disabled:** the earlier Carcharodontosaurus add-on's character, replaced by the later add-on
  with the same character name (D34).

`c2-parity spawns`, off vs active:

- **Nothing picked:** identical tables and identical placement fingerprints for every column on
  all three builds (100 to 2000 hunts).
- **Anachronous:** identical placement for nothing, slot 0 and every slot picked.
- **Genesis, Stegosaurus picked (`--picked 0`, 20,000 hunts):** only the 21 rows change. Each now
  appears exactly in the area/time cells its own rules give it unpicked (Troodon at night on
  areas 1, 4, 5, 6 and 8; Amargasaurus on area 1 by dusk and day; Gigantoraptor on area 6;
  Utahraptor (M) on area 7), with the unpicked mean counts to within 0.1. Before, each was in
  every cell. Every other row is identical. The same holds with every slot picked.

**Gameplay differences with the active gate** (none without it):

- Picking Genesis Stegosaurus no longer brings the 21 secondary-roster animals to every map, and
  they no longer count as targets (radar colour, target list, the target-placement log). Their
  kill score is unchanged: dialect games never halve a non-target's score. They still spawn where
  and when their own rules put them, picked or not, and still answer the call they answered
  before.
- In those hunts the other animals' counts are unchanged, but their exact positions differ: the
  main random sequence no longer includes the removed placements.
- In the mixed build with every animal picked, each picked animal from another source that comes
  to a Genesis map through the shared "picked animals on any map" group is placed about once more
  (for example 3.0 to 4.0 per hunt). That group is sized by every picked animal but shared only by
  those without their own picked spawns on the map, so it no longer has 21 extra members.
- Survival pricing: an unselectable animal is priced as a roaming one (no menu slot) instead of as
  Stegosaurus.

Console packs: the 3DS and Wii U cookers still read a slotless huntable as roaming. Registry
builds are PC-only (`validate.rs` refuses variants on consoles), so they never see `-2`; a cooker
change belongs with P11.

### 8.8 Saurophaganax: per-engine copies (D35)

**Which files each engine should use**, from the add-on's own evidence:

| Evidence | `C+/` | `C2/` | `ME_Res/` |
|---|---|---|---|
| Menu picture `DINO9` | 733x208 | 357x208, as Carnivores 2's and the Modder's Edition's own `DINOn.TGA` | none |
| Call picture, call sounds, model | identical to `C2/`'s (sounds and model byte-identical) | | none |
| Menu text `DINO9.TXM`/`.TXU` | without the kill hint | with "To kill it shoot the eye or the back of the skull." | none |
| Entry | original-engine keys (`runspeed`, `kradius`), health 257; identical to `C2/`'s | same | Modder's Edition keys, health 1024, its own animation indices (those of the Modder's Edition's T-Rex: run 0, walk 1, roar 2, swim 3, look 4/5, smell 6/7, die 8, eat 9) |

The readme says to place the files in `HUNTDAT` and replace the entry of the given AI; it does
not name the copies. `C+` is Carnivores+, a different game, which no supported base is. So:

| Base | Model, calls, pictures, text | Entry |
|---|---|---|
| Carnivores 2 (original engine) | `C2/` | `C2/` |
| Modder's Edition | `C2/` | `ME_Res/` (keeps the T-Rex slot's spawn tables, as the readme's "replace" implies, and takes a slot of its own like every Modder's Edition add-on) |

`C+/` is used on neither. An add-on that ships only a `C+/` copy is unaffected (nothing to choose).

**Reader correction** (`c2-mods/src/loose.rs`, `pack.rs`):

- Bare `C+` and `C2` folder names are recognised as Carnivores+ and Carnivores 2 copies, like
  "Carnivores+ version" and "Carnivores 2 version" already were, so the Carnivores+ copy is left
  out beside a Carnivores 2 one (with a merge-report note), at any depth.
- An entry in a Modder's Edition folder (`ME_Res`, `me res`, or a name with `mee`/`modder`) counts
  as the Modder's Edition's entry, as one introduced so in prose already did: taken on that base,
  ignored on the original's.
- A folder whose subfolders are one add-on's per-game copies (a Carnivores 2 copy beside a
  Carnivores+ copy or a Modder's Edition entry folder) is one add-on, not a collection, so the
  download folder and the folder with the copies read the same.

**Real data** (`pc-ver/(testing)/species-p5/sauro/`): the real add-on built before and after, from
both folders, over Carnivores 2 and over the Modder's Edition.

| Base | Before: download folder / folder with the copies | After: both folders |
|---|---|---|
| Carnivores 2 | `C+` picture, call picture and text / `C2`'s; entry health 257 | `C2` picture, call picture and text; entry health 257 |
| Modder's Edition | `C+` / `C2` files; the original-engine entry with the T-Rex's animations, speeds, idle groups and camera keys (health 257, `runspd` 2.49) | `C2` files; `ME_Res/`'s entry (health 1024, `runspd` 1.70, `wlkspd` 0.42, `scale0` 1250); T-Rex spawn tables kept |

- After, the two folders give the same game apart from the add-on's folder name under `MODS/`.
- **Also fixed:** before, the folder with the copies on a Modder's Edition base wrote Variant A's
  Carnivores+ menu and call pictures over the base's own slot-9 `Dino9.tga` and `Call9.tga`.
- The variants' models are still added with no entry; their pictures are still left out. The
  registry still lists them as model-only candidates (R18); the recipe build with the add-on maps
  156 variants with 0 check mismatches.
- **Dromeo & Ovi** (same author, same convention): its Dromeo ships `C+/` and `C2/` with
  different models (`dromeomortal.car`, which the readme ties to "mortal zones", and
  `dromeo.car`), slightly different senses (`smell`, `hearK`, `lookK`) and 733x208 against
  357x208 menu pictures. Before, the `C+` entry, model and picture won by path order on
  Carnivores 2; now the `C2` copy's. A scan of the local add-on libraries found no other folder
  the new rule matches (one folder whose name holds both "carnivores2" and "mee" is excluded: the
  two copies must be different folders).
- **Gameplay differences:** on Carnivores 2, the menu shows the Carnivores 2 art and text (with
  the kill hint) when installed from the download folder. On the Modder's Edition, the
  Saurophaganax plays with its author's Modder's Edition values: 4x the health (1024), slower
  (run 1.70 instead of the T-Rex's 2.49, walk 0.42, swim 0.55), larger (`scale0` 1250, `scaleA`
  425), and without the T-Rex's idle groups and kill-camera keys (`CamYLand` and the like, engine
  defaults instead).
- **Registry IDs:** read from the folder with the copies, the add-on is now one source
  (`<id>`), not five (`<id>/C2`, ...). Rebind proposals compare sources with the same ID, so a
  previous build's `<id>/C2` entries get none; they are simply not written again. Nothing reads
  `SPECIES.TOML` for records, trophies or saves yet, so nothing is lost.
- Tests: `c2-mods/tests/saurophaganax.rs` (both folders, both bases), `loose.rs`
  (`short_per_game_copy_folders_are_recognised`, `the_c_plus_copy_is_left_out_beside_c2`).

### 8.9 P5: records, Field Guide skins, hunt setup and candidate confirmations (D36-D39)

**Code.**

| Part | Code | Tests |
|---|---|---|
| Per-instance gate and answers | `c2-mods/src/species/settings.rs` (`[settings.species]`), `recipe.rs`, `classic.rs` (`Advanced::SpeciesRegistry`, off in Play Vanilla) | `settings` tests, `classic` tests |
| Candidates and confirmations | `c2-mods/src/species/confirm.rs` (`candidates`, `apply`); `packed.rs` (`active`, `animal`, `menu_slot`, `models`, `confirmed`, `record_names`) | `confirm/tests.rs` |
| Source registry for the launcher | `c2-mods/src/species/source.rs`; `variants::Catalog::species` | `tests/variant_catalog.rs` |
| Record identity | `c2-core` `Species::record_as`, `Hunt::record_name`; `c2-pc/src/species_play.rs` (`record_identity`) | `game/tests/hunt_record.rs`, `species_play/tests.rs` |
| Field Guide | `species_play.rs` (`guide_skins`, `default_character`, `menu_animal`); `c2-pc/src/menu/specimens.rs` | `species_play/tests.rs`, `species_identity_tests.rs` |
| Launcher | `c2-launcher/src/recipe_edit/instance/variants/registry.rs` (in the Variant manager) | build only; hand checks |

**How it works.**

- A build reads the recipe's `registry` (or the command line's, whichever is higher). An active
  build marks `SPECIES.TOML` `active = true`, applies the recipe's confirmations to it, and gives each
  species its record name and, for a menu species, its combined menu slot. Identity is still
  resolved from the sources alone, so confirmations never touch the game files.
- At hunt load an active registry tags each mapped character: kills, scans and deaths are kept
  under the species' name, with the variant ID as the skin when the species has two or more skins.
  A legacy `[[variants]]` group's own names win.
- The Field Guide adds one skin set per registry species with two or more skins (variants in morph
  order, then confirmed model-only skins), after the legacy groups. A menu slot's file takes its
  registry species' name, model and facts (its default variant), not a name lookup (F1, F4).
  Registry species with no file of their own (Genesis's secondary roster) become files once found,
  as secret animals do.
- The hunt setup follows: its carousel previews use the Field Guide's model, and the portrait
  fallback and the "Score when killed" line take the slot's default variant
  (`species_play::default_for_slot`) instead of the first character with the menu's name. Genesis's
  menu species get a score line (none before, F4); combined Anachronous entries score as the normal
  skin, not the albino (F1).
- The launcher's Variant manager has a **Species registry** section: the instance's level, then
  each source's candidates with "Skin of …" (the suggested species first), "Not a skin" and "Undo".

**Real data** (`pc-ver/(testing)/species-p5/`, recipes with `[settings.species] registry =
"active"` and no command-line flag):

- The game files equal the `--species-registry-active` builds' (Genesis `_RES.TXT` identical).
- Skin sets: Genesis 8 (86 skins: 16 per main-roster species), Anachronous 13 (29), the mixed
  recipe 21 (115). In the mixed recipe Genesis's "Stegosaurus" and "Carnotaurus" are recorded and
  filed as "Stegosaurus (genesis)" and "Carnotaurus (genesis)", apart from the base game's
  Stegosaurus and Anachronous's Carnotaurus; no two of its 62 species share a name.
- Candidates the launcher lists: Genesis 23 (the 17 probables of §8.3, 6 unused models);
  Anachronous 2 (`rauisuchus2`, `kyhytysuka`).
- Confirming Genesis's 15 other Troodon entries into Troodon and `stego_df.car` into Stegosaurus:
  Troodon becomes one set of 16, Stegosaurus has 17 (one locked); the game files are unchanged.
- On screen (`fg-plain.png`, `fg-1.png`): Genesis's Stegosaurus file had no 3D model, length or
  weight; with the registry it has its default variant's model and facts and VIEW SKINS 0/17.

**Record and display differences with the registry active** (none when off):

- Kills of species with several skins carry the registry variant ID as their skin, so each skin
  unlocks on its own. Kills under a species' character name (`Stegosaurus (F)`) are now kept under
  its Field Guide name (`Stegosaurus`); older kills keep their old names.
- In combined games a menu file may be named with its source (`Stegosaurus (genesis)`) where two
  sources share the name; the hunt menu itself is unchanged.

### 8.10 Trophies and rebinds (D41)

**Code.**

| Part | Code | Tests |
|---|---|---|
| Registry mark in the save | `c2-formats/src/sav.rs` (`set_registry_token`, `token_from_registry`: `reserved[1]` bit 1 beside the existing token) | `sav` `registry_tokens_are_told_apart_and_keep_the_other_flags` |
| Trophy identity | `c2-core` `dino::variants::TrophyId`, `Species::trophy_id`, `remap_trophies`; `game/trophies.rs` (`add_ship_task`) | `dino/tests.rs` (`registry_trophies_follow_their_animal_...`), `game/tests/trophies.rs` |
| Tagging at hunt load | `c2-pc/src/species_play.rs` (`play_identity`, was `record_identity`) | `species_identity_tests.rs` |
| Rebind answers and lost IDs | `c2-mods/src/species/settings.rs` (`rebind`, `dismiss`), `rebind.rs` (`Lost`, `lost`), `packed.rs` (`PackedSource::lost`, `PackedVariant::aliases`), `confirm.rs` (`apply_rebinds`); `c2-pc/src/species_cli.rs` (`lost_ids`, `print_rebinds`) | `settings` tests, `confirm/tests.rs` (`a_lost_id_is_kept_until_answered_...`) |
| Found skins under old IDs | `c2-core` `dhc::guide::Skin::aliases`, `Skin::found_in` | `dhc/tests/guide.rs` (`a_skin_kept_under_a_rebound_id_is_found`) |

**How it works.**

- At hunt load an active registry gives each mapped character (not in a legacy group) a trophy
  identity: its variant's token and the tokens of the IDs rebound to it.
- A trophy taken of such a character stores the token with the registry mark. `remap_trophies`
  then resolves it by token on every load, so the trophy room shows the same animal after the
  instance's characters move (an add-on added, a standalone combined, a recipe `skip`).
- A trophy whose variant is gone from a registry game is kept with `ctype -1` (hidden, as legacy
  group trophies already were) and comes back when the variant does, or when a rebind names its ID.
- Older trophies have no token. The first registry load gives each the token of the character at
  its index, which is the same reading the game made before; from then on it follows the animal.
  A trophy whose instance changed order before that first load keeps today's index reading.
- With the registry off (or on a console), registry trophies keep their stored index.
- Rebinds (D21): a build compares the previous build's `SPECIES.TOML` with its own sources. A lost
  ID (model moved or removed) is printed with the IDs that may replace it, and is written to the new
  `SPECIES.TOML` as `lost`, carried build to build until the recipe answers it. A rebind adds the old
  ID to the new variant's `aliases`: its trophies and the skins found under it follow. A rebind across
  sources, to an ID not in the game, or of an ID still in the game is refused with a note.
- The record's figures per skin (kill counts) still count a rebound skin's old kills under the old
  ID; only "found" follows the alias.

### 8.11 The merge gave a combined roamer another game's slot (Carnotaurus, slot 26)

**Cause.** The standalone combine writes no `menuSlot`. When a recipe also has add-ons, the add-on
merge (`c2-mods/src/pack.rs`, the menu step) writes `menuSlot` for every character whose name
equals a hunt-menu entry. In the mixed recipe, Anachronous's area-9 Carnotaurus (a roamer in its
own game: no `callNo`) is named `Carnotaurus`, as is Genesis's menu entry (combined slot 26), so it
was given slot 26. Every other character the merge slotted already had that slot by its own `callNo`
or, for the base game, by its AI.

**Effect (before).** Only with add-ons in the recipe: picking Genesis's Carnotaurus also picked
Anachronous's, so the "picked animals on any map" rule brought it to every map as a target. It was
also missing from the hunt menu's roamers, where a build without add-ons offered it.

**Fix.** A character from a combined standalone (its model under `MODS/<slug>/`) that no add-on
changed keeps the identity its own game gave it. A slot by name is written only when it equals that
identity. Characters an add-on adds or replaces, and the base game's own, are matched by name as
before.

**Real data.** The mixed recipe rebuilt without the registry differs from the earlier build only by
that one `menuSlot = 26` line (the Saurophaganax lines come from §8.8). The active build reports 0
unresolved and 14 roaming. Test: `c2-mods/tests/loose.rs`
(`an_add_on_never_gives_a_combined_roamer_another_games_menu_slot`; it fails without the fix).

### 8.12 Manual corrections in the recipe (D42)

| Part | Code | Tests |
|---|---|---|
| Storage | `c2-mods/src/species/settings.rs` (`IdentityChoice`, `MenuChoice`, `identity_of`, `set_identity`) | `settings` (`identity_choices_round_trip_in_the_documented_form`) |
| Applied in builds | `c2-mods/src/species/identity.rs` (`Resolution::choose`, `Resolved::by_user`); `c2-pc/src/species_cli.rs` (`apply_identity`) | `identity/tests.rs` (`the_recipes_corrections_win_and_are_reported`) |
| Review | `c2-mods/src/species/review.rs` (reads a built pack's `SPECIES.TOML` and `_RES.TXT`); `c2-launcher/src/recipe_edit/instance/variants/review.rs` | `review` test; launcher build only |

```toml
[[settings.species.identity]]
variant = "genesis:models/sec_hunt/troodon_f.car"
menu = { with = "genesis:menu:stegosaurus" }   # or "roaming", "unselectable"
```

- A correction names a variant by its registry ID, so it survives renames, reordering and other
  sources being added (§3.2). One naming a variant the game does not have, or a species with no
  slot, is skipped with a warning in the build log.
- `with` takes the slot the named species' variants resolved to in that build, so it follows the
  combine's renumbering.
- The launcher reads the instance's last build (`packs/recipe-<id>/HUNTDAT`). It shows each
  variant's identity in that build and, where the recipe has a correction, the choice with "(next
  build)". Lost IDs (§8.10) appear at the top of their source with "Rebind to …", "No replacement"
  and "Undo".

### 8.13 P6: score scaling in builds (D43)

| Part | Code | Tests |
|---|---|---|
| Storage, schema 2 | `c2-mods/src/species/settings.rs` (`ScoreChoice`), `recipe/schema.rs` (`SCHEMA = 2`, `needed_schema`; written as 1 unless needed) | `settings`, `schema` (`a_recipe_is_written_as_the_oldest_schema_that_holds_it`) |
| Build | `c2-mods/src/species/scores.rs` (`apply`); `c2-pc/src/species_cli.rs` (`apply_scores`), after menu identity | `scores/tests.rs` (ratio kept, stats untouched, no drift, fixed difference, pin, unknown pin/species); `species_identity_tests.rs` (`an_active_build_writes_the_recipes_species_score`) |
| Launcher | `variants/review.rs` (`score_ui`: score, policy, pins with the author's multipliers; legacy notice and conversion) | build only |
| Source scores | `PackedVariant::score` in `SPECIES.TOML` | |

```toml
[[settings.species.score]]
species = "anachronous:menu:aerosteon"
target = 40
policy = "multiplicative"        # default; or "fixed_difference"
pins = { "anachronous:models/huntables/albino/aerosteonalb.car" = 150 }
```

- Each variant's `basescore` and its conditional scores are computed from the source's values and
  written to the built `_RES.TXT`; a combined block whose conditions differ from the source's keeps
  each conditional score's proportion instead. Dialect games round to 0.5, original-engine games to
  whole points. Health and every other stat stay as they are.
- A legacy Balance score (name-keyed) still applies first; a species score for the same variants
  replaces it. The launcher points out a legacy score on a species with several skins and converts
  it ("Apply to every skin (keep the author's ratio)"), removing the name-keyed score.
- **Real data** (`pc-ver/(testing)/species-p5/anach-score`): Anachronous with Aerosteon at 40 differs
  from the active build in three lines: the normal skin 14 → 40, its picked score 20 → 57, the albino
  50 → 143 (the author's 3.57×).

### 8.14 Entries for model-only skins (D44)

| Part | Code | Tests |
|---|---|---|
| Which skins, the copies | `c2-mods/src/species/skins.rs` (`chosen`, `generate`, `record`); `PackedModel::index`, `auto` | `skins/tests.rs` (single-species default, the default's stats and slot, no per-area model, missing model, "Not a skin", confirmation needed elsewhere) |
| Build | `c2-pc/src/species_cli.rs` (`apply_skins`, after scores) | `species_identity_tests.rs` (`a_confirmed_model_only_skin_gets_the_default_entry_and_joins_its_spawns`) |
| Skin groups at hunt load | `c2-pc/src/species_play.rs` (`skin_groups`) | same |
| Runtime | `c2-core` `Variant::registry`, `Herd::skin_rng` (`MsRand::fork(SKIN_STREAM)` of the hunt's stream), `select_variant`, `Hunt::record_name`, `add_ship_task` | `dino/tests.rs` (`registry_skin_draws_never_touch_the_main_sequence`) |

- The copies are appended after every other character, so no index moves (trophies, D41).
- Kills of a copy are kept under the species' record name with the skin's ID (`<source>:<model key>`),
  so its Field Guide tile unlocks; its trophies carry the skin's registry token.
- A default already in a recipe `[[variants]]` card is left to the card.
- **Where it has its own slot.** On a Modder's Edition base or in a combined game, the Saurophaganax
  add-on takes a slot of its own (§8.8), and its skins share it. On a plain Carnivores 2 base the
  original engine places animals by AI number, so the add-on still takes over the T-Rex's slot, as its
  readme says, and its skins share that slot.
- **Real data** (`pc-ver/(testing)/species-p5/multi-skins`): the mixed recipe gives entries #203-#205
  to Saurophaganax's `SaurianTarget.car`, `BiggerAl.car` and `crisis.car` and #206 to Indoraptor's
  `indo_alt.car`, all by default; the hunt log reports "2 skin groups with generated skin entries";
  the same seed's placement log on area 1 is identical to the build without them.

### 8.15 P7: custom rarity (D45)

| Part | Code | Tests |
|---|---|---|
| Storage, check | `c2-mods/src/species/settings.rs` (`RarityChoice`, `MapWeights`), `species/rarity.rs` (`check`, `apply`, `PackedRarity::on`); schema 2 | `rarity` tests (totals, map named, map fallback) |
| Build | `c2-pc/src/mods_cli.rs` (refused on a wrong total), `species_cli.rs` (`write_packed` maps the weights) | `species_identity_tests.rs` (`custom_rarity_redraws_every_spawn_by_map_and_wrong_totals_refuse_the_build`) |
| Runtime | `c2-core` `Variant::own_spawns`, `variant_owner_enabled`; `c2-pc/src/species_play.rs` (`custom_groups`, by map) | same; `registry_skin_draws_never_touch_the_main_sequence` |
| Launcher | `variants/review.rs` (`rarity_ui`: per-skin %, total, the D5 notice; per-map weights kept as written) | build only |

```toml
[[settings.species.rarity]]
species = "anachronous:menu:aerosteon"
weights = { "anachronous:models/huntables/aerosteon.car" = 90, "anachronous:models/huntables/albino/aerosteonalb.car" = 10 }
[[settings.species.rarity.maps]]
area = 7
weights = { "anachronous:models/huntables/aerosteon.car" = 100 }
```

- A drawn skin scores by its own rules (`game/trophies.rs`, `scoring_species`), not the group
  owner's as a recipe card's members do (D16): the albino keeps its 50.

**Real data** (`pc-ver/(testing)/species-p5/anach-rarity`): Aerosteon 50/50 packs as characters #23
and #58; the game files equal the active build's; the hunt log reports custom rarity for 1 species.

### 8.16 P8: the species manager on the Add-ons page (D46)

- `c2-launcher/src/recipe_edit/instance/variants.rs` (`species_ui`), mounted by
  `recipe_edit.rs` (`species_ui`) under the Add-ons page's importers (`app/edit.rs`).
- Order on the page: the registry level and each source's candidates (`variants/registry.rs`), then
  "Last build: what the registry decided" (`variants/review.rs`), each source with its lost IDs and
  species; per species its score and custom rarity, per variant its menu identity.
- The Balance page's section is now "Cross-mod links", the recipe's `[[variants]]` cards, with a
  line pointing to the Add-ons page. P9 replaces those cards with registry links.
- Simulated encounter estimates (D20) came later: D51, §8.22.

### 8.17 P9: cross-mod links on the registry (D47)

| Part | Code | Tests |
|---|---|---|
| Storage, check, packing, unlisting | `c2-mods/src/species/settings.rs` (`LinkChoice`), `species/links.rs` (`check`, `apply`, `hidden_names`); `Packed::links` | `links/tests.rs` (seeded shares, unlisting, given weights, unknown skin, malformed links) |
| Build | `c2-pc/src/mods_cli.rs` (refused when malformed; members' names added to `hidden` and `_RULES.TXT` written again), `species_cli.rs` (`link_hidden`, `write_packed`) | `species_identity_tests.rs` (`a_cross_mod_link_draws_every_linked_skin_from_the_owners_spawns`) |
| Runtime | `c2-pc/src/species_play.rs` (`link_groups`) | same |
| Launcher | `variants/review.rs` (`links_ui`: new link by owner, add members of other mods, remove) | build only |

```toml
[[settings.species.link]]
id = "link:t-rex"
owner = "base:menu:t-rex"
members = ["genesis:menu:tyrannosaurus"]
# weights = { "base:tirex.car" = 70, "genesis:tirex_old1.car" = 30 }   # left out: seeded
```

**Real data** (`pc-ver/(testing)/species-p5/multi-link`): the mixed recipe with that link hides
"Tyrannosaurus" (`_RULES.TXT`), packs seeded weights 50/50 onto characters #15 and #170, and the
hunt log reports the link.

### 8.18 P11: the registry on the 3DS and Wii U (D48)

| Part | Code | Tests |
|---|---|---|
| Cooked form | `c2-formats/src/species_reg.rs` (`Registry`, `to_text`, `parse`; `HUNTDAT/_SPECIES.TXT`) | round trip, bad lines and versions refused |
| Cooking | `c2-mods/src/species/cooked.rs` (`cook`: identities, skin groups, rarity, links from `SPECIES.TOML`) | `species_identity_tests.rs` (the link test reads the cooked text back) |
| Runtime | `c2-core/src/dino/registry.rs` (`apply`, `keep_loaded`, `remap_room`); `c2-pc/src/species_play.rs` (`play_identity` cooks and applies) | `dino::registry` tests; every P5-P9 test in `species_identity_tests.rs` now runs through it |
| Never offered | `c2-core/src/mee.rs` (`offered` refuses `menuSlot = -2`), `3ds-ver/c2-cook/src/main.rs` (`roam_areas`) | `an_unselectable_animal_is_never_offered_but_still_roams` |
| Consoles | `c2-cook` (`species_registry` layer, copied into 3DS packs; Wii U installs copy every `HUNTDAT` file); `3ds-ver/c2-3ds/src/hunt.rs`, `wiiu-ver/perf-probe/src/hunt_setup.rs` (remap the room, apply after `tune`, keep loaded draws, skin stream from the hunt's seed) | builds (3DS `cargo 3ds build`, Wii U cross build); hardware checks in `testing-needed.md` |
| Launcher | `c2-launcher/src/console.rs` (no `--no-species-registry`); `c2-mods/src/validate.rs` (cards point to conversion) | `recipes_preserve_inputs_and_rebuild_combined_games` |

```text
version	1
char	9	1115238424013946084	-	Stegosaurus	base:models/main_hunt/stego_f.car
group	link	15	link:t-rex	T-Rex
member	170	4	s	genesis:tirex_old1.car
weights	15:50	170:50
```

**Real data:** the mixed recipe with the T-Rex link (`pc-ver/(testing)/species-p5/multi-link`)
cooked as a Wii U install has a `_SPECIES.TXT` of 156 named characters, Saurophaganax's and
Indoraptor's skin groups and the link; none of its 21 `menuSlot = -2` characters is in `INFO.TXT`'s
roam list. Anachronous with custom rarity cooked for New 3DS carries the Aerosteon rarity group;
`c2-cook --check` reads the pack.

### 8.19 Weights by morph, per-map weights in the launcher (D49)

| Part | Code | Tests |
|---|---|---|
| Expansion | `c2-mods/src/species/weights.rs` (`sex_split`, `expand`), used by `rarity::apply` and `links::apply` | `weights` tests (a morph keeps the mod's split; skins and morphs mix but never overlap) |
| Link maps | `settings::LinkChoice::maps`, `links::PackedLink::maps`, `links::check` (each map totals 100), `cooked` (group maps) | `links` tests (a map's own weights; a wrong map total named) |
| Build and hunt | unchanged paths | `species_identity_tests::custom_rarity_…` (a morph weight splits 75/25 as the fixture's spawn ratios) |
| Launcher | `variants/review/rarity.rs` (`weights_ui`, `maps_ui`, weigh by skin or morph), `variants/review/links.rs` (link weights, seeded until set; maps); `species::review` (`morphs`, `maps` from `AREAS/AREAn.MAP` and `MENU/TXT/AREAn.TXT`) | build only |

```toml
[[settings.species.rarity]]
species = "base:menu:stegosaurus"
weights = { "base:menu:stegosaurus/stego" = 70, "base:menu:stegosaurus/moj" = 30 }
```

### 8.20 Converting recipe cards into links (D50)

| Part | Code | Tests |
|---|---|---|
| Conversion | `c2-mods/src/species/convert.rs` (`convert`: members by the build's characters, else by `Known`; weights, maps, trophies, differences) | `convert/tests.rs` (weights, a map, trophies; a moved member named by its source; one species and unknown cards refused) |
| Known species | `species::rebind::Known::species` | covered by the moved-member test |
| Trophies | `LinkChoice::trophies` → `PackedLink::trophies` → `cooked` (aliases); `c2-core` `remap_trophies` finds a card token by alias | `dino::tests::a_converted_cards_trophy_finds_its_skin_by_alias` |
| Launcher | `variants/convert.rs` (Balance page: "Convert to a species-registry link…", the differences, Convert or Cancel) | build only |

**Real data** (`pc-ver/(testing)/species-p5/multi-card.toml`): the mixed recipe with a T-Rex card
(T-Rex 60, Genesis Tyrannosaurus 40) converts to `link:t-rex` with those weights and both trophy
tokens; the card's build had moved the Tyrannosaurus's files, so it was named through `Known`. The
converted recipe (`multi-conv.toml`) builds; `SPECIES.TOML` carries the link with the tokens on
characters #15 and #170.

### 8.21 The skin stream's seed is scrambled

`MsRand::fork` seeded the skin stream with `seed ^ salt`. The generator's output skips the state's
low 16 bits, so hunts with nearby seeds (1, 2, 3, …) began their skin streams with nearly the same
draw. Real hunts are seeded from the clock, so this mostly showed with fixed seeds and in
simulations. In the encounter estimates (§8.22), with seeds 1 to 200 and one Aerosteon per hunt
when nothing was picked, Anachronous's custom 50/50 Aerosteon came out albino every time. `fork`
now scrambles the seed (MurmurHash3's finalizer); the main sequence is unchanged (it never reads
the fork), so placement is the same. `rng::tests::forks_of_neighbouring_seeds_start_apart` fails on
the old fork.

### 8.22 Encounter estimates in the launcher (D51)

| Part | Code | Tests |
|---|---|---|
| Shared loop | `c2-core/src/dino/estimate.rs` (`tally`, `hunter_at`); `c2-parity/src/spawns.rs` (`simulate` now calls it) | `estimate::tests` (a skin group's shares; the species' count unchanged); the `spawns` tests; the placement hash equals the previous `c2-parity spawns` on Anachronous (100 hunts, 18 columns) |
| Command | `c2-pc/src/species_estimate.rs` (`c2-pc mod estimate`), `cli.rs` | real data below |
| File | `c2-mods/src/species/estimates.rs` (`Estimates`, `summary`) | `estimates::tests` |
| Launcher | `variants/review/estimates.rs` ("Estimate encounters" as a job; status; a line under each skin with the best context on hover) | build only |

**Real data** (`pc-ver/(testing)/species-p5/anach-rarity`, Aerosteon at custom 50/50): 36 contexts
(6 maps, 3 times, 2 picks), 200 hunts each, 61 characters, about 18 s. With everything picked the
normal and albino Aerosteon total 5,208 and 5,226. That run found the seed fault in §8.21.

### 8.23 P10: Android

Android hosts the PC library (`android-ver/c2-android`), so the registry, its runtime (§8.18), the
Field Guide's skins and the estimates' file format come with it; the launcher's Android builds use
the recipe's registry level like the PC's. The arm64 library builds (`cargo build --target
aarch64-linux-android -p c2-android --release`). What remains are touch checks on a device: the
Field Guide's VIEW SKINS box and skin tiles by touch, and a skin group's spawns in a hunt
(`testing-needed.md`).

### 8.24 P12: ambient and aquatic animals (D52)

| Part | Code | Tests |
|---|---|---|
| Registry | `c2-mods/src/species.rs` (`Wild`, `Kind::Wild`), `species/group.rs` (`cluster`), `ids.rs` (`SpeciesId::wild`), `packed.rs` (`wild`), `identity.rs` (skips them), `skins.rs` (counts dinosaurs only), `rebind.rs` (known) | `species::tests::menu_names_without_a_slot_bind_by_name_only`, `identity::tests::ambient_and_aquatic_animals_never_get_a_menu_identity` |
| Finds | `c2-core/src/dhc/guide.rs` (`Find`, `Guide::aquatics`, `aquatic_on`), `dhc/wild.rs` (`wildlife`), `survey.rs` (`aquatic_line`), `specimen.rs` (CLASS) | `dhc::tests::guide` (kinds, counts, the line, no hunter; a game's wildlife with kinds and maps) |
| Record | `c2-core/src/game/wildlife.rs` (`is_wild`), `hunt_record.rs` (sightings), `combat.rs` and `trophies.rs` (a killed ambient is met) | `game::tests::hunt_record::an_ambient_seen_or_killed_is_met_but_never_a_kill` |
| PC | `c2-pc/src/menu/specimens.rs` (wildlife as unlisted with their kind; `original_wild`), `menu/terminal.rs`, `terminal/files.rs`, `file_view.rs`, `prep_info.rs` | builds; hand checks |

**Real data** (`pc-ver/(testing)/species-p5/p12-multi`): the mixed recipe gains 24 ambient and 12
aquatic species in `SPECIES.TOML`; its `_RES.TXT` is byte-identical to the build before P12 and its
menu identities are unchanged (21 changed, as before).

### 8.25 P13: the Variant manager (D53)

| Part | Code | Tests |
|---|---|---|
| Recipe answers | `c2-mods/src/species/settings.rs` (`SkinChoice`, `Entry`, `MergeChoice`, `version`, `reviewed`, `skins()`, `changes_gameplay`), `recipe/schema.rs` | `settings/tests.rs` (earlier keys load and are kept; round trip; review marker), `recipe::schema` |
| Build | `species/placement.rs` (merges, placements, `identity_follows`, `unused`, `hidden_names`, `mark_secrets`), `identity.rs` (`follow`, `exclude`), `skins.rs` (`Pick`: another source's species, own entries), `cooked.rs` (`unused` groups, secret skins), `review.rs` (`before`, `auto`, `unused`, `own_name`); `c2-pc/src/mods_cli.rs`, `species_cli.rs` | `placement/tests.rs` (8), `c2-pc` `species_identity_tests` (placement, unused, secret, `before`) |
| Runtime | `c2-formats/src/species_reg.rs` (`unused` group, `secret` skin field), `c2-core/src/dino/registry.rs` (`keep_loaded` keeps an empty group empty), `dhc/guide.rs` (secret skins) | `species_reg` round trip, `dino::registry`, `dino::tests`, `dhc::tests::guide::a_secret_skin_has_no_place_until_found` |
| Launcher | `c2-launcher/src/recipe_edit/instance/variants/manager.rs` (view), `manager/tree.rs` (source → dinosaur → skins, filters, Add variant list), `manager/tree_ui.rs` (rows, Add variant window), `manager/needs.rs` (Needs review cards: Make secret, Separate option, Move), `manager/issues.rs`, `manager/picker.rs`, `manager/fix.rs`, `review.rs` (per-species advanced controls), `review/links.rs` (searchable pickers), `cards.rs` (earlier cards); `app/update_notice.rs`, `app/home.rs` (new instances marked reviewed) | `manager` (6), `manager::tree` (6), `manager::needs` (4), `update_notice` |

```toml
[[settings.species.merge]]
id = "base:merge:troodon"
name = "Troodon"
species = ["base:roam:models/sec_hunt/troodon_f.car", "base:roam:models/sec_hunt/troodon_m.car"]  # ...

[[settings.species.skin]]
id = "base:models/main_hunt/stego_df.car"
entry = "base:menu:stegosaurus"
secret = true

[[settings.species.skin]]
id = "base:models/sec_hunt/troo_albm.car"
entry = "unused"
```

**Real data** (`pc-ver/(testing)/variant-mgr`, Genesis Redux 2.0 as the base): merging the 16
Troodon entries gives one species "Troodon" with 8 morphs of F and M (`troodon`, `troo_jade`,
`troo_sun`, ...), character indices unchanged and menu identities as without the merge (21 changed by
the registry in both). `stego_df.car` placed in Stegosaurus gets entry #123, marked secret; the left-out
`troo_albm.car` is a species of its own marked `unused` with `menuSlot = -2`. Against the build without
these answers, `_RES.TXT` differs only by the appended `stego_df` entry; 0 check mismatches.

**Limits.** Cross-mod link pickers search and label by mod but do not group gendered entries (a
link member must be a species of the built game). The lists first needed a build of the instance;
D54 (§8.26) removed that.

### 8.26 The preview, and earlier confirmations (D54)

| Part | Code | Tests |
|---|---|---|
| Shared build steps | `c2-pc/src/mods_cli.rs` (`prepare_build`, `Prepared`: everything before the game is written), `species_cli.rs` (`final_packed`, used by `write_packed`) | all `species_identity_tests` |
| Preview | `c2-pc/src/preview_cli.rs` (`recipe preview`), `c2-mods/src/recipe.rs` (`Match::Presence`, `locate_as`, `locate_games_as`), `species/preview.rs` (`Status`, `read`) | `species_identity_tests::the_preview_is_the_registry_a_build_makes_and_writes_no_game`, `species::preview` |
| Launcher | `c2-launcher/.../variants/preview.rs` (thread, settle, time limit, cache), `manager.rs` (status, fallback, Refresh) | `variants::preview` |
| Earlier confirmations | `species/placement.rs` (`identity_follows`: `[[skin]]` only), `settings.rs` (`legacy_confirm`, `convert_legacy`), `c2-launcher/.../manager/legacy.rs` | `placement` (legacy follows nothing until converted), `settings` (conversion), `species_identity_tests::an_earlier_confirm_keeps_its_original_meaning_until_converted`, `manager::legacy` (2) |

**Semantics of the earlier keys, checked against the code before D53.** `confirm` moved a variant
into the species in `SPECIES.TOML` only: the record, trophies and the Field Guide named it as that
species; custom rarity of the species already redrew its skin (rarity groups are built from the
packed species); its menu identity, stats, score and spawn rules were its own; a confirmed model got
the D44 entry. `reject` kept a candidate on its own (a model: no entry). D53 added one thing to a
confirmation of an animal with an entry of its own: it is picked with its species. D54 removes that
for the earlier keys; everything else was and is the same.

**Real data** (`pc-ver/(testing)/variant-mgr`): the mixed recipe (Anachronous and Genesis as
standalones, four add-ons, no `[settings.species]`) previews complete in 8.4 s (debug build): 98
species in 7 sources, 29 with two or more skins, Genesis's gendered groups (Troodon, Amargasaurus,
Gigantoraptor, Pteranodon). Its `SPECIES.TOML` and `_RES.TXT` equal a build's byte for byte; the
build took 70 s, 62 of them hashing.

### 8.27 Variant manager detection and review fixes (VM-*)

Measured on the local Fallen Kings Beta 3.35 and Genesis Redux 2.0 installs (separate measures).
Fallen Kings: 113 characters, 87 huntable, 91 species. Candidates 152 → 53 (9 probable, 44
model-only, none referenced by a character). Unresolved menu identities 64 → 6 in `recipe preview`
(60 selectable, 23 roaming).

| Fix | Code | Tests |
|---|---|---|
| Repeated `/` compared as one; `hunters/` and `blank.car` never candidates; a skin only on areas the game lacks is no probable | `ids.rs` (`disk_key`), `facts.rs` (`only_on_missing_areas`) | `species::tests` |
| Category hunt menus: a huntable with no `menuSlot`/`callNo` whose `radar` marks name a slot no species binds keeps that slot as `category`; identity `Selectable`, no write; species stay per animal | `group.rs` (`Char::category`), `identity.rs` | `identity::tests::category_menu_entries_are_source_declared_identity_only` |
| An identity answer that departs from a slot the source declares: `Resolved::declared` (set by `Resolution::choose`, the one comparison) → `BuildFacts::overridden` → `PackedVariant::declared`, `declared_name` (`SPECIES.TOML`) → `VariantReview::declared`; shown as a preview warning and under "Answers to check" (`cautions::existing`, `Caution::IdentityDiffers`, menu names); the answer stays | `identity.rs`, `species_cli.rs` (`final_packed`), `cautions.rs` | `identity::tests::the_recipes_corrections_win_and_are_reported`, `species_identity_tests::an_identity_answer_against_the_sources_binding_shows_in_the_preview_and_the_manager` (also: a matching answer is quiet; preview leaves the recipe and the game files byte-identical), `species_identity_tests::a_category_override_warns_for_that_animal_only` (two animals in one category, one overridden: one warning, naming the category; both keep their own species; the other keeps its category binding) |
| Picker labels: base game labelled, same-name species told apart by default model, then `#n` | `manager/picker.rs` | `picker::tests` |
| Answers for a removed source: one note per source | `species/orphans.rs` | `orphans::tests` |
| Placement cautions: another source, another animal of one source, a repeat (blocked); "Do not use" says it writes `menuSlot = -2`; saved answers listed, never changed | `species/cautions.rs`, `manager/fix.rs`, `manager/tree_ui.rs`, `manager.rs` | `cautions::tests`, `fix::tests` |
| Source eligibility and picked score of category animals: "picked" uses the species' menu slot, else the category slot (`pick = slot.or(category)`); the report says "source spawn tables", counts "with menu slot N picked" only where a slot picks the species, and says "(no menu slot picks it)" otherwise | `species.rs` (`pick`), `report.rs` (`cells`) | `species::tests::category_animals_are_eligible_when_their_declared_slot_is_picked`, `species::tests::category_animals_have_a_picked_score` (menu species unchanged: `species::tests` Anachronous case) |

**Remaining unresolved in Fallen Kings (6):** two Hadrosaurus and two Baryonyx blocks that change
per area, and two animals no registry source has. Per-context identity is VM-CONTEXT (not done).
Their in-game effect is code-derived, not tested in game.

**UI checks.** Cautions are shown as text in the window (Fix) or under the row (Add), not on
hover, and name mods by their names. A repeat is red and blocks; mixes are in the accent colour and
never block. The launcher is a desktop egui app: mouse and keyboard only, with no controller or
touch layout; every control is an ordinary focusable widget.

**Source eligibility, measured** (`c2-pc mod species`, Fallen Kings, 111 variants with spawn tables).
Eligibility and the picked score describe the *original mod*: its tables read with the species' menu
slot or its declared category slot picked. They do not include recipe answers (identity overrides,
placements, merges); effective eligibility under a recipe is not computed anywhere, and the launcher
does not show these counts.

| | Before | After |
|---|---|---|
| Variants at 0/21 with their slot picked | 111 | 0 |
| Variants with a pick context | 0 | 60 (58 at 21/21, one 4/21, one 2/21) |
| Variants with no pick context (no "picked" count given) | n/a | 51 |
| `, picked N` score lines | 0 | 60 |
| Creosaurus (two skins) | 0/21 picked | 21/21 picked (slot 7), score 80 either way |

Genesis Redux Beta 1.1 (no category menu): the 50 variants with a pick context print identical
numbers; only the 16 with no pick context lose their "0/24 picked".

The 51 variants without a pick context, mutually exclusive by registry character index:
- **9 conditioned on a `charN` pick with no declared slot** (#17, #18, #38, #45, #46, #48, #96, #98,
  #106). #96 and #98 (Baryonyx) share one species through spawn group 1 while declaring different
  slots (6 and 7), so no single category is assigned; the others are ambient or aquatic species,
  which are never given a category. See VM-CATEGORY-GROUPING and VM-CATEGORY-WILD (TODO.md).
- **17 ambient or aquatic, no `charN` condition** (#1-5, #12-14, #21, #23, #24, #50, #104, #105, #107,
  #110, #111): not menu animals.
- **5 huntable, never live** (#22, #25, #26, #27, #35): ratio 0, or only `area9`.
- **20 huntable roamers live without a pick** (#6-9, #11, #19, #20, #40, #43, #49, #51, #57, #58, #91,
  #101-103, #108, #109, #112).

**Confirmed (code and data):** the engine picks category animals through `mee::menu_slot`
(`c2-core/src/mee.rs`), so gameplay already treats the declared slot as the animal's pick; the
numbers above are registry reporting only. **Not verified in game:** how records, the Field Guide,
menu pictures, hidden menu entries and the hunt-setup portrait treat a category animal (those paths
read the species-owned slot, `SpeciesEntry::slot`, which a category animal does not have); and whether
the seven "charN"-conditioned ambient and aquatic animals appear when a category is picked.


**Review states and grouping (VM-REVIEW, presentation only).** `manager/issues.rs` and
`manager/issues/groups.rs` (launcher; no registry or recipe-schema change):

| State | What it is | Shown as |
|---|---|---|
| Needs a decision | probable skin the mod does not declare; a skin taken out (`pending`); an own entry without a template; a lost ID | "Skins with issues (N)", counted in the red "!" and the tree filter |
| Optional | a model no entry uses (`Unplaced`, model-only): source-faithful to leave | "N unused models in <source> (optional)", closed, uncounted, "Place…" opens the Fix window |
| User exclusion | `entry = "unused"` | not listed; "N models left out by this recipe" |
| 0.8.0 change | identity, grouped, automatic skin | "Changes since earlier versions" |

`dedupe_models` makes one physical model one row: a model-only candidate whose source, case-folded
`/`-collapsed model key a probable skin of the same source already names is dropped; repeated
model-only rows of one file keep the first. The recipe is untouched. `groups::{decisions, unused,
changes}` group by root cause (probables suggested for one species, a source's unused models, skins
moved into one species); a cause of one is not a group; every issue is in exactly one group. Still
open: the explicit unresolved/deferred answer (a recipe schema change, proposed in TODO.md for
approval) and per-cause bulk answers.

### 8.28 Context characters in combined games (VM-BASILO-78, D62)

A character whose top-level AI is 0 but which a condition (`overwrite`/`addition`) turns into an animal
(Fallen Kings #78 Basilophosaurus: AI 18 on areas 2-3 at dawn and day) is now carried into a combined
game, with its conditions and provenance; before, the combiner dropped it with the game's hunter
(`standalone::carried`). It is not a menu entry (no `_MENU.TXT` row) and not in the registry: `discover`
still reads the top-level AI, so no SpeciesId or VariantId exists for it, and its records stay under the
P4 guard. Registry presence and context IDs are P6. Handoff S3 ("no registry presence") is therefore
still true for the registry, and no longer true for the combined `_RES.TXT`. Index shift: packed indices
after the insertion move by one (SPECIES.TOML is regenerated per build; no saved ID changes).

Hunter models (D2): a standalone whose hunter changes model by map (Fallen Kings, Triassic MEE) now adds
one AI 0 character `Hunter (<game>)` after the game's animals. It is a hunter, not a species: no
`_MENU.TXT` row, no registry identity, no `SpeciesId`, nothing in `characters` provenance (`Placed::indices`
is unchanged); its animals name it with `hunterFile` and a block per model condition. Packed indices after
it move by one per such game (SPECIES.TOML is regenerated per build).

### 8.29 Add-on character identity (ADDON-IDENTITY)

An add-on's characters are identified by their position in the add-on's own `_RES.TXT`, never by name. Over a
combined game the merge appends each addition at its own index, records where it landed (`Merged::placed`),
and provenance (`discover_addons`) reads that record: a source character's combined index is the index the
merge gave it, and two same-named blocks are two characters. An added block whose name the combined game, the
add-on's own base-slot replacements or its earlier additions already use is renamed `Name (add-on)`,
`Name (add-on 2)`, ... in block order; the source's name is kept in `ModSource::renamed`. These are display
names only: no SpeciesId or VariantId format changes, and a later contextual identity (P6) can read the
source name back. Area restrictions of an add-on's animals apply to the appended indices only. A nameless
addition (an `areatable` block) is its own merge key by occurrence, and over a combined game only blocks for the base's
areas apply (C5-C, DECISIONS "C5-C"). Whole games used
as add-ons (Genesis Redux, Anachronous, Bilewaters) are a test of the merge, not a supported workflow: their
characters now survive and their spawn and pack groups are kept and their links followed (C5-A, DECISIONS "C5-A"),
and a standalone's area blocks follow its areas (C5-C) as its trophy table does (C5-B); a whole game's menu and weapons are
merged as an add-on's (C1, C2), which does not make it a supported add-on.

Spawn, pack and trophy groups are not part of a character's identity but its links to them are positional
(`spawninfo.spawngroup`, `packinfo.group`, `tropgroup`, and a pack group's own spawn links, also under `overwrite`
conditions). An add-on is read against the base game's groups: a group equal to the base's keeps its index, a changed
one replaces it (a conflict between add-ons is reported, the later wins), a new one is appended after the combined
game's with an explicit source-to-combined map, and its characters' links are translated; a link to a group its game
lacks is omitted, never left on another source's group (C5-A). A standalone's trophy groups follow the base's in the
combine, in source order, and its `tropgroup` numbers move with them; a new trophy table is written before the
characters, as the engine reads it (C5-B, C5-D, DECISIONS "C5-D and C5-B"). Contextual identities (P6) can read the add-on's own
group through `ModSource::renamed`'s sibling data; nothing about species or variant ids changes.

### 8.30 Menu identity under add-ons, and Fallen Kings' grouped licences (C1)

Four identities are kept apart, and the menu merge touches only the first:

| Identity | What it is | Kept by |
|---|---|---|
| Licence | A hunt-menu entry: the slot `i` a hunt passes as bit `char<i>`, with its price | position in the menu (`_MENU.TXT`, `crate::menu_merge`) |
| Source character | A `_RES.TXT` block of one source | provenance (`Placed::indices`, `Merged::placed`, P0/P0.1) |
| Contextual species | The animal a block becomes after conditions (map, time, picked licence) | resolved at hunt time; IDs are P6 |
| Record identity | The name a kill is filed under | the registry and the P4 guard |

**A licence is not a species.** Fallen Kings' `_MENU.TXT` lists eight classes, not animals. Read from its
own files (`tests/real_menu_merge.rs`, `fallen_kings_licences_map_to_characters`):

| Slot | Licence | Price | Characters declaring it (`callNo = -5`, `overwrite charN { radar = TRUE }`) |
|---|---|---|---|
| 0 | Small Herbivores | 0 | Hadrosaurus ×2, Ajkaceratops ×2, Hadrodysseus, Rhabdodon, Camptosaurus ×2, Ohmdenosaurus, Hylaeosaurus |
| 1 | Medium Herbivores | 30 | Morelladon ×2, Acanthopholis ×2, Gresslyosaurus, Miragaia ×2, Pegomastax, Saurolophus, Diceratus |
| 2 | Small Carnivores 1 | 40 | Saltriovenator ×2, Eustreptospondylus ×2 |
| 3 | Small Carnivores 2 | 60 | Tarascosaurus, Foghorn, Juratyrannus ×4 |
| 4 | Large Herbivores | 120 | "?" (#33), Lisowicia, Monoclonius ×2, Dacentrurus ×2 |
| 5 | Giant Herbivores | 240 | Proceratosaurus #10 (Lusotitan on map 6), Cardiodon ×2, Cetiosauriscus, Lusotitan, Callovosaurus (`radar = FALSE`), Iguanosaurus ×2, a placeholder |
| 6 | Medium Carnivores | 460 | "?" (#34), Smok ×2, Pyroraptor ×2, Basilophosaurus #77, Neovenator ×2, Baryonyx #96, Concavenator |
| 7 | Large Carnivores | 600 | Creosaurus ×2, Suchosaurus, a novelty block, Inostrancevia, Fasolasuchus, Baryonyx #98, two placeholders |

Other blocks only *refer* to a licence in their conditions (ambient Meganeurella and aquatic Rhomaelosaurus
on slot 3, Iserosaurus and Europasaurus on slot 4, Riparovenator on slot 6, Basilophosaurus #78, AI 0,
huntable on maps 2-3 under slot 6). A picked class marks its members for the radar; which member is met is
decided by the spawn tables, maps and conditions, not by the menu. Not established from the data: whether
a class was meant to be a progression unit. The game stores no licence: a hunt's area, animal and weapon
prices are a requirement checked against the hunter's points at setup, and saves hold only the score,
trophies (by character index, with the registry token) and, on PC, "remember last hunt" by name.

**Combined games.** A grouped licence is copied as one entry (never expanded per animal), appended after
the base's, and its members' `charN`/`callNo` are renumbered with it (`Moves`). Base + Fallen Kings: source
slot `k` is combined slot `9 + k` (base + Genesis Redux + Fallen Kings: `18 + k`), each member answers that
one slot, and the combined entry there carries the class's name and price; Proceratosaurus #10 still
resolves to Lusotitan when slot 5's combined slot is picked on Fallen Kings' map 6 (combined area 11, or
19 after Genesis Redux), and to Proceratosaurus on its other maps or under another class.

**Add-ons.** An add-on's `_MENU.TXT` no longer replaces this menu. It is compared with the base game's
own menu and only its edits apply (DECISIONS "C1"): Map Ambient Demo 2 over base + Fallen Kings keeps all 17
licences, 12 maps and their prices, and the class mapping and conditional outcomes above are identical
with and without it. Its second Velociraptor and Ceratosaurus blocks keep `callNo = 5`/`7` and answer the
base's Velociraptor and Ceratosaurus licences, as in their own game. An add-on character whose own slot is
another source's licence in the combined game is given `menuSlot = -1` instead of answering that licence.

### 8.31 Weapon identity under add-ons (C2)

Weapons have one positional identity and several named ones (DECISIONS "C2"):

| Identity | Numbered by | Example (Map Ambient Demo 2) |
|---|---|---|
| Weapon a hunt loads | position in `_RES.TXT` `weapons`, from 0 | its weapon 6 (Speargun) |
| Menu entry and price | position in `_MENU.TXT` `weapons` and `prices`, kept equal to the above | its weapon 7 at 80 |
| Menu picture and text | `MENU/PICS/WEAPON<n>.TGA`, `MENU/TXT/WEAPON<n>.TXT`, n = position + 1 | `WEAPON7.tga`, `WEAPON7.TXT` |
| Model, ammunition icon, chamber icon, projectile | names in the block (`file`, `pic1`, `picc`, `bModel`) | `speargun15e20.car`, `bullet6.tga`, `chambpoon.tga`, `harpoon2.car` |

The combine appends each standalone's new weapons after the base's, with their menu entries, prices and
renumbered menu files, and puts their named files under the standalone's slug (`<slug>_bullet6.tga`).
An add-on is read against the base game's weapons only: past the base its weapons are additions, appended
after every standalone's, and its numbered menu files follow them (base + Fallen Kings: the Speargun is
weapon 16, `WEAPON7.tga` becomes `WEAPON16.tga`, Camo Pistol stays weapon 7 with its own picture and
ammunition icon). Its menu entry is listed only when its own `_MENU.TXT` lists it. Fallen Kings' grouped
licences, their slots and their contextual resolution do not involve weapons and are unchanged.

### 8.32 Field Guide classes set by hand (D63)

| Part | Code | Tests |
|---|---|---|
| Recipe | `c2-mods/src/species/guide_class.rs` (`ClassChoice`, `class_of`, `set_class`) | `species::guide_class::tests` (round trip, unchanged files, classic) |
| Format | `c2-formats/src/guide_class.rs` (`GuideClass`, `_GUIDE.TXT`) | `guide_class::tests` |
| Build | `guide_class::select` from `c2-pc/src/species_cli.rs` (`final_packed`, so the preview reports it too) and `guide_class::write`; `mods_cli::build_recipe` removes an earlier file | `species::guide_class::tests` (`SPECIES.TOML` unchanged), `a_field_guide_class_is_written_beside_the_game_and_changes_nothing_else`, `a_rebuild_without_an_answer_leaves_no_guide_file` |
| Readers | `guide_class::cook_in`, from `c2-pc/src/species_play.rs` (`guide_classes`) and `c2-cook` (`guide_classes`); `c2_formats::species_reg` (`guide=`) | `species_play::tests`, `the_cooked_registry_carries_the_games_guide_classes`, `a_guide_class_leaves_the_fields_older_readers_take` |
| Guide | `c2-core/src/dhc/wild_class.rs` (`classes`, `listing`), used by `dhc/book.rs` (consoles) and `c2-pc/src/menu/specimens.rs` (PC, Android) | `dhc::tests::wild_class` |
| Launcher | `variants/review/guide_class.rs`, under each ambient or aquatic dinosaur of the Variant manager | `review::guide_class::tests` |

**The file.** `HUNTDAT/_GUIDE.TXT` has a `version 1` line, then one `class<TAB>guide word<TAB>species ID`
line per answer that applies. It sits in the built game's `HUNTDAT`, so the Android and Windows
packages, which copy the whole game, carry it; console packs need only the cooked `_SPECIES.TXT`. A
missing file means no answers. One that cannot be read is reported, and the registry works without it.
A build removes any earlier file before writing its own, and names the answers in its report so that a
build without them, by an older `c2-pc` too, replaces the folder. The preview writes no such file.

**The entry.** A classed species is one guide entry under its record name, with the areas of all its
characters, also those with other names, which the automatic rule lists one by one. A character of the
same name that belongs to a differently named species adds nothing to it.

**Finds.** The record is only read. A kill, death or sighting is kept under the species' name whatever
its class, so a species changed to `aquatic` is found if the hunter met it before, and `???` (on the
maps it is reported on; off the guide when on none) if not. Changing it back lists it from the start.

**Limits.**

- The answer is by species ID, which rests on the default skin's model: a mod that moves that model
  gets a new ID, and the answer is reported as not in the game (rebinds cover skins, not this).
- A species the map rules name as a secret animal stays a secret dinosaur.
- **Older launchers and builds** read the recipe, warn that `settings.species.class` is an unknown key,
  and drop the table when they save the recipe.
- **Older apps and cookers** ignore `_GUIDE.TXT`, and `SPECIES.TOML` is as without an answer: they keep
  the species registry and show the automatic classes. An older console app ignores the `guide=` field
  of a newer pack the same way (its parser reads a `char` line's first eight fields; checked against
  commit `cb6d763`).
- **Consoles** need the game built and cooked again. A recipe of add-ons only, which `c2-cook` merges
  itself, packs no species registry and so no classes (as for the registry's other answers).

## Condition words that name nothing (D3)

A standalone's `overwrite` / `addition` header can name an `areaN` or `charN` its own game does not have
(Fallen Kings: `area8`, `area9`, `area44`). Moved to a combined game as written, such a word named another
game's map or slot. The combine now rewrites it to `area_unmappedN` / `char_unmappedN`: the block is kept
and holds nowhere a number is needed (a hunt), only where every condition applies (the trophy room), as in
its own game. Packed variants and `overwrite` blocks keyed by a variant's species are unaffected: variant
indices follow the combiner's character provenance, not these words. See `DECISIONS.md` "C6 remediation".

## Per-map hunters and missing models (C6-R1)

A game whose hunter changes model by map (Fallen Kings, Triassic MEE) is carried as its own AI 0
character with its conditions (D2), so its per-map hunter models are not species and have no registry
entry; registry presence for them is P6. `c2_mods::resource_check` reads those models: a kill number past
the model a map selects is reported as a Conditional finding (Fallen Kings has six animals with one on
maps 9 to 12), and a model a game names but does not ship as Required or Conditional. It reports only;
the combined game is not changed. See `DECISIONS.md` "C6-R1".

