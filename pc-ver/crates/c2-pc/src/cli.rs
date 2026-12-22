//! The `c2-pc` command line: `play` and the viewers and mod tools.

use crate::{advisory, app, area_view, menu, mods_cli, save, scene};
use crate::{hands_edit, hunt_view, model_view, settings};
use std::path::PathBuf;
use std::sync::OnceLock;

static HAS_MODS: OnceLock<bool> = OnceLock::new();
static HAS_BALANCE_FILE: OnceLock<bool> = OnceLock::new();

/// Whether `--mod` was passed for this run.
pub fn has_mods() -> bool {
    HAS_MODS.get().copied().unwrap_or(false)
}

/// Whether `--balance` was passed for this run.
pub fn has_balance_file() -> bool {
    HAS_BALANCE_FILE.get().copied().unwrap_or(false)
}

use anyhow::{bail, Context, Result};
use c2_core::area::TimeOfDay;
use c2_core::game::SurvivalKind;

const USAGE: &str = "usage:
  c2-pc play  <GAME_DIR> [--overlay DIR]... [--standalone GAME_DIR]... [--mod MOD_DIR]... [--recipe RECIPE.toml --mods DIR... [--accept-base] [--accept-overlay ID]... [--classic] [--species-registry | --species-registry-active | --no-species-registry]] [--balance FILE] [--offer-survival] [--survival-waves FILE]
              [--screen main|stats|hunt|options|credits|register|quit|loading|terminal|terminal-hunt|terminal-prep|terminal-prep-hints|terminal-login|terminal-waiver|terminal-delete|terminal-options|terminal-quit|terminal-manual|terminal-manual-3d]
              [--script 'X,Y;'TEXT;enter;esc;up;down;left;right'] [--shot out.png] [--script-mod MOD_DIR]...
  c2-pc script-test <TEST_DIR> <GAME_DIR | --synthetic> [--hunt] [--timeout SECONDS] [--seed N] [play's game options]
                                        (a script API conformance test, headless; exit code 1 when it fails;
                                        --synthetic: on a small game it writes itself, no game files needed)
  c2-pc benchmark <GAME_DIR> [--pass fast|full] [--maps 1,3,5] [--seconds N] [--shots-only] [--window] [--out DIR] [--size WxH]
                                        (the scripted benchmark offscreen: result.json, summary.txt and a screenshot a segment)
  c2-pc menu-parity <GAME_DIR> --data DIR [--out FILE.json]   (the DHC OS terminal and the original hunt setup start the same hunts)
  c2-pc balance <GAME_DIR> [--overlay DIR]... [--mod MOD_DIR]...   (prints prices and scores as a balance file)
  c2-pc mobile <APK> --base <GAME_DIR> [--overlay DIR]... --out <DIR>   (the mobile game's animals as add-ons)
  c2-pc mobile <APK> --values                                         (its tuning values)
  c2-pc mobile-base <APK> --out <DIR>   (the APK rebuilt as a game folder; so far areas, animals, weapons)
  c2-pc mobile-ui <APK> --out <DIR>     (the phone's menus and touch art alone, as an overlay for a PC game on Android)
  c2-pc mobile-ui --digest <DIR>        (an overlay folder's digest, as pinned)
  c2-pc iceage <ICE_AGE_DIR> --base <GAME_DIR> [--overlay DIR]... --out <DIR>
                                        (Ice Age's animals and areas as add-ons beside C2's)
  c2-pc combine <GAME_DIR>... --base <GAME_DIR> --overlay <ME_DIR> [--mod DIR]... [--ambients tied|random] --out <DIR>
                                        (standalone games beside the base, add-ons over them)
  c2-pc mod detect <MOD_DIR>... --base <GAME_DIR> [--write]
  c2-pc mod build  <MOD_DIR>... --base <GAME_DIR> --out <DIR>
  c2-pc mod species [ID=]<GAME_DIR>... [--combined BUILT_GAME_DIR]   (the species registry report; shadow mode)
  c2-pc mod species --base <GAME_DIR> [--overlay DIR]... --mod <ADDON_DIR>...   (the base and its add-ons as sources)
  c2-pc mod estimate <BUILT_GAME_DIR> [--hunts N]   (simulated encounter estimates for the launcher)
  c2-pc recipe verify <RECIPE.toml> --base <GAME_DIR> [--overlay DIR]... --mods <DIR>... [--accept-base] [--accept-overlay ID]...
  c2-pc recipe build  <RECIPE.toml> --base <GAME_DIR> [--overlay DIR]... --mods <DIR>... --out <DIR> [--accept-base] [--accept-overlay ID]... [--classic] [--species-registry | --species-registry-active | --no-species-registry]
  c2-pc recipe preview <RECIPE.toml> [--recipe-path <PATH>] --base <GAME_DIR> [--overlay DIR]... --mods <DIR>... --out <DIR> [--accept-overlay ID]...   (the species registry a build would make; no game written)
  c2-pc recipe new    <MOD_DIR>... --base <GAME_DIR> [--overlay DIR]... [--standalone GAME_DIR]... --id ID [--name NAME] [--base-id ID] [--out RECIPE.toml]
  c2-pc recipe base   --base <GAME_DIR> [--id c2-vanilla|ice-age] [--out recipes/bases/c2-vanilla.toml]
  c2-pc area-layers <BASE.MAP> --layer <LAYER.MAP>... --out <DIR>
                                        (copies of an area joined past 254 kinds of object: AREAn.OBX + .RSX)
  c2-pc texture-review --manifest FILE --out NEW_DIR [--baseline RUN_DIR] [--limit N] [--keep-models]
  c2-pc scene-review --manifest FILE --out NEW_DIR   (private native scene/sky diagnostic)
  c2-pc model <file.car|file.3df|file.glb|dir> [--anim N] [--time MS] [--yaw RAD] [--shot out.png]
  c2-pc hands <GAME_DIR|HUNTDAT|dir|file.car> [play's game options] [--click 'X,Y;X,Y'] [--shot out.png]
                                        (weapon hands editor: the player's hands.txt)
  c2-pc area  <AREA.MAP> [--dusk|--night] [--cam X,Y,Z,YAW,PITCH] [--view CELLS] [--models] [--foliage CELLS] [--high-end] [--waves] [--sky-glow] [--reflections] [--fog-glow] [--rt-sky [--rt-tier 0|1|2]] [--shot out.png]
              [--bench FRAMES [--size WxH]]   (GPU time per frame offscreen, ground drawn and skipped)
  c2-pc hunt  <AREA.MAP|TROPHY.MAP> [--dusk|--night] [--sim MS,AI,DIST,AFTER] [--target AI,..|all]
              [--weapon N] [--bino] [--advanced-binoculars] [--scuba] [--pause] [--exit] [--dhc-terminal] [--message TEXT] [--kill] [--plaque] [--tranq] [--pick] [--call] [--fill] [--die AI,MS[,NAME]] [--dive MS] [--modern] [--original-underwater] [--hide-hud] [--crosshair-dot] [--lefty] [--fire-mode 0|1|2] [--observer] [--player N] [--survival classic|modded] [--seed N]\n              [--touch] [--shot out.png] [--script-mod MOD_DIR]...   (--touch: an APK game's phone buttons, as after a touch)

model: drag to orbit, wheel zoom, [ ] next/prev file, N/P next/prev animation, Space pause
hands: as model; click a piece to hide or show it in gun-only views (saved at once), H gun only,
       R back to the game's rules for this model; each change prints the model's _HANDS.TXT lines
area:  WASD/QE move, drag to look, wheel = speed, Shift = fast, +/- view distance
play:  the menus; a hunt returns to them. --mod (repeatable) plays vanilla plus those add-on mods,
       combined into the data dir (see MERGE_REPORT.md there); --balance applies a balance file's
       prices and scores (see `c2-pc balance`); --menu-art GAME_DIR takes the menu frames from another
       game (the original's, a mod's, Ice Age's); --pc-menu-advisory FILE a one-time touch advisory before the menus (hidden for good once FILE exists);
       --mobile-menu the experimental
       mobile layout of the hunt setup; --dhc-only locks the menus to the DHC OS terminal
       (Advanced DHC OS UI, no switch to turn it off); --max-picks N at most N animals and N weapons per hunt;
       --offer-survival shows survival in the menus (always shown for a game built from an APK);
       --demo-missions and --demo-hardcore make the menus offer Missions or the Hardcore Hunt entry
       (screenshots of the classic MORE page);
       --survival-waves FILE the instance's waves file, for scripted Modded and Hardcore survival;
       --accept-overlay ID uses the folder given as --mods ID=FOLDER for the recipe's pinned overlay
       ID although its files differ (also recipe verify, build and preview);
       --script-mod DIR (repeatable) runs a Lua script mod (builds with the `lua` feature)
mod:   detect prints (or --write saves) an inferred mod.toml; build writes a combined game folder
hunt:  click to capture mouse; keys follow the player's bindings (default WASD move, mouse look,
       LMB fire, E show/hide weapon, 1-6 choose weapon, Shift toggles run, X crouch, Space jump/swim,
       arrows turn/look, B binoculars, Tab map, Alt call, C change call),
       Pause/P pause, Esc exit prompt (Y leave and save, R restart); trophy room: R removes a trophy, Esc leaves";

/// Flags followed by a value (`--flag VALUE`).
const VALUE_FLAGS: &[&str] = &[
    "fire-mode",
    "layer",
    "click",
    "anim",
    "time",
    "yaw",
    "shot",
    "bench",
    "rt-tier",
    "pass",
    "maps",
    "seconds",
    "cam",
    "view",
    "foliage",
    "sim",
    "seed",
    "ship",
    "die",
    "weapon",
    "target",
    "fire",
    "dive",
    "screen",
    "player",
    "script",
    "message",
    "mod",
    "base",
    "out",
    "digest",
    "data",
    "recipe",
    "mods",
    "id",
    "name",
    "overlay",
    "standalone",
    "base-id",
    "ambients",
    "skip",
    "balance",
    "menu-art",
    "save-instance",
    "survival",
    "survival-waves",
    "max-picks",
    "pc-menu-advisory",
    // c2-pc mod species --combined BUILT_GAME_DIR.
    "combined",
    // c2-pc regress (started by c2-regress run).
    "scenario",
    "game-id",
    "game",
    "size",
    "inject",
    "manifest",
    "baseline",
    "limit",
    "hunts",
    "recipe-path",
    "accept-overlay",
    // Older launchers' survival choices (read and ignored: survival is
    // always Classic / Modded now).
    "survival-modes",
    "mobile-survival",
    // Lua script mods (the `lua` feature) and `script-test`.
    "script-mod",
    "timeout",
    // Multiplayer launch flags (`--mp-host`, `--mp-join`, `--mp-observe`).
    "mp-join",
    "mp-observe",
    "mp-name",
    "mp-port",
    "mp-session",
    "mp-password",
];

/// Default UDP port for `c2-pc` multiplayer sessions.
pub const DEFAULT_MP_PORT: u16 = 29170;

/// Multiplayer mode requested via CLI arguments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MultiplayerMode {
    Host { port: u16, session_name: String },
    Join { addr: std::net::SocketAddr },
    Observe { addr: std::net::SocketAddr },
}

/// Parsed multiplayer launch options from `c2-pc play`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MultiplayerLaunch {
    pub mode: MultiplayerMode,
    pub player_name: Option<String>,
    pub password: Option<String>,
}

fn parse_mp_addr(raw: &str, flag: &str) -> Result<std::net::SocketAddr> {
    let trimmed = raw.trim();
    if let Ok(addr) = trimmed.parse::<std::net::SocketAddr>() {
        return Ok(addr);
    }
    if let Ok(ip) = trimmed.parse::<std::net::IpAddr>() {
        return Ok(std::net::SocketAddr::new(ip, DEFAULT_MP_PORT));
    }
    bail!("--{flag}: invalid address {raw:?} (expected IP or IP:PORT)")
}

fn parse_multiplayer_args(o: &Opts) -> Result<Option<MultiplayerLaunch>> {
    let is_host = o.has("mp-host");
    let join = o.value("mp-join");
    let observe = o.value("mp-observe");
    let count = usize::from(is_host) + usize::from(join.is_some()) + usize::from(observe.is_some());
    if count > 1 {
        bail!("--mp-host, --mp-join, and --mp-observe are mutually exclusive");
    }
    if count == 0 {
        return Ok(None);
    }
    let mode = if is_host {
        let port = o.num("mp-port", DEFAULT_MP_PORT)?;
        anyhow::ensure!(port > 0, "--mp-port must be > 0");
        let session_name = o
            .value("mp-session")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("C2RS Hunt")
            .to_owned();
        MultiplayerMode::Host { port, session_name }
    } else if let Some(raw) = join {
        MultiplayerMode::Join {
            addr: parse_mp_addr(raw, "mp-join")?,
        }
    } else {
        let raw = observe.context("--mp-observe requires an address")?;
        MultiplayerMode::Observe {
            addr: parse_mp_addr(raw, "mp-observe")?,
        }
    };
    let player_name = o
        .value("mp-name")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let password = o
        .value("mp-password")
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Ok(Some(MultiplayerLaunch {
        mode,
        player_name,
        password,
    }))
}

struct Opts {
    positional: Vec<String>,
    flags: Vec<(String, Option<String>)>,
}

impl Opts {
    fn parse(args: impl Iterator<Item = String>) -> Self {
        let mut o = Opts {
            positional: Vec::new(),
            flags: Vec::new(),
        };
        let mut it = args.peekable();
        while let Some(a) = it.next() {
            if let Some(f) = a.strip_prefix("--") {
                let takes_value = VALUE_FLAGS.contains(&f);
                let v = if takes_value { it.next() } else { None };
                o.flags.push((f.to_string(), v));
            } else {
                o.positional.push(a);
            }
        }
        o
    }

    fn has(&self, f: &str) -> bool {
        self.flags.iter().any(|(k, _)| k == f)
    }

    /// Every value of a repeatable flag.
    fn values(&self, f: &str) -> Vec<&str> {
        self.flags
            .iter()
            .filter(|(k, _)| k == f)
            .filter_map(|(_, v)| v.as_deref())
            .collect()
    }

    fn value(&self, f: &str) -> Option<&str> {
        self.flags
            .iter()
            .find(|(k, _)| k == f)
            .and_then(|(_, v)| v.as_deref())
    }

    fn num<T: std::str::FromStr>(&self, f: &str, default: T) -> Result<T> {
        match self.value(f) {
            None => Ok(default),
            Some(v) => v
                .parse()
                .map_err(|_| anyhow::anyhow!("--{f}: invalid value {v:?}")),
        }
    }
}

/// `--accept-overlay ID` (repeatable): the pinned overlays used although
/// they differ.
fn accepted_overlays(o: &Opts) -> Vec<String> {
    o.values("accept-overlay")
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// `--ambients tied|random`: where standalones' ambient animals live.
fn ambients(o: &Opts) -> Result<c2_mods::standalone::Ambients> {
    use c2_mods::standalone::Ambients;
    Ok(match o.value("ambients") {
        None | Some("tied") => Ambients::Tied,
        Some("random") => Ambients::Random,
        Some(v) => bail!("--ambients tied|random, not {v:?}"),
    })
}

/// `--skip N=area2,dino1,weapon3` (repeatable): what of the `N`th
/// `--standalone` (from 1) is left out.
fn skips(o: &Opts, games: usize) -> Result<Vec<c2_mods::standalone::Skip>> {
    let mut out = vec![c2_mods::standalone::Skip::default(); games];
    for v in o.values("skip") {
        let (n, what) = v.split_once('=').context("--skip N=area2,dino1,weapon3")?;
        let slot = n
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| out.get_mut(i))
            .with_context(|| format!("--skip: no --standalone number {n}"))?;
        *slot =
            c2_mods::standalone::Skip::parse(what).map_err(|e| anyhow::anyhow!("--skip: {e}"))?;
    }
    Ok(out)
}

fn time_of_day(o: &Opts) -> TimeOfDay {
    if o.has("night") {
        TimeOfDay::Night
    } else if o.has("dusk") {
        TimeOfDay::Dusk
    } else {
        TimeOfDay::Day
    }
}

/// `--script-mod DIR` (repeatable): the Lua script mods of this run.
fn script_mods(o: &Opts, game: &std::path::Path) -> Result<()> {
    let dirs: Vec<PathBuf> = o
        .values("script-mod")
        .into_iter()
        .map(PathBuf::from)
        .collect();
    if dirs.is_empty() {
        return Ok(());
    }
    #[cfg(feature = "lua")]
    {
        crate::scripts::enable(&dirs, game);
        Ok(())
    }
    #[cfg(not(feature = "lua"))]
    {
        let _ = game;
        bail!("--script-mod: this c2-pc was built without Lua (cargo feature `lua`)")
    }
}

/// `c2-pc script-test <TEST_DIR> <GAME_DIR> [--hunt]`.
fn script_test(o: &Opts) -> Result<()> {
    let synthetic = o.has("synthetic");
    let (Some(test), game) = (o.positional.first(), o.positional.get(1)) else {
        bail!("c2-pc script-test <TEST_DIR> <GAME_DIR | --synthetic> [--hunt] [--timeout SECONDS] [--seed N]");
    };
    anyhow::ensure!(
        synthetic != game.is_some(),
        "script-test: give the game's folder or --synthetic, not both or neither"
    );
    #[cfg(feature = "lua")]
    {
        let args = crate::scripts::test_run::Args {
            test: PathBuf::from(test),
            hunt: o.has("hunt"),
            timeout_s: o.num("timeout", 60)?,
            seed: o.num("seed", 1)?,
        };
        let passed = match game {
            None => crate::scripts::test_run::run(&args, crate::scripts::test_run::synthetic_game)?,
            Some(game) => {
                let mut rest = Opts {
                    positional: vec![game.clone()],
                    flags: o.flags.clone(),
                };
                rest.flags.retain(|(k, _)| k != "hunt");
                crate::scripts::test_run::run(&args, || game_dir(&rest, PathBuf::from(game)))?
            }
        };
        anyhow::ensure!(passed, "script test {test} failed");
        Ok(())
    }
    #[cfg(not(feature = "lua"))]
    {
        let _ = (test, game);
        bail!("script-test: this c2-pc was built without Lua (cargo feature `lua`)")
    }
}

/// Runs one `c2-pc` command (`arguments` without the program name).
/// The game folder `play` (and `hands`) open for `path` and the options:
/// `path` itself, or the combined game built from it with the overlays,
/// standalones, recipe, mods and balance file.
fn game_dir(o: &Opts, path: PathBuf) -> Result<PathBuf> {
    // --mod DIR (repeatable): play a combined game from the data dir.
    let mods: Vec<PathBuf> = o
        .values("mod")
        .into_iter()
        .flat_map(|m| c2_mods::expand_addons(std::path::Path::new(m)))
        .collect();
    let recipe = o.value("recipe").map(PathBuf::from);
    anyhow::ensure!(
        recipe.is_some() || !o.has("classic"),
        "--classic plays a recipe without its enhanced rules: give --recipe RECIPE.toml"
    );
    // --overlay DIR (repeatable): files copied over the game first
    // (the Modder's Edition release over the original game).
    let overlays = o.values("overlay");
    let bases = mods_cli::bases(o.positional.first().map(String::as_str), &overlays)?;
    // --balance FILE: the player's prices and scores over the game.
    let balance = o.value("balance").map(std::path::Path::new);
    // --standalone DIR (repeatable): standalone games beside the base.
    let standalones: Vec<PathBuf> = o
        .values("standalone")
        .into_iter()
        .map(PathBuf::from)
        .collect();
    Ok(if !standalones.is_empty() {
        let out = mods_cli::combined_dir(&standalones, &mods);
        mods_cli::build_combined(
            &bases,
            &standalones,
            &mods,
            balance,
            ambients(o)?,
            skips(o, standalones.len())?,
            &out,
        )?;
        out
    } else if let Some(r) = recipe {
        let mods: Vec<PathBuf> = o.values("mods").into_iter().map(PathBuf::from).collect();
        let mods = mods_cli::mods_dirs(&c2_mods::recipe::Recipe::load(&r)?, &mods)?;
        // --classic: Play Vanilla, the instance without its enhanced
        // rules, in its own pack folder and with the same saves.
        let classic = o.has("classic");
        if classic {
            crate::classic::enable();
        }
        let out = mods_cli::recipe_pack_dir(&r, classic);
        mods_cli::build_recipe(
            &r,
            &bases,
            &mods,
            balance,
            &out,
            o.has("accept-base"),
            &accepted_overlays(o),
            classic,
            mods_cli::species_mode(
                o.has("species-registry"),
                o.has("species-registry-active"),
                o.has("no-species-registry"),
            ),
        )?;
        out
    } else if mods.is_empty()
        && overlays.is_empty()
        && balance.is_none()
        && !mods_cli::is_ice_age(&path)
    {
        path
    } else {
        // Ice Age alone: its rules are rewritten (named after it).
        let named = if mods_cli::is_ice_age(&path) {
            &bases[..]
        } else {
            &bases[1..]
        };
        let out = mods_cli::pack_dir(named, &mods);
        mods_cli::build_pack(&bases, &mods, balance, &out)?;
        out
    })
}

pub fn run(arguments: Vec<String>) -> Result<()> {
    let mut args = arguments.into_iter();
    let cmd = args.next().unwrap_or_default();
    let o = Opts::parse(args);
    let instance = o.value("save-instance").map(str::to_owned).or_else(|| {
        o.value("recipe")
            .and_then(|p| c2_mods::recipe::Recipe::load(std::path::Path::new(p)).ok())
            .map(|r| r.recipe.id)
    });
    if let Some(id) = instance {
        anyhow::ensure!(
            !id.is_empty() && id.len() <= 100,
            "Instance ID must be 1–100 bytes"
        );
        let _ = save::INSTANCE.set(id);
    }
    if cmd == "menu-parity" {
        let game = o
            .positional
            .first()
            .context("c2-pc menu-parity <GAME_DIR> --data DIR [--out FILE.json]")?;
        // The hunt starts store the hunter's save: never the player's own.
        let data = o
            .value("data")
            .context("--data DIR: a scratch folder for the hunter's save and settings")?;
        std::fs::create_dir_all(data)?;
        let _ = save::DATA_DIR.set(PathBuf::from(data));
        return crate::menu::run_parity(
            std::path::Path::new(game),
            o.value("out").map(std::path::Path::new),
        );
    }
    if cmd == "balance" {
        let mods: Vec<PathBuf> = o
            .values("mod")
            .into_iter()
            .flat_map(|m| c2_mods::expand_addons(std::path::Path::new(m)))
            .collect();
        return mods_cli::print_balance(
            &mods_cli::bases(
                o.positional.first().map(String::as_str),
                &o.values("overlay"),
            )?,
            &mods,
        );
    }
    if cmd == "mobile" {
        let apk = o
            .positional
            .first()
            .context("c2-pc mobile <APK> --base GAME --out DIR")?;
        if o.has("values") {
            for (k, v) in c2_mods::mobile::values(std::path::Path::new(apk))? {
                println!("{k} {v:?}");
            }
            return Ok(());
        }
        let bases = mods_cli::bases(o.value("base"), &o.values("overlay"))?;
        let out = PathBuf::from(o.value("out").context("--out DIR")?);
        let base = c2_mods::vanilla(&bases)?;
        let import = c2_mods::mobile::import(std::path::Path::new(apk), &base, &out)?;
        for s in &import.skipped {
            println!("not imported: {s}");
        }
        for a in import.added {
            println!("{} (kind of the {}): {}", a.name, a.donor, a.dir.display());
            for n in &a.notes {
                println!("  {n}");
            }
        }
        return Ok(());
    }
    if cmd == "area-layers" {
        let base = o
            .positional
            .first()
            .with_context(|| format!("usage: {}", crate::area_layers::USAGE))?;
        let out = o.value("out").context("--out DIR")?;
        return crate::area_layers::run(base, &o.values("layer"), out);
    }
    if cmd == "mobile-base" {
        let apk = o
            .positional
            .first()
            .context("c2-pc mobile-base <APK> --out DIR")?;
        let out = PathBuf::from(o.value("out").context("--out DIR")?);
        let built = c2_mods::mobile_base::build(std::path::Path::new(apk), &out)?;
        for a in built.areas {
            println!("{}", a.display());
        }
        for a in built.animals {
            println!("animal: {a}");
        }
        for w in built.weapons {
            println!("weapon: {w}");
        }
        for n in built.notes {
            println!("note: {n}");
        }
        return Ok(());
    }
    if cmd == "mobile-ui" {
        if let Some(dir) = o.value("digest") {
            println!(
                "{}",
                c2_mods::mobile_base::overlay_digest(std::path::Path::new(dir))?
            );
            return Ok(());
        }
        let apk = o
            .positional
            .first()
            .context("c2-pc mobile-ui <APK> --out DIR")?;
        let out = PathBuf::from(o.value("out").context("--out DIR")?);
        let built = c2_mods::mobile_base::build_ui(std::path::Path::new(apk), &out)?;
        println!(
            "{} sprites kept, {} per-item sprites left out, {} files in {}",
            built.sprites,
            built.dropped,
            built.files,
            out.display()
        );
        println!("source: {}", built.source);
        println!("digest: {}", built.digest);
        for n in built.notes {
            println!("note: {n}");
        }
        return Ok(());
    }
    if cmd == "iceage" {
        let ia = o
            .positional
            .first()
            .context("c2-pc iceage <ICE_AGE_DIR> --base GAME --out DIR")?;
        let bases = mods_cli::bases(o.value("base"), &o.values("overlay"))?;
        let out = PathBuf::from(o.value("out").context("--out DIR")?);
        let base = c2_mods::vanilla(&bases)?;
        let import = c2_mods::ice_age::import(std::path::Path::new(ia), &base, &out)?;
        for s in &import.skipped {
            println!("not imported: {s}");
        }
        for d in import.added {
            println!("{}", d.display());
        }
        return Ok(());
    }
    // Standalone games combined beside the base (README M16).
    if cmd == "combine" {
        let bases = mods_cli::bases(o.value("base"), &o.values("overlay"))?;
        let out = PathBuf::from(o.value("out").context("--out DIR")?);
        let games: Vec<PathBuf> = o.positional.iter().map(PathBuf::from).collect();
        if games.is_empty() {
            bail!("c2-pc combine GAME_DIR... --base GAME --overlay ME --out DIR");
        }
        let mods: Vec<PathBuf> = o
            .values("mod")
            .into_iter()
            .flat_map(|m| c2_mods::expand_addons(std::path::Path::new(m)))
            .collect();
        let balance = o.value("balance").map(std::path::Path::new);
        mods_cli::build_combined(
            &bases,
            &games,
            &mods,
            balance,
            ambients(&o)?,
            skips(&o, games.len())?,
            &out,
        )?;
        println!(
            "\nWritten to {}. Play: c2-pc play \"{}\"",
            out.display(),
            out.display()
        );
        return Ok(());
    }
    if cmd == "scene-review" {
        return crate::scene_review::run(
            std::path::Path::new(
                o.value("manifest")
                    .context("scene-review needs --manifest")?,
            ),
            std::path::Path::new(o.value("out").context("scene-review needs --out")?),
        );
    }
    if cmd == "texture-review" {
        return crate::texture_review::run(
            std::path::Path::new(
                o.value("manifest")
                    .context("texture-review needs --manifest FILE")?,
            ),
            std::path::Path::new(
                o.value("out")
                    .context("texture-review needs --out NEW_DIR")?,
            ),
            o.value("baseline").map(std::path::Path::new),
            o.value("limit").map(str::parse).transpose()?,
            o.has("keep-models"),
        );
    }
    if cmd == "benchmark" {
        let game = o
            .positional
            .first()
            .context("c2-pc benchmark <GAME_DIR> [--pass fast|full] [--maps 1,3,5] [--seconds N] [--shots-only] [--window] [--out DIR] [--size WxH]")?;
        return crate::benchmark::cli::run(crate::benchmark::cli::Args {
            game_dir: PathBuf::from(game),
            pass: match o.value("pass").unwrap_or("full") {
                "fast" => crate::benchmark::Pass::Fast,
                "full" => crate::benchmark::Pass::Full,
                v => bail!("--pass fast|full, not {v:?}"),
            },
            areas: o
                .value("maps")
                .map(crate::benchmark::cli::parse_maps)
                .transpose()?,
            seconds: o
                .value("seconds")
                .map(str::parse)
                .transpose()
                .context("--seconds N")?,
            shots_only: o.has("shots-only"),
            out: o.value("out").map(PathBuf::from),
            size: crate::regress::size(o.value("size").unwrap_or("1280x720"))?,
            window: o.has("window"),
        });
    }
    if cmd == "script-test" {
        return script_test(&o);
    }
    if cmd == "regress" {
        let need = |k: &str| o.value(k).with_context(|| format!("regress needs --{k}"));
        return crate::regress::run(&crate::regress::Args {
            scenario: need("scenario")?,
            game_id: need("game-id")?,
            game: need("game")?,
            out: need("out")?,
            size: o.value("size").unwrap_or("960x540"),
            inject: o.value("inject"),
        });
    }
    // `mod estimate` reads a built game: no --base.
    if cmd == "mod" && o.positional.first().map(String::as_str) == Some("estimate") {
        let game = o
            .positional
            .get(1)
            .context("mod estimate needs the built game's folder")?;
        let hunts = o.value("hunts").map(str::parse).transpose()?.unwrap_or(200);
        return crate::species_estimate::run(std::path::Path::new(game), hunts);
    }
    // `mod species` reads game folders only: no --base.
    if cmd == "mod" && o.positional.first().map(String::as_str) == Some("species") {
        let mods = o.values("mod");
        if !mods.is_empty() {
            return crate::species_cli::report_build(
                &mods_cli::bases(o.value("base"), &o.values("overlay"))?,
                &mods.into_iter().map(PathBuf::from).collect::<Vec<_>>(),
            );
        }
        return crate::species_cli::report(
            &o.positional[1..],
            o.value("combined").map(std::path::Path::new),
        );
    }
    if cmd == "mod" {
        return mods_cli::run(
            &o.positional,
            mods_cli::bases(o.value("base"), &o.values("overlay"))?,
            o.value("out"),
            o.has("write"),
        );
    }
    // `recipe preview`: the registry a build would make, no game written.
    if cmd == "recipe" && o.positional.first().map(String::as_str) == Some("preview") {
        let text = o
            .positional
            .get(1)
            .map(PathBuf::from)
            .context("recipe preview needs the recipe's file")?;
        let recipe_path = o
            .value("recipe-path")
            .map_or_else(|| text.clone(), PathBuf::from);
        let out = PathBuf::from(o.value("out").context("--out DIR is required")?);
        let bases = mods_cli::bases(o.value("base"), &o.values("overlay"))?;
        let r = c2_mods::recipe::Recipe::parse(&std::fs::read_to_string(&text)?)?;
        let mods: Vec<PathBuf> = o.values("mods").into_iter().map(PathBuf::from).collect();
        let dirs = mods_cli::mods_dirs(&r, &mods)?;
        let accept = accepted_overlays(&o);
        return crate::preview_cli::run(&text, &recipe_path, &bases, &dirs, &accept, &out);
    }
    if cmd == "recipe" {
        if o.value("balance").is_some() {
            bail!(
                "`recipe` does not apply a balance file; use `c2-pc play --balance FILE` \
                 or `c2-cook --balance FILE`"
            );
        }
        let a = mods_cli::RecipeArgs {
            bases: mods_cli::bases(o.value("base"), &o.values("overlay"))?,
            mods: o.values("mods").into_iter().map(PathBuf::from).collect(),
            out: o.value("out"),
            id: o.value("id"),
            name: o.value("name"),
            base_id: o.value("base-id"),
            standalones: o
                .values("standalone")
                .into_iter()
                .map(PathBuf::from)
                .collect(),
            accept_base: o.has("accept-base"),
            accept_overlays: accepted_overlays(&o),
            classic: o.has("classic"),
            species: mods_cli::species_mode(
                o.has("species-registry"),
                o.has("species-registry-active"),
                o.has("no-species-registry"),
            ),
        };
        return mods_cli::run_recipe(&o.positional, &a);
    }
    let Some(path) = o.positional.first().map(PathBuf::from) else {
        bail!("{USAGE}");
    };
    let shot = o.value("shot").map(PathBuf::from);

    let make: app::MakeScene = match cmd.as_str() {
        "model" => {
            let files = model_view::list_models(&path)?;
            let (anim, time, yaw) = (
                o.num("anim", 0usize)?,
                o.num("time", 0f32)?,
                o.num("yaw", 0.6f32)?,
            );
            Box::new(move |g| {
                Ok(
                    Box::new(model_view::ModelView::new(g, files, anim, time, yaw))
                        as Box<dyn scene::Scene>,
                )
            })
        }
        "hands" => {
            // The same game `play` would open with these options.
            let path = game_dir(&o, path)?;
            let files = hands_edit::list_weapons(&path)?;
            // --click 'X,Y;X,Y': window pixels clicked on the first frame.
            let clicks = o
                .value("click")
                .unwrap_or("")
                .split(';')
                .filter(|c| !c.trim().is_empty())
                .map(|c| {
                    let (x, y) = c.split_once(',').context("--click X,Y")?;
                    Ok((x.trim().parse()?, y.trim().parse()?))
                })
                .collect::<Result<Vec<(f32, f32)>>>()
                .context("--click 'X,Y;X,Y'")?;
            Box::new(move |g| {
                Ok(Box::new(hands_edit::HandsEdit::new(g, path, files, clicks))
                    as Box<dyn scene::Scene>)
            })
        }
        "hunt" => {
            let time = time_of_day(&o);
            // --weapon N (1-based): draw that weapon; --bino: binoculars up.
            let weapon = o
                .value("weapon")
                .map(|v| v.parse::<usize>().map(|n| n.saturating_sub(1)))
                .transpose()
                .context("--weapon N")?;
            let bino = o.has("bino");
            let (pause, exit) = (o.has("pause"), o.has("exit"));
            let message = o.value("message").map(str::to_owned);
            let (kill, plaque, tranq) = (o.has("kill"), o.has("plaque"), o.has("tranq"));
            let (pick, call) = (o.has("pick"), o.has("call"));
            let fill = o.has("fill");
            let map = o.has("map");
            // --dive MS: under the nearest deep water (0), or the screen
            // wet as MS after surfacing.
            let dive = o
                .value("dive")
                .map(str::parse::<u32>)
                .transpose()
                .context("--dive MS")?;
            // --modern: every Modern graphics option on for this run.
            let modern = i32::from(o.has("modern"));
            let fire = o
                .value("fire")
                .map(str::parse::<u32>)
                .transpose()
                .context("--fire MS")?;
            // --target AI[,AI...] or `all`: hunt targets (no menu yet). Calls,
            // placement of T-Rex/Cerato and score depend on them.
            let targets = match o.value("target") {
                None => c2_formats::bits::Bits::NONE,
                Some("all") => (10..30).collect(),
                Some(v) => v
                    .split(',')
                    .map(|a| a.trim().parse::<u32>().map(|a| a as usize))
                    .collect::<Result<Vec<_>, _>>()
                    .context("--target AI[,AI...]")?
                    .into_iter()
                    .collect(),
            };
            // --ship AI,MS[,DIST]: bag an animal, wait, look at the ship.
            let ship: Option<Vec<f32>> = o
                .value("ship")
                .map(|v| v.split(',').map(str::parse).collect::<Result<_, _>>())
                .transpose()
                .context("--ship AI,MS[,DIST]")?;
            // --sim MS[,AI[,DIST[,AFTER]]]: fixed seed, run the AI, then watch an
            // animal; AFTER ms more pass with the camera fixed (screenshots).
            // --die AI,MS[,NAME]: an animal of that AI (named NAME) kills the
            // hunter; MS more pass.
            let die: Option<(i32, u32, Option<String>)> = match o.value("die") {
                None => None,
                Some(v) => {
                    let mut p = v.splitn(3, ',');
                    let ai = p
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .parse()
                        .context("--die AI,MS")?;
                    let ms = p
                        .next()
                        .map(|s| s.trim().parse())
                        .transpose()
                        .context("--die AI,MS")?;
                    Some((ai, ms.unwrap_or(3000), p.next().map(str::to_string)))
                }
            };
            let sim: Option<Vec<f32>> = o
                .value("sim")
                .map(|v| v.split(',').map(str::parse).collect::<Result<_, _>>())
                .transpose()
                .context("--sim MS[,AI[,DIST]]")?;
            let game_dir = path
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.parent())
                .unwrap_or(std::path::Path::new("."))
                .to_path_buf();
            script_mods(&o, &game_dir)?;
            let setup = hunt_view::HuntSetup {
                game_dir,
                map: path.clone(),
                time,
                // --seed N: the same landing and animals each run (benchmarks).
                seed: match o.value("seed") {
                    Some(v) => Some(v.parse().context("--seed N")?),
                    None => sim.as_ref().map(|_| 1),
                },
                targets,
                // Without the menu, carry every weapon.
                weapons: c2_formats::bits::Bits::ALL,
                double_ammo: false,
                night_vision: false,
                flashlight: false,
                advanced_binoculars: o.has("advanced-binoculars"),
                scuba: o.has("scuba"),
                observer: o.has("observer"),
                // --survival classic|modded|hardcore.
                survival: match o.value("survival") {
                    None => None,
                    Some("classic") => Some(SurvivalKind::Classic),
                    Some("modded") => Some(SurvivalKind::Modded),
                    Some("hardcore") => Some(SurvivalKind::Hardcore),
                    Some(v) => bail!("--survival classic|modded|hardcore, not {v:?}"),
                },
                // Set from the instance and the menu as the hunt loads.
                survival_budget: 0,
                mission: None,
                // --hardcore: the instance's hardcore hunt ruleset, if it has one.
                hardcore: o.has("hardcore"),
                reg: o.num("player", 0i32)?,
                from_menu: false,
                // --dhc-terminal: the terminal's look for this run (shots).
                pc: {
                    let pc = settings::PcSettings::load();
                    settings::PcSettings {
                        dhc_terminal: i32::from(o.has("dhc-terminal")),
                        modern_waves: pc.modern_waves | modern,
                        modern_water_tint: pc.modern_water_tint | modern,
                        modern_sky_glow: pc.modern_sky_glow | modern,
                        modern_reflections: pc.modern_reflections | modern,
                        modern_fog_glow: pc.modern_fog_glow | modern,
                        desaturated_night: pc.desaturated_night | modern,
                        // --original-underwater: the original's underwater fog.
                        original_underwater_fog: pc.original_underwater_fog
                            | i32::from(o.has("original-underwater")),
                        modern_underwater: pc.modern_underwater | modern,
                        // --hide-hud: the hidden HUD for this run (shots).
                        hide_hud: pc.hide_hud | i32::from(o.has("hide-hud")),
                        // --crosshair-dot: the dot at the view's middle (shots).
                        crosshair_dot: pc.crosshair_dot | i32::from(o.has("crosshair-dot")),
                        // --lefty and --fire-mode 0|1|2: the touch layout (shots).
                        touch: crate::settings_touch::TouchPrefs {
                            lefty: pc.touch.lefty | i32::from(o.has("lefty")),
                            fire: o
                                .value("fire-mode")
                                .and_then(|v| v.parse().ok())
                                .map_or(pc.touch.fire, |v: i32| v.clamp(0, 2)),
                            ..pc.touch
                        },
                        ..pc
                    }
                },
            };
            Box::new(move |g| {
                let mut h = hunt_view::HuntView::load(g, setup)?;
                if let Some(s) = sim {
                    let ai = s.get(1).copied().unwrap_or(12.0) as i32;
                    let dist = s.get(2).copied().unwrap_or(1500.0);
                    h.spectate(
                        s[0] as u32,
                        ai,
                        dist,
                        s.get(3).copied().unwrap_or(0.0) as u32,
                    );
                }
                if let Some(w) = weapon {
                    h.draw_weapon(w);
                }
                if bino {
                    h.raise_binoculars();
                }
                // --pause, --exit, --message TEXT (screenshots).
                h.show(pause, exit, message.as_deref());
                // --kill, --plaque: a made-up kill's notice or plaque.
                if kill || plaque {
                    h.show_kill(plaque, tranq);
                }
                // --fill: the trophy room's stands all taken (in memory).
                if fill {
                    h.fill_trophies();
                }
                // --pick, --call: the weapon picker, the next call.
                if pick || call {
                    h.open_picker(call);
                }
                if map {
                    h.open_map();
                }
                if let Some(ms) = dive {
                    h.dive(ms);
                }
                if let Some((ai, ms, name)) = &die {
                    h.die_by(*ai, *ms, name.as_deref());
                }
                if let Some(ms) = fire {
                    h.fire_and_wait(ms);
                }
                if let Some(v) = &ship {
                    h.watch_ship(
                        v[0] as i32,
                        v[1] as u32,
                        v.get(2).copied().unwrap_or(3000.0),
                    );
                }
                Ok(Box::new(h) as Box<dyn scene::Scene>)
            })
        }
        "play" => {
            let screen = o.value("screen").map(str::to_owned);
            // --menu-art DIR: the menu style (another game's menu frames).
            if let Some(d) = o.value("menu-art") {
                let _ = menu::MENU_ART.set(PathBuf::from(d));
            }
            // --offer-survival: survival in the menus (the launcher's switch).
            if o.has("offer-survival") {
                let _ = menu::OFFER_SURVIVAL.set(true);
            }
            // --demo-missions / --demo-hardcore: screenshots of the MORE page
            // as a pack with missions or the hardcore entry would show it.
            for (flag, which) in [("demo-missions", 0), ("demo-hardcore", 1)] {
                if o.has(flag) {
                    menu::DEMO_OFFERS[which].store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            // --offer-multiplayer / --no-multiplayer: multiplayer on the main menu.
            if o.has("no-multiplayer") {
                let _ = menu::OFFER_MULTIPLAYER.set(false);
            } else if o.has("offer-multiplayer") {
                let _ = menu::OFFER_MULTIPLAYER.set(true);
            }
            // --survival-waves FILE: the instance's scripted waves.
            if let Some(f) = o.value("survival-waves") {
                let _ = crate::survival_setup::WAVES_FILE.set(PathBuf::from(f));
            }
            // --dhc-only: locked into the DHC OS menu (Android on a PC base).
            if o.has("dhc-only") {
                crate::instance_rules::set_dhc_only();
            }
            // --mobile-menu: the experimental mobile layout of the hunt setup.
            if o.has("mobile-menu") {
                let _ = menu::MOBILE_MENU.set(true);
            }
            // --max-picks N: most animals (and most weapons) per hunt.
            if let Some(n) = o.value("max-picks") {
                let n = n
                    .parse::<usize>()
                    .ok()
                    .filter(|&n| n > 0)
                    .with_context(|| format!("--max-picks: {n:?} is not a positive number"))?;
                let _ = menu::MAX_PICKS.set(n);
            }
            // --script: canvas clicks / typing / keys, applied before the shot.
            let script = o.value("script").map(str::to_owned);
            let mp = parse_multiplayer_args(&o)?;
            #[cfg(not(feature = "multiplayer"))]
            if mp.is_some() {
                bail!(
                    "multiplayer support is not enabled in this build (compile with --features multiplayer)"
                );
            }
            if o.has("mod") {
                let _ = HAS_MODS.set(true);
            }
            if o.has("balance") {
                let _ = HAS_BALANCE_FILE.set(true);
            }
            // Ice Age's hunters are its own.
            if mods_cli::is_ice_age(&path) {
                let _ = save::PROFILE.set("ice-age");
            }
            let path = game_dir(&o, path)?;
            script_mods(&o, &path)?;
            let make_menu: scene::MakeScene = Box::new(move |g| {
                let mut m = menu::Menu::new(g, &path, None)?;
                if let Some(s) = &screen {
                    m.show(s)?;
                }
                #[cfg(feature = "multiplayer")]
                if let Some(mp) = mp.clone() {
                    m.open_multiplayer_launch(mp)?;
                }
                if let Some(s) = &script {
                    m.script(g, s)?;
                }
                Ok(Box::new(m) as Box<dyn scene::Scene>)
            });
            // --pc-menu-advisory FILE: a one-time notice first (Android's
            // PC menus), until "Don't show again" writes FILE.
            match o.value("pc-menu-advisory") {
                Some(f) => advisory::before(PathBuf::from(f), make_menu),
                None => make_menu,
            }
        }
        "area" => {
            let time = time_of_day(&o);
            let cam = o
                .value("cam")
                .map(|c| {
                    let v: Vec<f32> = c
                        .split(',')
                        .map(str::parse)
                        .collect::<Result<_, _>>()
                        .context("--cam X,Y,Z,YAW,PITCH")?;
                    anyhow::ensure!(v.len() == 5, "--cam needs 5 numbers");
                    Ok(v)
                })
                .transpose()?;
            // 74 = ctViewR for the default OptViewR of 128 (Game.cpp: 42 + OptViewR/8*2).
            let view = o.num("view", 74u32)?;
            // --models: far objects as models too (no sprites).
            let models = o.has("models");
            // --foliage CELLS: objects as models out to CELLS; --high-end:
            // the far ground in levels and the model/sprite fade; --waves:
            // animated waves; --sky-glow: sun and moon glow; --reflections:
            // Pretty water; --fog-glow: sun through fog.
            let foliage = o.value("foliage").map(str::parse::<f32>).transpose()?;
            let high_end = o.has("high-end");
            let waves = o.has("waves");
            let sky_glow = o.has("sky-glow");
            let reflections = o.has("reflections");
            let fog_glow = o.has("fog-glow");
            // --rt-sky: RT MODE's sun and moon arc, and its composite pass
            // with god rays, for the area at its time of day.
            let rt_sky = o.has("rt-sky");
            let rt_tier = crate::rt::Tier::from_setting(
                o.value("rt-tier")
                    .map(str::parse::<i32>)
                    .transpose()?
                    .unwrap_or(crate::rt::DEFAULT_TIER),
            );
            Box::new(move |g| {
                let mut a = area_view::AreaView::load(g, &path, time)?;
                if models {
                    a.sprite_cells = None;
                } else if let Some(c) = foliage {
                    a.sprite_cells = Some(c);
                }
                a.high_end = high_end;
                a.modern_waves = waves;
                a.modern_sky_glow = sky_glow;
                a.modern_reflections = reflections;
                a.modern_fog_glow = fog_glow;
                if rt_sky {
                    a.area.cycle = Some(c2_core::day_cycle::DayCycle::new(time));
                    a.rt_sky = true;
                    a.rt_tier = rt_tier;
                }
                if let Some(c) = cam {
                    a.cam.pos = glam::Vec3::new(c[0], c[1], c[2]);
                    a.cam.yaw = c[3];
                    a.cam.pitch = c[4];
                }
                a.radius = view.clamp(16, 1024);
                Ok(Box::new(a) as Box<dyn scene::Scene>)
            })
        }
        _ => bail!("{USAGE}"),
    };
    if o.has("touch") {
        let _ = app::SHOT_TOUCH.set(true);
    }
    // --bench FRAMES [--size WxH]: GPU time per frame offscreen, the ground
    // drawn each way (src/bench.rs).
    if let Some(frames) = o.value("bench") {
        let frames = frames.parse().context("--bench FRAMES")?;
        return crate::bench::run(
            crate::regress::size(o.value("size").unwrap_or("1280x720"))?,
            frames,
            make,
        )
        .map(|_| ());
    }
    match shot {
        Some(out) => app::screenshot((1280, 720), &out, make),
        None => app::run(make),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        parse_multiplayer_args, MultiplayerLaunch, MultiplayerMode, Opts, DEFAULT_MP_PORT,
    };

    fn parse(args: &[&str]) -> Opts {
        Opts::parse(args.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn no_mp_flags_returns_none() {
        let o = parse(&["play", "game"]);
        assert_eq!(parse_multiplayer_args(&o).expect("parse"), None);
    }

    #[test]
    fn mp_host_parses_port_session_name_and_password() {
        let o = parse(&[
            "play",
            "game",
            "--mp-host",
            "--mp-port",
            "29172",
            "--mp-session",
            "Valley",
            "--mp-name",
            "Host",
            "--mp-password",
            "pw",
        ]);
        assert_eq!(
            parse_multiplayer_args(&o).expect("parse"),
            Some(MultiplayerLaunch {
                mode: MultiplayerMode::Host {
                    port: 29172,
                    session_name: "Valley".into(),
                },
                player_name: Some("Host".into()),
                password: Some("pw".into()),
            })
        );
    }

    #[test]
    fn mp_join_and_observe_default_port_when_omitted() {
        let j = parse(&["play", "game", "--mp-join", "192.168.1.10"]);
        assert_eq!(
            parse_multiplayer_args(&j).expect("join"),
            Some(MultiplayerLaunch {
                mode: MultiplayerMode::Join {
                    addr: format!("192.168.1.10:{DEFAULT_MP_PORT}")
                        .parse()
                        .expect("addr"),
                },
                player_name: None,
                password: None,
            })
        );

        let obs = parse(&["play", "game", "--mp-observe", "127.0.0.1:29175"]);
        assert_eq!(
            parse_multiplayer_args(&obs).expect("obs"),
            Some(MultiplayerLaunch {
                mode: MultiplayerMode::Observe {
                    addr: "127.0.0.1:29175".parse().expect("addr"),
                },
                player_name: None,
                password: None,
            })
        );
    }

    #[test]
    fn mp_flags_reject_conflicting_modes_and_zero_port() {
        let conflict = parse(&["play", "game", "--mp-host", "--mp-join", "127.0.0.1:29170"]);
        assert!(parse_multiplayer_args(&conflict).is_err());

        let zero_port = parse(&["play", "game", "--mp-host", "--mp-port", "0"]);
        assert!(parse_multiplayer_args(&zero_port).is_err());
    }
}
