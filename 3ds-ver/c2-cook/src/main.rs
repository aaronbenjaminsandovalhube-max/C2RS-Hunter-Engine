//! `c2-cook`: turns your game (vanilla, or with add-on mods / a recipe) into
//! one pack file for the 3DS: every area, animal and weapon as game files,
//! their textures and sounds already converted for the 3DS, and the menu
//! pictures. The 3DS loads only what is picked for a hunt.
//!
//! ```text
//! c2-cook --game ../source/c2-original [--overlay DIR]... [--mod DIR]...
//!         [--recipe R.toml --mods DIR] [--balance FILE] [--areas 1,2] [--target n3ds|o3ds]
//!         [--force] --out c2rs.c2pk
//! ```

use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{bail, Context, Result};
use c2_core::area::TimeOfDay;
use c2_core::color::image_to_rgba8;
use c2_core::dino::DinoInfo;
use c2_core::game::WeaponInfo;
use c2_core::model::PreparedModel;
use c2_core::sound::SAMPLE_RATE;
use c2_formats::cooked::{tile, write_pack_sharing, write_texture, TexFormat};
use c2_formats::limits::{bounded, MAX_SOUND_BYTES};
use c2_net::PackIdentity;
use c2_vfs::{MemBackend, Vfs};

mod area_sounds;
mod base_check;
/// The 3DS's memory plan, for `--plan` and its tests (the app itself only
/// builds for the console).
#[path = "../../c2-3ds/src/budget.rs"]
#[allow(dead_code)]
mod budget;
mod check;
/// The 3DS Field Guide's places and file layout, tested here on the host.
#[cfg(test)]
#[path = "../../c2-3ds/src/menu/guide_layout.rs"]
#[allow(dead_code)]
mod guide_layout;
/// The 3DS setup grids' cells by item, tested here on the host.
#[cfg(test)]
#[path = "../../c2-3ds/src/menu/item_grid.rs"]
mod item_grid;
mod mission_skip;
/// The 3DS Missions tab's logic and places, tested here on the host.
#[cfg(test)]
#[path = "../../c2-3ds/src/menu/missions_view.rs"]
#[allow(dead_code)]
mod missions_view;
mod overlay_check;
mod pack_budget;
/// The 3DS's reading of INFO.TXT, for `--plan` and the tests of what is
/// written here.
#[path = "../../c2-3ds/src/pack_info.rs"]
#[allow(dead_code)]
mod pack_info;
mod pack_weapons;
mod plan_report;
/// The 3DS's reading of the pack's rules (`--check` hunts by them).
#[path = "../../c2-3ds/src/rules.rs"]
#[allow(dead_code)]
mod rules;
/// The 3DS test script's format, tested here on the host.
#[cfg(test)]
#[path = "../../c2-3ds/src/script.rs"]
#[allow(dead_code)]
mod script;
/// The 3DS title page's layout, tested here on the host.
#[cfg(test)]
#[path = "../../c2-3ds/src/menu/title_layout.rs"]
mod title_layout;
mod wiiu;

const USAGE: &str = "usage:
  c2-cook --game <GAME_DIR> [--overlay DIR]... [--mod MOD]...
          [--recipe RECIPE.toml --mods DIR...] [--balance FILE] [--areas N,N]
          [--phone-game DIR --phone-pictures weapons,animals,scope]
          [--offer-survival] [--accept-base] [--accept-overlay ID]...
          [--target n3ds|o3ds] [--force]
          --out <PACK.c2pk>

  c2-cook --game <GAME_DIR> ... --target wiiu [--title NAME] --out <DIR>
                                the game as the Wii U reads it: a folder of the
                                merged game files (upper-case names), with
                                INFO.TXT and an index, for `wiiu/apps/<name>/`

  c2-cook --check <PACK.c2pk>   loads a pack as the 3DS does and plays a short
                                hunt for each animal (finds missing files);
                                with --bench NAME, that animal up close, killed

  c2-cook --plan <PACK.c2pk>    the memory plan the 3DS makes for each area:
                                animals, secrets, ambient and aquatic animals
                                that fit with one pick and with the costliest

  --overlay  a game folder copied over GAME_DIR first (e.g. the Modder's
             Edition, which most add-ons are made for); repeatable
  --mod      an add-on merged over GAME_DIR and the overlays; repeatable. Not
             over a game combined from standalones: add it to the recipe that
             combines them (`c2-pc recipe build`), then cook that folder
  --accept-base  with --recipe: cook although --game differs from the recipe's
             base game (another version of the same game)
  --accept-overlay  with --recipe: cook with the folder given as --mods ID=FOLDER
             for the recipe's pinned overlay ID although its files differ
             (another release or your own edit of it); repeatable
  --balance  prices and scores over the game (a balance file; see `c2-pc balance`)
  --menu-art the menu style: a game folder whose title art is used (Ice Age's)
  --phone-game  a game built from your APK (`c2-pc mobile-base`): with
             --phone-pictures, its weapon pictures, animal pictures (and call
             icons from them) and scope mask replace the game's own, matched
             by model file
  --offer-survival  the menus offer survival (off by default; always on for
             a game built from your APK)
  --areas    only these areas (default: all, plus the trophy room)
  --target   n3ds (New 3DS, default) or o3ds (Old 3DS / 2DS: smaller textures, shorter view)
  --force    write the pack even if it is over the target's memory budget
  --skip-list FILE  write the missions the 3DS plan leaves out to FILE (one
             per line: id, title, area, reason, tab-separated; empty if none)
  --skip-list-only  with --skip-list: stop once it is written, no pack
  --no-sound a pack with no sounds at all (to measure what sound costs in
             memory and speed; the app starts without audio)

Copy the pack to sdmc:/3ds/c2rs/ on the SD card. Several packs (say
c2rs.c2pk and modded.c2pk) can sit side by side: the app asks which one.";

/// What a target can hold.
struct Profile {
    name: &'static str,
    /// Terrain tile size in the atlas (the originals are 128x128).
    terrain_tile: usize,
    /// Largest side for object / character / weapon textures (originals 256).
    model_tex: usize,
    /// View distance in cells.
    view: u32,
    /// Ground at full detail up to this many cells; past it, a quad per
    /// 2x2 cells (the original past `ctViewR1`, `renderd3d.cpp`).
    detail: u32,
    /// Objects are drawn up to this many cells away.
    object_view: u32,
    /// Main memory (heap) the app may use while loading, KiB.
    heap_kb: usize,
    /// GPU (linear) memory for textures, vertex buffers and sounds, KiB.
    linear_kb: usize,
    /// Sound sample rate (the originals are 22050 Hz).
    sound_rate: u32,
    /// An area's random sounds and ambient loops together fit this, KiB.
    area_sound_kb: usize,
    /// A character's animations at most this big (KiB); bigger ones keep
    /// every other frame until they fit (add-ons can be huge).
    anim_kb: usize,
}

const N3DS: Profile = Profile {
    name: "n3ds",
    terrain_tile: 64,
    model_tex: 128,
    // The phone's 76 cells (`Game::Process`), drawn by the 3DS's frustum
    // culled chunks; full detail to the 42 drawn before.
    view: 76,
    detail: 42,
    object_view: 28,
    // ~124 MiB for the app: 24 MiB linear (`c2-3ds` sets it), code, slack.
    heap_kb: 96 * 1024,
    linear_kb: 22 * 1024,
    sound_rate: SAMPLE_RATE,
    area_sound_kb: 4 * 1024,
    anim_kb: 6 * 1024,
};

const O3DS: Profile = Profile {
    name: "o3ds",
    terrain_tile: 32,
    model_tex: 64,
    // The owner's Old 3DS ran 26 / 18 at 60 fps with time to spare.
    // Farther than the 34 drawn before (full detail to there): a guess
    // until measured on hardware.
    view: 56,
    detail: 34,
    object_view: 24,
    // 64 MiB for the app: 24 MiB linear, code, slack.
    heap_kb: 34 * 1024,
    linear_kb: 22 * 1024,
    sound_rate: SAMPLE_RATE,
    area_sound_kb: 4 * 1024,
    anim_kb: 2 * 1024,
};

/// Every other frame of each animation, timing kept (the engine blends
/// between frames, so motion stays smooth, with less detail).
fn halve_frames(car: &mut c2_formats::car::Car) {
    let n = car.mesh.vertices.len() * 3;
    for a in &mut car.animations {
        if a.frames < 4 || n == 0 {
            continue;
        }
        let keep = a.frames.div_ceil(2);
        let mut data = Vec::with_capacity(keep * n);
        for f in (0..a.frames).step_by(2) {
            if let Some(fr) = a.data.get(f * n..(f + 1) * n) {
                data.extend_from_slice(fr);
            }
        }
        // Same length: frames / kps.
        a.kps = ((i64::from(a.kps) * keep as i64 + a.frames as i64 / 2) / a.frames as i64).max(1)
            as i32;
        a.frames = data.len() / n;
        a.data = data;
    }
}

fn anim_bytes(car: &c2_formats::car::Car) -> usize {
    car.animations.iter().map(|a| a.data.len() * 2).sum()
}

/// Counts heap use, so the cooker can measure what loading a pack takes.
struct Counting;

static IN_USE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn note(grow: usize, shrink: usize) {
    let now = IN_USE.fetch_add(grow, Ordering::Relaxed) + grow;
    PEAK.fetch_max(now, Ordering::Relaxed);
    IN_USE.fetch_sub(shrink, Ordering::Relaxed);
}

// A GlobalAlloc must be unsafe; it only forwards to the system allocator.
#[allow(unsafe_code)]
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            note(l.size(), 0);
        }
        p
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        note(0, l.size());
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, new) };
        if !q.is_null() {
            // Old and new blocks briefly coexist.
            note(new, l.size());
        }
        q
    }
}

#[global_allocator]
static ALLOC: Counting = Counting;

/// Peak heap bytes for loading the pack the way `c2-3ds` does
/// (`Game::load` in `c2-3ds/src/hunt.rs`; keep the two in step), with the
/// models in `models` (by `model_key`) and weapons in `weapons`. Measured
/// here on the PC, where pointers are wider, so it errs on the high side.
fn load_peak(
    entries: &[(String, Vec<u8>)],
    area: &str,
    dialect: bool,
    models: &[String],
    weapons: &[usize],
) -> Result<usize> {
    let mut mem = MemBackend::new();
    for (name, data) in entries {
        mem.insert(name, data.clone());
    }
    let mut vfs = Vfs::new();
    vfs.push("pack", Box::new(mem));
    let base = IN_USE.load(Ordering::Relaxed);
    PEAK.store(base, Ordering::Relaxed);
    let area_data = c2_core::load::area_with(&vfs, area, TimeOfDay::Day, true)?;
    let res = if dialect {
        let raw = c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(
            &vfs.read("HUNTDAT/_RES.TXT")?,
        ))?;
        let h = c2_formats::mee::Hunt {
            area: c2_formats::mee::area_of(area),
            time: 1,
            picked: c2_formats::bits::Bits::ALL,
        };
        c2_core::mee::read(&raw, &h).res
    } else {
        c2_core::load::res(&vfs)?
    };
    let keys: Vec<String> = res
        .characters
        .iter()
        .map(|d| c2_formats::cooked::model_key(&DinoInfo::from_def(d).file))
        .collect();
    let s = c2_core::load::species_with(&vfs, &res, &|i| {
        keys.get(i).is_some_and(|k| models.contains(k))
    });
    let w = c2_core::load::weapons_with(&vfs, &res, &|i| weapons.contains(&i));
    let loaded = (area_data, res, s, w);
    let peak = PEAK.load(Ordering::Relaxed).saturating_sub(base);
    drop(loaded);
    Ok(peak)
}

#[derive(Default)]
struct Args {
    game: Option<PathBuf>,
    check: Option<PathBuf>,
    /// `--plan PACK`: print the 3DS's memory plan for each area.
    plan: Option<PathBuf>,
    bench: Option<String>,
    overlays: Vec<PathBuf>,
    mods: Vec<PathBuf>,
    recipe: Option<PathBuf>,
    /// `--accept-base`: cook over a game that differs from the recipe's base.
    accept_base: bool,
    /// `--accept-overlay ID` (repeatable): cook with that pinned overlay's
    /// folder although it differs from the recipe.
    accept_overlays: Vec<String>,
    /// `--mods` (repeatable): downloads folders, or a mod's own folder.
    mods_dirs: Vec<PathBuf>,
    balance: Option<PathBuf>,
    /// Menu style: the game folder whose title art is used (Ice Age's).
    menu_art: Option<PathBuf>,
    areas: Option<String>,
    target: Option<String>,
    /// The game's name on the Wii U's title screen.
    title: Option<String>,
    /// A game built from the APK, and which of its pictures to use.
    phone_game: Option<PathBuf>,
    phone_pictures: Option<String>,
    force: bool,
    /// `--no-sound`: a pack without any sound (for measuring what sound costs).
    no_sound: bool,
    /// `--offer-survival`: the pack's menus offer survival (the launcher's
    /// switch; always for a game built from the APK).
    offer_survival: bool,
    out: Option<PathBuf>,
    /// `--skip-list FILE`: where the skipped missions are written.
    skip_list: Option<PathBuf>,
    /// `--skip-list-only`: stop after writing it.
    skip_list_only: bool,
}

fn parse_args() -> Result<Args> {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = || {
            it.next()
                .with_context(|| format!("{arg} needs a value\n\n{USAGE}"))
        };
        match arg.as_str() {
            "--game" => a.game = Some(val()?.into()),
            "--mod" => a
                .mods
                .extend(c2_mods::expand_addons(std::path::Path::new(&val()?))),
            "--overlay" => a.overlays.push(val()?.into()),
            "--check" => a.check = Some(val()?.into()),
            "--plan" => a.plan = Some(val()?.into()),
            "--bench" => a.bench = Some(val()?),
            "--recipe" => a.recipe = Some(val()?.into()),
            "--mods" => a.mods_dirs.push(val()?.into()),
            "--accept-base" => a.accept_base = true,
            "--accept-overlay" => a.accept_overlays.push(val()?),
            "--balance" => a.balance = Some(val()?.into()),
            "--menu-art" => a.menu_art = Some(val()?.into()),
            // Older launchers' survival choices: survival is always
            // Classic / Modded now.
            "--mobile-survival" | "--survival-modes" => {
                val()?;
            }
            "--areas" => a.areas = Some(val()?),
            "--target" => a.target = Some(val()?),
            "--title" => a.title = Some(val()?),
            "--phone-game" => a.phone_game = Some(val()?.into()),
            "--phone-pictures" => a.phone_pictures = Some(val()?),
            "--out" => a.out = Some(val()?.into()),
            "--skip-list" => a.skip_list = Some(val()?.into()),
            "--skip-list-only" => a.skip_list_only = true,
            "--force" => a.force = true,
            "--no-sound" => a.no_sound = true,
            "--offer-survival" => a.offer_survival = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            other => bail!("unknown argument {other:?}\n\n{USAGE}"),
        }
    }
    Ok(a)
}

/// The game as the engine would see it: vanilla (with any overlays), plus
/// mods or a recipe.
/// The game, add-ons and recipe merged, with the balance file's prices and
/// scores over them (`c2_mods::balance`, as `c2-pc play --balance`); and the
/// content fingerprint of the merged game before anything added here.
fn merged(a: &Args, game: &Path) -> Result<(Vfs, PackIdentity)> {
    let mut vfs = merged_game(a, game)?;
    let identity =
        PackIdentity::new(c2_mods::fingerprint::compute(&vfs).context("fingerprinting the game")?);
    println!("content fingerprint {}", identity.fingerprint);
    if let Some(layer) = species_registry(&vfs)? {
        vfs.push("species registry", Box::new(layer));
    }
    // The Field Guide pictures modders supply (D56), when the game was not
    // built by `c2-pc` (which places them already).
    let pictures = c2_mods::skin_pictures::layer_console(&vfs);
    for n in &pictures.skipped {
        eprintln!("  skin picture left out: {n}");
    }
    if pictures.copied > 0 {
        vfs.push("skin pictures", Box::new(pictures.layer));
    }
    if let Some(f) = &a.balance {
        let b = c2_mods::balance::Balance::load(f)?;
        let layer = c2_mods::balance::apply(&vfs, &b)
            .with_context(|| format!("applying {}", f.display()))?;
        vfs.push("balance", Box::new(layer));
    }
    if let (Some(dir), Some(want)) = (&a.phone_game, &a.phone_pictures) {
        let layer = phone_pictures(&vfs, dir, want)
            .with_context(|| format!("taking pictures from {}", dir.display()))?;
        vfs.push("phone pictures", Box::new(layer));
    }
    // Survival in the menus: the launcher's switch, or a game built from
    // the APK (its menus always offer it).
    if a.offer_survival || c2_mods::pack::find_path(game, "HUNTDAT/MOBILE").is_some() {
        vfs.push("survival", Box::new(offer_survival(&vfs)));
    }
    Ok((vfs, identity))
}

/// The game's `_RULES.TXT` with the `survival` line (the rest kept).
/// An active build's species registry, cooked for the consoles
/// (`HUNTDAT/_SPECIES.TXT`, docs/SPECIES-VARIANTS.md P11): the record's
/// names, trophy identity and skin groups, which the game applies at hunt
/// load. `None`: the build has none, or a shadow one (report only).
fn species_registry(vfs: &Vfs) -> Result<Option<MemBackend>> {
    let Ok(text) = vfs.read(c2_mods::species::packed::PATH) else {
        return Ok(None);
    };
    let p = c2_mods::species::packed::Packed::parse(&String::from_utf8_lossy(&text))
        .map_err(anyhow::Error::msg)
        .context(c2_mods::species::packed::PATH)?;
    if !p.active {
        return Ok(None);
    }
    let mut reg = c2_mods::species::cooked::cook(&p);
    // The record guard's base: each character's top-level identity in the
    // game's written `_RES.TXT`, as the PC game reads it at hunt load.
    if let Some(res) = vfs
        .read("HUNTDAT/_RES.TXT")
        .ok()
        .and_then(|b| c2_formats::res_txt::ResTxt::parse(&String::from_utf8_lossy(&b)).ok())
    {
        reg.set_bases(&res);
    }
    if let Err(e) = guide_classes(vfs, &p, &mut reg) {
        eprintln!("  {e}; the Field Guide uses the game's own classes");
    }
    let mut m = MemBackend::new();
    m.insert(c2_formats::species_reg::PATH, reg.to_text().into_bytes());
    Ok(Some(m))
}

/// The recipe's Field Guide classes (`HUNTDAT/_GUIDE.TXT`, D63) set on the
/// cooked registry. Nothing without the file; an error (the registry left as
/// it was) when there is one that can't be read.
fn guide_classes(
    vfs: &Vfs,
    p: &c2_mods::species::packed::Packed,
    reg: &mut c2_formats::species_reg::Registry,
) -> std::result::Result<(), String> {
    use c2_mods::species::guide_class::{cook_in, PATH};
    if vfs.resolve(PATH).is_none() {
        return Ok(());
    }
    let file = vfs.read(PATH).map_err(|e| format!("{PATH}: {e}"))?;
    cook_in(reg, p, &file)
}

fn offer_survival(vfs: &Vfs) -> MemBackend {
    let mut r = c2_core::load::rules(vfs);
    r.survival = true;
    let mut m = MemBackend::new();
    m.insert(c2_formats::rules::PATH, r.to_text().into_bytes());
    m
}

/// `--phone-pictures`: the phone game's pictures in place of the game's
/// own (owner, 2026-11-01): weapons (`MENU/PICS/WEAPONn.TGA`) and animals
/// (`DINOn.TGA`) where both games have the model, matched by its file
/// (the names differ: "Moshops", "Moschops"); the call icons from the
/// animals' pictures (the phone has none); the scope's mask
/// (`c2_mods::mobile::SCOPE`).
fn phone_pictures(vfs: &Vfs, dir: &Path, want: &str) -> Result<MemBackend> {
    let phone = c2_mods::vanilla(&[dir.to_path_buf()])?;
    let want = |k: &str| want.split(',').any(|w| w.trim().eq_ignore_ascii_case(k));
    let same = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
    let pics = "HUNTDAT/MENU/PICS";
    let mut layer = MemBackend::new();
    let (mine, theirs) = (rules(vfs)?, rules(&phone)?);
    if want("weapons") {
        let files = |r: &Rules| -> Vec<String> {
            r.res
                .weapons
                .iter()
                .map(|w| WeaponInfo::from_def(w).file)
                .collect()
        };
        let theirs = files(&theirs);
        for (i, f) in files(&mine).iter().enumerate() {
            let Some(j) = theirs.iter().position(|g| same(f, g)) else {
                continue;
            };
            if let Ok(d) = phone.read(&format!("{pics}/WEAPON{}.TGA", j + 1)) {
                layer.insert(&format!("{pics}/WEAPON{}.TGA", i + 1), d);
            }
        }
    }
    if want("animals") {
        for (k, f) in &mine.slot_files {
            let Some((m, _)) = theirs.slot_files.iter().find(|(_, g)| same(f, g)) else {
                continue;
            };
            let Ok(d) = phone.read(&format!("{pics}/DINO{}.TGA", m + 1)) else {
                continue;
            };
            if let Some(icon) = square_middle(&d) {
                layer.insert(&format!("{pics}/CALL{}.TGA", k + 1), icon);
            }
            layer.insert(&format!("{pics}/DINO{}.TGA", k + 1), d);
        }
    }
    if want("scope") {
        if let Some(m) = c2_mods::mobile::scope_mask(&phone) {
            layer.insert(c2_mods::mobile::SCOPE, m);
        }
    }
    Ok(layer)
}

/// A menu picture's middle square, as a `.TGA` (a call icon).
fn square_middle(tga: &[u8]) -> Option<Vec<u8>> {
    let p = c2_formats::tga::parse_console(tga).ok()?;
    let side = p.width.min(p.height);
    let x0 = (p.width - side) / 2;
    let pixels = (0..side)
        .flat_map(|y| {
            let i = y * p.width + x0;
            p.pixels
                .get(i..i + side)
                .unwrap_or_default()
                .iter()
                .copied()
        })
        .collect::<Vec<u16>>();
    (pixels.len() == side * side).then(|| {
        c2_formats::tga::write(&c2_formats::tga::Picture {
            width: side,
            height: side,
            pixels,
        })
    })
}

/// Whether the game has add-ons: given here (`--mod`, a recipe's mods), or
/// built in by `c2-pc` (`MERGE_REPORT.md` lists layers past the base's).
/// The 3DS offers "random ambients" only then (owner, 2026-11-01).
fn has_addons(a: &Args, game: &Path) -> bool {
    if !a.mods.is_empty() {
        return true;
    }
    if let Some(r) = &a.recipe {
        if c2_mods::recipe::Recipe::load(r).is_ok_and(|r| !r.mods.is_empty()) {
            return true;
        }
    }
    let report = std::fs::read_to_string(game.join("MERGE_REPORT.md")).unwrap_or_default();
    report
        .split("## ")
        .find(|s| s.starts_with("Load order"))
        .is_some_and(|s| {
            s.lines().any(|l| {
                l.split_once(". ")
                    .is_some_and(|(n, _)| n.parse::<u32>().is_ok_and(|n| n > 0))
            })
        })
}

fn refuse_script_mods(dir: &Path) -> Result<()> {
    if let Some(why) = c2_mods::script_mod::refusal(dir) {
        bail!("{why}");
    }
    Ok(())
}

/// Refuses the games (base, overlays and the recipe's own overlays) and each
/// mod folder or `.zip` a recipe's mods were found in.
fn refuse_recipe_script_mods(bases: &[PathBuf], found: &[c2_mods::recipe::Located]) -> Result<()> {
    for dir in bases
        .iter()
        .chain(found.iter().filter_map(|l| l.root.as_ref()))
    {
        refuse_script_mods(dir)?;
    }
    Ok(())
}

fn merged_game(a: &Args, game: &Path) -> Result<Vfs> {
    let mut bases: Vec<PathBuf> = std::iter::once(game.to_path_buf())
        .chain(a.overlays.iter().cloned())
        .collect();
    for dir in bases.iter().chain(&a.mods) {
        refuse_script_mods(dir)?;
    }
    if let Some(r) = &a.recipe {
        let (recipe, warnings) = c2_mods::recipe::Recipe::load_checked(r)?;
        for w in warnings {
            eprintln!("{}: {w}", r.display());
        }
        if !recipe.standalones.is_empty() {
            bail!(
                "{} combines standalone games: build it first (c2-pc recipe build ... --out DIR), then --game DIR",
                r.display()
            );
        }
        if a.mods_dirs.is_empty() && !(recipe.mods.is_empty() && recipe.overlays.is_empty()) {
            bail!("--recipe needs --mods DIR");
        }
        base_check::check(r, &recipe, game, a.accept_base)?;
        // The recipe's own overlays, when it lists them, over the game.
        if !recipe.overlays.is_empty() {
            bases.truncate(1);
            bases.extend(overlay_check::folders(
                &recipe,
                &a.mods_dirs,
                &a.accept_overlays,
            )?);
        }
        let mut pack = recipe_pack(a, r, &recipe, &bases, true)?;
        // The consoles have no variant-card runtime: each card cooks as the
        // species-registry link it converts to (D50), in memory; the recipe
        // file is not touched.
        if pack.vfs.resolve(c2_mods::variants::PATH).is_some() {
            let recipe = cards_as_links(&pack, recipe)?;
            pack = recipe_pack(a, r, &recipe, &bases, false)?;
        }
        return Ok(pack.vfs);
    }
    let game = &bases[..];
    if a.mods.is_empty() {
        return Ok(c2_mods::vanilla(game)?);
    }
    let vanilla = c2_mods::vanilla(game)?;
    let mods = a
        .mods
        .iter()
        .map(|m| c2_mods::load_mod(&vanilla, m))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(c2_mods::build(game, mods)?.vfs)
}

/// The recipe's pack: mods merged, settings applied, species answers made.
/// `report`: print what looks wrong in the settings (once per cook).
fn recipe_pack(
    a: &Args,
    r: &Path,
    recipe: &c2_mods::recipe::Recipe,
    bases: &[PathBuf],
    report: bool,
) -> Result<c2_mods::Pack> {
    let game = bases;
    let found = c2_mods::recipe::locate(recipe, &a.mods_dirs);
    refuse_recipe_script_mods(bases, &found)?;
    let vanilla = c2_mods::vanilla(game)?;
    for l in found.iter().filter(|l| !l.complete()) {
        eprintln!(
            "mod '{}': {} missing, {} different — get it from {}",
            l.id,
            l.missing.len(),
            l.mismatched.len(),
            if l.url.is_empty() { "?" } else { &l.url }
        );
    }
    let (sources, opts) = c2_mods::recipe::prepare(r, recipe, &found, &vanilla)?;
    let mut pack = c2_mods::build_with(game, sources, &opts)?;
    // The recipe's settings, as `c2-pc recipe build` writes them (no
    // standalones here, so no residents).
    c2_mods::recipe::apply_settings(&mut pack, recipe, &[])?;
    // What looks wrong in the recipe's settings (warnings only).
    use c2_mods::validate::{validate, Names, Platform};
    let platform = if a.target.as_deref() == Some("wiiu") {
        Platform::WiiU
    } else {
        Platform::ThreeDs
    };
    let names = Names::read(&pack.vfs).ok();
    if report {
        for w in validate(recipe, names.as_ref(), platform) {
            eprintln!("{}: {w}", r.display());
        }
    }
    species_answers(&mut pack, recipe, bases, names.as_ref())?;
    Ok(pack)
}

/// `recipe` with each variant card replaced by the registry link it
/// converts to, from `pack`'s own `VARIANTS.TOML` and `SPECIES.TOML`.
fn cards_as_links(
    pack: &c2_mods::Pack,
    mut recipe: c2_mods::recipe::Recipe,
) -> Result<c2_mods::recipe::Recipe> {
    let text = |path: &str| -> Result<String> {
        let b = pack
            .vfs
            .read(path)
            .with_context(|| format!("reading {path}"))?;
        Ok(String::from_utf8_lossy(&b).into_owned())
    };
    let legacy = c2_mods::variants::Packed::parse(&text(c2_mods::variants::PATH)?)
        .map_err(anyhow::Error::msg)
        .context(c2_mods::variants::PATH)?;
    let p = c2_mods::species::packed::Packed::parse(&text(c2_mods::species::packed::PATH)?)
        .map_err(anyhow::Error::msg)
        .context(c2_mods::species::packed::PATH)?;
    if !p.active {
        bail!("recipe variant cards cook as species-registry links, which need the registry on");
    }
    for card in std::mem::take(&mut recipe.variants) {
        let c = c2_mods::species::convert::convert(
            &card.id,
            &legacy,
            &p,
            &recipe.settings.species.link,
        )
        .map_err(|e| anyhow::anyhow!("variant card '{}' can't cook for a console: {e}", card.id))?;
        eprintln!(
            "  variant card '{}' cooked as link '{}'",
            card.id, c.link.id
        );
        recipe.settings.species.link.push(c.link);
    }
    Ok(recipe)
}

/// The recipe's species answers (identities, scores, radar dots, skins,
/// links, Field Guide classes), applied as `c2-pc recipe build` does, and
/// the registry they make as the game's `HUNTDAT/SPECIES.TOML` for
/// [`species_registry`]. The recipe's own registry mode decides (active by
/// default); a registry that can't be read from the base game leaves the
/// answers out with a warning, as `c2-pc` does.
fn species_answers(
    pack: &mut c2_mods::Pack,
    recipe: &c2_mods::recipe::Recipe,
    bases: &[PathBuf],
    names: Option<&c2_mods::validate::Names>,
) -> Result<()> {
    use c2_mods::species::{self, pipeline, settings::RegistryMode};
    let mode = recipe.settings.species.registry;
    let s = &recipe.settings.species;
    if mode == RegistryMode::Off {
        if !s.class.is_empty() {
            eprintln!("Field Guide classes need the species registry on; not applied");
        }
        return Ok(());
    }
    let wrong = [
        species::rarity::check(&s.rarity),
        species::links::check(&s.link),
    ]
    .concat();
    if !wrong.is_empty() {
        bail!("{}", wrong.join("; "));
    }
    let registries = match species::source::from_dirs(c2_mods::variants::BASE, bases, true) {
        Ok(r) => vec![r],
        Err(e) => {
            eprintln!(
                "species registry: the base game could not be read ({e}); answers not applied"
            );
            return Ok(());
        }
    };
    let mut unread = Vec::new();
    let others: Vec<&str> = registries.iter().map(|r| r.source.as_str()).collect();
    let addons = pipeline::addon_sources(pack, &others, &mut unread);
    let merged = pack.merged.res.clone();
    let menu = names.map(|n| n.animals.clone()).unwrap_or_default();
    let active = mode == RegistryMode::Active;
    let done = pipeline::apply_answers(pack, recipe, active, &registries, &addons, &merged, &menu)?;
    let layer = pipeline::registry_layer(
        &pack.vfs,
        &menu,
        &registries,
        &addons,
        &merged,
        s,
        &pipeline::BuildFacts {
            active,
            lost: &[],
            generated: &done.generated,
            changed: &done.changed,
            overridden: &done.overridden,
        },
    )?;
    pack.vfs.push("species registry", Box::new(layer));
    Ok(())
}

/// Box-filters a square-ish RGBA8 image down by an integer factor. Alpha is
/// kept binary (cut-out textures): a texel is opaque if most of its block
/// is, and takes the average colour of the opaque ones.
fn downscale(rgba: &[u8], w: usize, h: usize, nw: usize, nh: usize) -> Vec<u8> {
    let (fx, fy) = ((w / nw).max(1), (h / nh).max(1));
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            let (mut sum, mut all, mut opaque) = ([0u32; 3], [0u32; 3], 0u32);
            for dy in 0..fy {
                for dx in 0..fx {
                    let i = ((y * fy + dy) * w + x * fx + dx) * 4;
                    let Some(p) = rgba.get(i..i + 4) else {
                        continue;
                    };
                    for k in 0..3 {
                        all[k] += u32::from(p[k]);
                        if p[3] >= 128 {
                            sum[k] += u32::from(p[k]);
                        }
                    }
                    opaque += u32::from(p[3] >= 128);
                }
            }
            let n = (fx * fy) as u32;
            let (c, d) = if opaque > 0 { (sum, opaque) } else { (all, n) };
            out.extend(c.map(|v| (v / d) as u8));
            out.push(if opaque * 2 >= n { 255 } else { 0 });
        }
    }
    out
}

/// Area-averaged resize of an RGBA8 image to `nw` x `nh`, placed at the
/// top left of a transparent `cw` x `ch` canvas (power-of-two for the GPU).
fn fit(rgba: &[u8], w: usize, h: usize, nw: usize, nh: usize, cw: usize, ch: usize) -> Vec<u8> {
    let mut out = vec![0u8; cw * ch * 4];
    for y in 0..nh.min(ch) {
        for x in 0..nw.min(cw) {
            let (x0, x1) = (x * w / nw, ((x + 1) * w / nw).max(x * w / nw + 1));
            let (y0, y1) = (y * h / nh, ((y + 1) * h / nh).max(y * h / nh + 1));
            let (mut sum, mut n) = ([0u32; 4], 0u32);
            for sy in y0..y1.min(h) {
                for sx in x0..x1.min(w) {
                    let i = (sy * w + sx) * 4;
                    if let Some(p) = rgba.get(i..i + 4) {
                        for k in 0..4 {
                            sum[k] += u32::from(p[k]);
                        }
                        n += 1;
                    }
                }
            }
            let d = (y * cw + x) * 4;
            for k in 0..4 {
                out[d + k] = (sum[k] / n.max(1)) as u8;
            }
        }
    }
    out
}

/// The 8x8 font (ASCII 32..=127, 16 per row) as white-on-clear, 128x64.
fn font() -> Vec<u8> {
    use font8x8::{UnicodeFonts, BASIC_FONTS};
    let mut px = vec![0u8; 128 * 64 * 4];
    for code in 32u32..128 {
        let Some(glyph) = char::from_u32(code).and_then(|c| BASIC_FONTS.get(c)) else {
            continue;
        };
        let (cx, cy) = ((code - 32) as usize % 16 * 8, (code - 32) as usize / 16 * 8);
        for (row, bits) in glyph.iter().enumerate() {
            for col in 0..8 {
                if bits & (1 << col) != 0 {
                    let i = ((cy + row) * 128 + cx + col) * 4;
                    px[i..i + 4].copy_from_slice(&[255; 4]);
                }
            }
        }
    }
    px
}

/// 16-bit mono PCM at `rate` from `pcm` in format (`rate0`, `channels`,
/// `bits`): channels averaged, resampled linearly. Empty if that would pass
/// [`MAX_SOUND_BYTES`], as a very low `rate0` makes it.
fn to_mono16(pcm: &[u8], rate0: u32, channels: u16, bits: u16, rate: u32) -> Vec<u8> {
    let ch = usize::from(channels.max(1));
    let samples: Vec<f32> = if bits == 8 {
        pcm.iter()
            .map(|&b| (f32::from(b) - 128.0) * 256.0)
            .collect()
    } else {
        pcm.as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes(*b)))
            .collect()
    };
    let mono: Vec<f32> = samples
        .chunks(ch)
        .map(|f| f.iter().sum::<f32>() / f.len() as f32)
        .collect();
    if mono.is_empty() {
        return Vec::new();
    }
    let step = f64::from(rate0.max(1)) / f64::from(rate.max(1));
    let n = (mono.len() as f64 / step) as usize;
    let Some(bytes) = bounded(n, 2, MAX_SOUND_BYTES) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(bytes);
    for i in 0..n {
        let t = i as f64 * step;
        let (k, f) = (t as usize, (t.fract()) as f32);
        let a = mono[k.min(mono.len() - 1)];
        let b = mono[(k + 1).min(mono.len() - 1)];
        let v = (a + (b - a) * f).clamp(-32768.0, 32767.0) as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

struct Cooker {
    profile: &'static Profile,
    entries: Vec<(String, Vec<u8>)>,
    /// Linear memory by scope ("hunt" = every hunt, "AREAn", "char{i}",
    /// "wpn{i}", "menu") and kind, KiB.
    linear: BTreeMap<String, BTreeMap<&'static str, usize>>,
    /// The scope `add_linear` counts into.
    scope: String,
    /// Sounds go in as 16-bit mono at this rate.
    sound_rate: u32,
    /// False for `--no-sound`: no sound goes in the pack.
    sound_on: bool,
    /// Main memory a loaded model takes, by scope, KiB (about its cooked
    /// file).
    heap: BTreeMap<String, usize>,
    /// Face corners of the model cooked in each scope: one animal of it
    /// takes a vertex buffer that long while it is drawn (`inst.*`).
    corners: BTreeMap<String, usize>,
}

impl Cooker {
    fn add(&mut self, name: impl Into<String>, data: Vec<u8>) {
        self.entries.push((name.into(), data));
    }

    /// A game file, copied as the engine reads it.
    fn copy(&mut self, vfs: &Vfs, path: &str) -> Result<()> {
        let d = vfs.read(path).with_context(|| format!("reading {path}"))?;
        self.add(path, d);
        Ok(())
    }

    /// A model file without what the 3DS gets elsewhere: its texture (now a
    /// `.TX`) and its sounds' samples (kept as empty sounds, so indices
    /// hold; the samples go to `C2RS/SND/{snd}{k}.PCM`).
    fn car(&mut self, vfs: &Vfs, path: &str, snd: &str) -> Result<Vec<u8>> {
        self.car_as(vfs, path, path, snd)
    }

    /// [`Cooker::car`], packed as `name` rather than under its own path.
    fn car_as(&mut self, vfs: &Vfs, path: &str, name: &str, snd: &str) -> Result<Vec<u8>> {
        let mut car =
            c2_formats::car::parse(&vfs.read(path)?).with_context(|| format!("parsing {path}"))?;
        let prepared = PreparedModel::from_mesh(&car.mesh);
        self.corners
            .insert(self.scope.clone(), prepared.faces.len() * 3);
        let rgba = prepared.texture_rgba;
        car.mesh.texture = Vec::new();
        let before = anim_bytes(&car);
        while anim_bytes(&car) > self.profile.anim_kb * 1024 {
            let was = anim_bytes(&car);
            halve_frames(&mut car);
            if anim_bytes(&car) >= was {
                break;
            }
        }
        if anim_bytes(&car) < before {
            println!(
                "  {path}: animations {:.1} -> {:.1} MiB (fewer frames)",
                before as f32 / 1048576.0,
                anim_bytes(&car) as f32 / 1048576.0
            );
        }
        for (k, s) in car.sounds.iter_mut().enumerate() {
            let pcm = std::mem::take(&mut s.pcm);
            self.sound(&format!("{snd}{k}"), &pcm, SAMPLE_RATE, 1, 16);
        }
        let bytes = c2_formats::car::write(&car);
        // Parsed, a model is a little bigger than its file.
        *self.heap.entry(self.scope.clone()).or_default() += bytes.len() * 5 / 4 / 1024;
        self.add(name, bytes);
        Ok(rgba)
    }

    /// A sound as `C2RS/SND/{name}.PCM` (raw 16-bit mono at `sound_rate`).
    fn sound(&mut self, name: &str, pcm: &[u8], rate: u32, channels: u16, bits: u16) {
        if !self.sound_on {
            return;
        }
        let out = to_mono16(pcm, rate, channels, bits, self.sound_rate);
        if out.is_empty() {
            if !pcm.is_empty() {
                println!(
                    "  {name}: sound left out ({} bytes at {rate} Hz convert to nothing or to over {} MiB)",
                    pcm.len(),
                    MAX_SOUND_BYTES >> 20
                );
            }
            return;
        }
        self.count("sounds", out.len());
        self.add(format!("C2RS/SND/{name}.PCM"), out);
    }

    /// A `.WAV` from the game, if there.
    fn wav(&mut self, vfs: &Vfs, path: &str, name: &str) {
        let Some(w) = vfs
            .read(path)
            .ok()
            .and_then(|d| c2_formats::wav::parse(&d).ok())
        else {
            return;
        };
        let f = w.format.unwrap_or(c2_formats::wav::WavFormat::VANILLA);
        self.sound(name, &w.pcm, f.sample_rate, f.channels, f.bits);
    }

    /// A 2D picture, already sized, as an RGBA5551 texture.
    fn picture(&mut self, name: &str, rgba: &[u8], w: usize, h: usize) {
        let t = tile(rgba, w, h, TexFormat::Rgba5551);
        self.count("textures", t.data.len());
        self.add(name, write_texture(&t));
    }

    /// Counts `bytes` of linear memory of `kind` in the current scope.
    fn count(&mut self, kind: &'static str, bytes: usize) {
        *self
            .linear
            .entry(self.scope.clone())
            .or_default()
            .entry(kind)
            .or_default() += bytes / 1024;
    }

    /// An RGB565 texture (terrain, sky, map) from RGBA8.
    fn opaque(&mut self, name: &str, rgba: &[u8], w: usize, h: usize) {
        let t = tile(rgba, w, h, TexFormat::Rgb565);
        self.count("textures", t.data.len());
        self.add(name, write_texture(&t));
    }

    /// A menu picture (357x208 in the original) fitted to `w` wide, on a
    /// `w` x `w` canvas.
    fn menu_picture(&mut self, vfs: &Vfs, file: &str, name: &str, w: usize) {
        self.picture_at(vfs, &format!("HUNTDAT/MENU/PICS/{file}"), name, w);
    }

    /// [`Cooker::menu_picture`] from any `path`; whether it was read.
    fn picture_at(&mut self, vfs: &Vfs, path: &str, name: &str, w: usize) -> bool {
        let Ok(data) = vfs.read(path) else {
            return false;
        };
        let p = match c2_formats::tga::parse_console(&data) {
            Ok(p) => p,
            Err(e) => {
                // A file that is there but cannot be used (a picture over
                // the console size ceiling, an unsupported TGA type) is
                // reported, not dropped silently.
                eprintln!("  menu picture left out: {path}: {e}");
                return false;
            }
        };
        let px = image_to_rgba8(&p.pixels, false);
        let h = (w * p.height / p.width.max(1)).min(w);
        self.picture(name, &fit(&px, p.width, p.height, w, h, w, w), w, w);
        true
    }

    /// A menu picture of a model (as `menu_picture` lays one out: 128 wide,
    /// 357:208, on a 128 x 128 canvas), drawn at twice the size and
    /// averaged down.
    fn portrait(&mut self, vfs: &Vfs, path: &str, name: &str) {
        let Some(car) = vfs
            .read(path)
            .ok()
            .and_then(|d| c2_formats::car::parse(&d).ok())
        else {
            return;
        };
        let (w, h) = (256, 256 * 208 / 357);
        let Some(px) = c2_formats::portrait::render(&car.mesh, w, h, 0.6) else {
            return;
        };
        self.picture(name, &fit(&px, w, h, 128, h / 2, 128, 128), 128, 128);
    }

    /// A model texture (256x256 RGBA8) at the profile's size.
    fn model_texture(&mut self, name: String, rgba: &[u8]) {
        let side = self.profile.model_tex.min(256);
        let px = downscale(rgba, 256, 256, side, side);
        self.picture(&name, &px, side, side);
    }
}

/// One area (returns whether it has water): its map and slimmed RSC,
/// terrain atlas, object textures, the
/// three skies, the overview map and its sounds, under `C2RS/{name}/`.
fn cook_area(c: &mut Cooker, vfs: &Vfs, name: &str) -> Result<bool> {
    c.scope = name.to_string();
    let map_path = format!("HUNTDAT/AREAS/{name}.MAP");
    // Forests denser than the original's densest are thinned, the same for
    // everyone with this pack (`thin_objects`): over the square the 3DS
    // draws objects in, as many faces at most as the original's 48 cells.
    let rsc_only = c2_core::load::area(vfs, name, TimeOfDay::Day)?.rsc;
    let mut raw = c2_formats::map::parse(&vfs.read(&map_path)?)
        .with_context(|| format!("parsing {map_path}"))?;
    let window = 2 * c.profile.object_view as usize;
    let budget = c2_core::area::ORIGINAL_FACES_48 * (window * window) as u64 / (48 * 48);
    let thinned = c2_core::area::thin_objects(&mut raw, &rsc_only, window, budget);
    drop(rsc_only);
    if thinned > 0 {
        eprintln!(
            "  {name}: {thinned} trees and plants thinned (a forest denser than the original's)"
        );
        c.add(&map_path, c2_formats::map::write(&raw));
    } else {
        c.copy(vfs, &map_path)?;
    }
    drop(raw);
    // A trophy room's own layout, an area's own snow (the phone game's,
    // ours), when it has them.
    for ext in ["SPOT", "SNOW"] {
        let f = format!("HUNTDAT/AREAS/{name}.{ext}");
        if vfs.resolve(&f).is_some() {
            c.copy(vfs, &f)?;
        }
    }
    let area = c2_core::load::area(vfs, name, TimeOfDay::Day)?;
    let water = c2_core::game::has_water(&area);
    let profile = c.profile;
    // Terrain textures in one atlas, square, power-of-two.
    let n = area.rsc.textures.len().max(1);
    let mut t = profile.terrain_tile;
    while (1024 / t) * (1024 / t) < n && t > 8 {
        t /= 2;
    }
    let mut side = t;
    while (side / t) * (side / t) < n {
        side *= 2;
    }
    let cols = side / t;
    let mut atlas = vec![0u8; side * side * 4];
    for (k, tex) in area.rsc.textures.iter().enumerate() {
        let px = downscale(&image_to_rgba8(tex, false), 128, 128, t, t);
        let (ox, oy) = ((k % cols) * t, (k / cols) * t);
        for y in 0..t {
            let d = ((oy + y) * side + ox) * 4;
            atlas[d..d + t * 4].copy_from_slice(&px[y * t * 4..(y + 1) * t * 4]);
        }
    }
    c.opaque(&format!("C2RS/{name}/TERRAIN.TX"), &atlas, side, side);
    // The overview map (GenerateMapImage) and the cloud planes.
    let map = image_to_rgba8(&c2_core::game::Hunt::map_image(&area), false);
    c.opaque(&format!("C2RS/{name}/MAP.TX"), &map, 256, 256);
    let sky_side = (profile.model_tex * 2).min(256);
    for (i, sky) in area.rsc.skies.iter().enumerate() {
        let px = downscale(&image_to_rgba8(sky, false), 256, 256, sky_side, sky_side);
        c.add(
            format!("C2RS/{name}/SKY{i}.TX"),
            write_texture(&tile(&px, sky_side, sky_side, TexFormat::Rgb565)),
        );
    }
    // One sky is loaded per hunt.
    c.count("textures", sky_side * sky_side * 2);
    for (k, o) in area.rsc.objects.iter().enumerate() {
        let p = PreparedModel::from_mesh(&o.model.mesh);
        c.model_texture(format!("C2RS/{name}/OBJ{k}.TX"), &p.texture_rgba);
        // Vertex buffer: 24 bytes per face corner.
        c.count("vertex buffers", p.faces.len() * 3 * 24);
        // Its far sprite (`LoadBMPModel`; none for ofNOBMP), at the model
        // texture's sharpness: 128x128 of the 256 is half its side.
        if o.info.flags & c2_formats::rsc::object_flags::NO_BMP == 0 {
            let sp =
                PreparedModel::from_mesh(&c2_core::model::sprite_mesh(&o.model.mesh, &o.sprite));
            let s = c2_formats::rsc::SPRITE_SIZE;
            let crop: Vec<u8> = sp
                .texture_rgba
                .chunks(256 * 4)
                .take(s)
                .flat_map(|row| row[..s * 4].iter().copied())
                .collect();
            let side = (profile.model_tex / 2).clamp(16, s);
            let px = downscale(&crop, s, s, side, side);
            c.picture(&format!("C2RS/{name}/SPR{k}.TX"), &px, side, side);
        }
    }
    // The RSC without what is now in the .TX files or only the PC uses:
    // terrain and object textures, sounds (kept as empty sounds).
    let mut rsc = area.rsc;
    rsc.textures = Vec::new();
    for o in &mut rsc.objects {
        o.model.mesh.texture = Vec::new();
    }
    // Sounds are a third or more of an area's linear memory, so they are
    // fitted to the profile's share (`area_sounds`).
    let randoms: Vec<Vec<u8>> = rsc.random_sounds.iter_mut().map(std::mem::take).collect();
    let loops: Vec<Vec<u8>> = rsc
        .ambients
        .iter_mut()
        .map(|a| std::mem::take(&mut a.pcm))
        .collect();
    let (randoms, loops) =
        area_sounds::fit(randoms, loops, SAMPLE_RATE, profile.area_sound_kb * 1024);
    // A sound an area uses for several slots goes in once: the others
    // are `.SAME` files naming it, and the 3DS shares its memory.
    let slots: Vec<(String, &[u8])> = randoms
        .iter()
        .enumerate()
        .map(|(k, pcm)| (format!("R{k}"), pcm.as_slice()))
        .chain(
            loops
                .iter()
                .enumerate()
                .map(|(k, pcm)| (format!("A{k}"), pcm.as_slice())),
        )
        .collect();
    let same = area_sounds::same_as(&slots.iter().map(|s| s.1).collect::<Vec<_>>());
    for ((slot, pcm), same) in slots.iter().zip(same) {
        match same {
            Some(first) if c.sound_on => c.add(
                format!("C2RS/SND/{name}/{slot}.SAME"),
                slots[first].0.clone().into_bytes(),
            ),
            Some(_) => {}
            None => c.sound(&format!("{name}/{slot}"), pcm, SAMPLE_RATE, 1, 16),
        }
    }
    c.add(
        format!("HUNTDAT/AREAS/{name}.RSC"),
        c2_formats::rsc::write(&rsc),
    );
    c.add(
        format!("C2RS/{name}/INFO.TXT"),
        format!("terrain_tile = {t}\natlas_cols = {cols}\nterrain_count = {n}\n").into_bytes(),
    );
    Ok(water)
}

/// The pack's rules, read the way the 3DS reads them.
struct Rules {
    /// Modder's Edition `_RES.TXT` (resolved per hunt on the 3DS).
    dialect: bool,
    /// Characters and weapons for a neutral hunt (area 1, day, every slot
    /// picked); in the dialect the 3DS resolves each hunt itself.
    res: c2_formats::res_txt::ResData,
    /// Every model a character can use, by `model_key`: (file, loaded
    /// for every hunt). The others load only when picked.
    models: BTreeMap<String, (String, bool)>,
    /// The dialect's `_RES.TXT` as written (each area's ambients).
    raw: Option<c2_formats::res_txt::ResTxt>,
    /// The menu: `_MENU.TXT` if there is one, else `_RES.TXT`.
    menu: c2_formats::menu_txt::MenuData,
    /// The model of each menu slot's animal (slot 0 = `DINO1.TGA`), for
    /// menu pictures that are an empty frame.
    slot_files: BTreeMap<usize, String>,
}

/// A dialect character with a menu slot (`callNo`): a hunt target. Without
/// one, AI under 10 (the hunter, small ambient animals, flyers) is loaded
/// for every hunt; the rest (add-ons that roam, brachiosaurs, fish) only
/// when picked. `c2-3ds` (`hunt::Role`) decides the same way.
fn has_slot(b: &c2_formats::res_txt::Block) -> bool {
    b.get(&["callNo"])
        .is_some_and(|v| c2_formats::res_txt::c_atoi(v) >= 0)
}

/// The models of the hunter and ambient animals a hunt on `area` loads
/// (`hunt::Role` on the 3DS): a dialect ambient whose tables spawn it only
/// on other maps (a combined game's) isn't, at any time of day.
fn ambients_on(
    raw: &c2_formats::res_txt::ResTxt,
    area: &str,
) -> std::collections::BTreeSet<String> {
    let blocks = raw.section("characters").map_or(&[][..], |s| &s.blocks);
    let mut out = std::collections::BTreeSet::new();
    for time in 0..3 {
        let h = c2_formats::mee::Hunt {
            area: c2_formats::mee::area_of(area),
            time,
            picked: c2_formats::bits::Bits::ALL,
        };
        let m = c2_core::mee::read(raw, &h);
        for (i, c) in m.tables.characters.iter().enumerate() {
            let info = DinoInfo::from_def(&m.res.characters[i]);
            let elsewhere = blocks.get(i).is_some_and(c2_formats::mee::has_spawns) && !c.spawns();
            if (0..10).contains(&info.ai) && !has_slot(&c.block) && !elsewhere {
                out.insert(c2_formats::cooked::model_key(&info.file));
            }
        }
    }
    out
}

/// The `file` of every block under `b`, quotes removed.
fn files_in(b: &c2_formats::res_txt::Block, out: &mut Vec<String>) {
    for e in &b.entries {
        if e.key.eq_ignore_ascii_case("file") {
            let v = e.value.trim().trim_matches('\'').trim().to_string();
            if !v.is_empty() {
                out.push(v);
            }
        }
    }
    for s in &b.subs {
        files_in(&s.block, out);
    }
}

fn rules(vfs: &Vfs) -> Result<Rules> {
    use c2_formats::res_txt::ResTxt;
    let text = String::from_utf8_lossy(&vfs.read("HUNTDAT/_RES.TXT")?).into_owned();
    let raw = ResTxt::parse(&text)?;
    let dialect = c2_formats::mee::is_dialect(&raw);
    let (res, slots) = if dialect {
        let h = c2_formats::mee::Hunt {
            area: Some(1),
            time: 1,
            picked: c2_formats::bits::Bits::ALL,
        };
        let m = c2_core::mee::read(&raw, &h);
        let raw_chars = raw.section("characters").map_or(&[][..], |s| &s.blocks);
        let slots: Vec<Option<usize>> = m
            .tables
            .characters
            .iter()
            .enumerate()
            .map(|(i, c)| c2_formats::mee::menu_slot(raw_chars.get(i), &c.block))
            .collect();
        (m.res, slots)
    } else {
        (c2_core::load::res(vfs)?, Vec::new())
    };
    let mut models = BTreeMap::new();
    let mut slot_files = BTreeMap::new();
    for (i, def) in res.characters.iter().enumerate() {
        let info = DinoInfo::from_def(def);
        let key = c2_formats::cooked::model_key(&info.file);
        let slot = if dialect {
            slots.get(i).copied().flatten()
        } else {
            // The original's slot is the AI - 10.
            usize::try_from(info.ai - 10).ok()
        };
        if let Some(k) = slot {
            slot_files.entry(k).or_insert_with(|| info.file.clone());
        }
        let always = if dialect {
            slot.is_none() && (0..10).contains(&info.ai)
        } else {
            info.ai < 10
        };
        let e = models.entry(key).or_insert((info.file.clone(), always));
        e.1 &= always;
    }
    if dialect {
        // Models only an area or time override uses.
        let mut all = Vec::new();
        for b in raw.section("characters").map_or(&[][..], |s| &s.blocks) {
            files_in(b, &mut all);
        }
        for f in all {
            models
                .entry(c2_formats::cooked::model_key(&f))
                .or_insert((f, false));
        }
    }
    let menu_src = match vfs.read("HUNTDAT/_MENU.TXT") {
        Ok(d) => ResTxt::parse(&String::from_utf8_lossy(&d))?,
        Err(_) => raw.clone(),
    };
    let menu = c2_formats::menu_txt::MenuData::from_res(&menu_src);
    Ok(Rules {
        dialect,
        res,
        models,
        raw: dialect.then_some(raw),
        menu,
        slot_files,
    })
}

/// Areas whose `.c2map` says it snows (Ice Age's beside C2's).
fn snowy<'a>(vfs: &Vfs, areas: &'a [String]) -> Vec<&'a str> {
    areas
        .iter()
        .filter(|n| {
            vfs.read(&format!("HUNTDAT/AREAS/{n}.c2map"))
                .ok()
                .and_then(|d| c2_formats::menu_txt::parse_c2map(&String::from_utf8_lossy(&d)))
                .is_some_and(|a| a.snow)
        })
        .map(String::as_str)
        .collect()
}

/// Where each roaming add-on spawns (per area its tables), so the menus
/// needn't resolve the rules for every area when they open (seconds on an
/// Old 3DS for a combined game's many): the areas by character.
fn roam_areas<'a>(
    raw: &c2_formats::res_txt::ResTxt,
    areas: &'a [String],
) -> BTreeMap<usize, Vec<&'a str>> {
    let mut by_char: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for name in areas.iter().filter(|a| !a.eq_ignore_ascii_case("TROPHY")) {
        let h = c2_formats::mee::Hunt {
            area: c2_formats::mee::area_of(name),
            time: 1,
            picked: c2_formats::bits::Bits::ALL,
        };
        let t = c2_formats::mee::Tables::read(raw, &h);
        let raw_chars = raw.section("characters").map_or(&[][..], |s| &s.blocks);
        for (i, ch) in t.characters.iter().enumerate() {
            // `menuSlot = -2`: never offered, spawning by its own rules.
            let roams = c2_formats::mee::menu_identity(raw_chars.get(i), &ch.block)
                == c2_formats::mee::MenuIdentity::Roaming
                && c2_core::mee::is_roaming_ai(&t, i, &ch.block);
            if roams && (!ch.spawn.is_empty() || !ch.packs.is_empty()) {
                by_char.entry(i).or_default().push(name);
            }
        }
    }
    by_char
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()),
        )
        .init();
    let a = parse_args()?;
    if let Some(p) = &a.plan {
        return plan_report::report(p);
    }
    if let Some(p) = &a.check {
        return check::check(p, a.bench.as_deref());
    }
    let game = a.game.clone().context(USAGE)?;
    let out = a.out.clone().context(USAGE)?;
    let wiiu_target = a.target.as_deref() == Some("wiiu");
    let profile = match a.target.as_deref().unwrap_or("n3ds") {
        "n3ds" | "wiiu" => &N3DS,
        "o3ds" => &O3DS,
        t => bail!("unknown target {t:?} (n3ds, o3ds or wiiu)"),
    };
    let (vfs, identity) = merged(&a, &game)?;
    let addons = has_addons(&a, &game);
    let rules = rules(&vfs)?;
    let res = &rules.res;
    let mut c = Cooker {
        profile,
        entries: Vec::new(),
        linear: BTreeMap::new(),
        scope: "hunt".into(),
        sound_rate: profile.sound_rate,
        sound_on: !a.no_sound,
        heap: BTreeMap::new(),
        corners: BTreeMap::new(),
    };
    let infos: Vec<DinoInfo> = res.characters.iter().map(DinoInfo::from_def).collect();
    let winfos: Vec<WeaponInfo> = res.weapons.iter().map(WeaponInfo::from_def).collect();

    // Areas: AREA1.. as present (or as asked), then the trophy room.
    let wanted: Option<Vec<u32>> = a
        .areas
        .as_deref()
        .map(|l| l.split(',').filter_map(|v| v.trim().parse().ok()).collect());
    let mut areas: Vec<String> = (1..=99)
        .filter(|n| wanted.as_ref().is_none_or(|w| w.contains(n)))
        .map(|n| format!("AREA{n}"))
        .filter(|n| vfs.resolve(&format!("HUNTDAT/AREAS/{n}.MAP")).is_some())
        .collect();
    if areas.is_empty() {
        bail!("no areas found (HUNTDAT/AREAS/AREAn.MAP)");
    }
    if wanted.is_none() && vfs.resolve("HUNTDAT/AREAS/TROPHY.MAP").is_some() {
        areas.push("TROPHY".into());
    }
    if wiiu_target {
        let info = wiiu::Info {
            identity,
            name: a.title.as_deref().unwrap_or("Carnivores 2"),
            areas: &areas,
            snow: snowy(&vfs, &areas),
            roams: rules
                .raw
                .as_ref()
                .map(|raw| roam_areas(raw, &areas))
                .unwrap_or_default(),
        };
        return wiiu::install(&vfs, &info, &out);
    }

    // Everything a hunt can use, whatever is picked.
    c.copy(&vfs, "HUNTDAT/_RES.TXT")?;
    if vfs.resolve("HUNTDAT/_MENU.TXT").is_some() {
        c.copy(&vfs, "HUNTDAT/_MENU.TXT")?;
    }
    for p in [
        c2_formats::predation::PATH,
        c2_formats::flee::PATH,
        c2_formats::rules::PATH,
        c2_formats::dhc::PATH,
        c2_formats::world::PATH,
        c2_formats::species_reg::PATH,
    ] {
        if vfs.resolve(p).is_some() {
            c.copy(&vfs, p)?;
        }
    }
    for (file, tx) in [("SHIP2A.CAR", "SHIP"), ("WCIRCLE2.CAR", "RING")] {
        let path = format!("HUNTDAT/{file}");
        if vfs.resolve(&path).is_some() {
            let rgba = c.car(&vfs, &path, &format!("{tx}_"))?;
            c.model_texture(format!("C2RS/{tx}.TX"), &rgba);
        }
    }
    // Binoculars, sun and moon (`Hunt2.cpp`: MOON.3DF at night).
    for (file, tx) in [("BINOCUL", "BINOC"), ("SUN2", "SUN"), ("MOON", "MOON")] {
        let path = format!("HUNTDAT/{file}.3DF");
        if let Ok(d) = vfs.read(&path) {
            let m = c2_formats::three_df::parse(&d).with_context(|| format!("parsing {path}"))?;
            c.add(format!("C2RS/{tx}.3DF"), d);
            c.model_texture(
                format!("C2RS/{tx}.TX"),
                &PreparedModel::from_mesh(&m.mesh).texture_rgba,
            );
        }
    }
    // The phone's scope mask (`--phone-pictures scope`): its left half on a
    // 256x256 canvas. One-bit alpha: the faint cross-hairs (alpha ~70)
    // and the ring's soft edge kept by a low cut, in black.
    if let Some((w, h, px)) = vfs
        .read(c2_mods::mobile::SCOPE)
        .ok()
        .as_deref()
        .and_then(c2_mods::mobile::parse_scope)
    {
        let mut canvas = vec![0u8; 256 * 256 * 4];
        for y in 0..h.min(256) {
            for x in 0..w.min(256) {
                let a = px[(y * w + x) * 4 + 3];
                let d = (y * 256 + x) * 4;
                canvas[d + 3] = if a >= 32 { 255 } else { 0 };
            }
        }
        c.scope = "hunt".into();
        c.picture("C2RS/SCOPE.TX", &canvas, 256, 256);
    }
    // Character models by file (`model_key`): texture `C2RS/M/{key}.TX`,
    // sounds `C2RS/SND/M/{key}/{k}.PCM`.
    let mut cooked_models = Vec::new();
    for (key, (file, always)) in &rules.models {
        let path = format!("HUNTDAT/{file}");
        if vfs.resolve(&path).is_none() {
            continue;
        }
        c.scope = format!("m:{key}");
        let rgba = c.car(&vfs, &path, &format!("M/{key}/"))?;
        c.model_texture(format!("C2RS/M/{key}.TX"), &rgba);
        cooked_models.push((key.clone(), *always));
        // A picture of every model, from its own skin: the menu's for
        // roaming add-ons, and the low-memory trophy room's stands.
        c.scope = "menu".into();
        c.portrait(&vfs, &path, &format!("C2RS/MENU/R/{key}.TX"));
        c.scope = format!("m:{key}");
    }
    // The Field Guide's pictures (D56), `C2RS/MENU/S/<key>.TX`: a model's
    // supplied picture, else the menu picture drawn for it (a registry
    // skin's `menu`); the guide falls back to the drawn one (`R`). A skin
    // the registry lists but no character uses gets its drawn one here.
    c.scope = "menu".into();
    let skins: Vec<c2_formats::species_reg::Skin> = c2_core::load::species_registry(&vfs)
        .and_then(Result::ok)
        .map(|r| r.skin_sets.into_iter().flat_map(|s| s.skins).collect())
        .unwrap_or_default();
    let mut pictured: Vec<(String, String, Option<usize>)> = rules
        .models
        .iter()
        .map(|(key, (file, _))| (key.clone(), file.clone(), None))
        .collect();
    for k in &skins {
        let key = c2_formats::cooked::model_key(&k.file);
        match pictured.iter_mut().find(|(x, _, _)| *x == key) {
            Some(p) => p.2 = p.2.or(k.menu),
            None => {
                if vfs.resolve(&format!("HUNTDAT/{}", k.file)).is_some() {
                    c.portrait(
                        &vfs,
                        &format!("HUNTDAT/{}", k.file),
                        &format!("C2RS/MENU/R/{key}.TX"),
                    );
                }
                pictured.push((key, k.file.clone(), k.menu));
            }
        }
    }
    for (key, file, menu) in pictured {
        let name = format!("C2RS/MENU/S/{key}.TX");
        let blank = |n: usize| {
            vfs.read(&format!("HUNTDAT/MENU/PICS/DINO{}.TGA", n + 1))
                .ok()
                .and_then(|d| c2_formats::tga::parse_console(&d).ok())
                .is_none_or(|t| c2_formats::portrait::blank_picture(&t.pixels, t.width, t.height))
        };
        for path in c2_core::dhc::book::picture_files(&file, menu.filter(|&n| !blank(n))) {
            if c.picture_at(&vfs, &path, &name, 128) {
                break;
            }
        }
    }
    // Calls by menu slot n (call id n + 9; in the original the slot is the
    // AI - 10): MENU/PICS/CALLn.TGA, SOUNDFX/CALLS/CALLn_*.WAV.
    for n in 1..=rules.menu.huntables.len().max(1) {
        let id = n + 9;
        // Its own scope: the 3DS loads a call only for a picked target
        // (`call{id}` in `Setup::load_kb`), not with the last model.
        c.scope = format!("call{id}");
        for (v, l) in ["A", "B", "C"].iter().enumerate() {
            let f = format!("HUNTDAT/SOUNDFX/CALLS/CALL{n}_{l}.WAV");
            c.wav(&vfs, &f, &format!("K{id}_{v}"));
        }
        let pic = |f: &str| {
            vfs.read(&format!("HUNTDAT/MENU/PICS/{f}"))
                .ok()
                .and_then(|d| c2_formats::tga::parse_console(&d).ok())
        };
        if let Some(p) = pic(&format!("CALL{n}.TGA")) {
            let px = image_to_rgba8(&p.pixels, false);
            let px = fit(&px, p.width, p.height, 64, 52, 64, 64);
            c.picture(&format!("C2RS/CALL{id}.TX"), &px, 64, 64);
        } else if let Some(p) = pic(&format!("DINO{n}.TGA")) {
            // Add-ons often ship calls without an icon: the animal's menu
            // picture (its middle, where the animal is) stands in.
            let px = image_to_rgba8(&p.pixels, false);
            let (w, h) = (p.width, p.height);
            let side = h.min(w);
            let x0 = (w - side) / 2;
            let mut sq = Vec::with_capacity(side * side * 4);
            for y in 0..side {
                let i = (y * w + x0) * 4;
                sq.extend_from_slice(px.get(i..i + side * 4).unwrap_or_default());
            }
            if sq.len() == side * side * 4 {
                let px = fit(&sq, side, side, 64, 64, 64, 64);
                c.picture(&format!("C2RS/CALL{id}.TX"), &px, 64, 64);
            }
        }
    }
    let weapons = pack_weapons::cook(&mut c, &vfs, &winfos, rules.raw.as_ref(), &areas)?;
    // SOUNDFX: underwater, steps, screams, every call.
    c.wav(&vfs, "HUNTDAT/SOUNDFX/A_UNDERW.WAV", "U");
    for n in 1..=3 {
        let steps = "HUNTDAT/SOUNDFX/STEPS";
        c.wav(
            &vfs,
            &format!("{steps}/HWALK{n}.WAV"),
            &format!("F{}", n - 1),
        );
        c.wav(
            &vfs,
            &format!("{steps}/FOOTW{n}.WAV"),
            &format!("FW{}", n - 1),
        );
    }
    for n in 1..=4 {
        let f = format!("HUNTDAT/SOUNDFX/HUM_DIE{n}.WAV");
        c.wav(&vfs, &f, &format!("H{}", n - 1));
    }
    c.picture("C2RS/FONT.TX", &font(), 128, 64);
    // Framebuffers, depth buffer, command buffer; terrain chunks around the
    // hunter, those with their middle within the view and a chunk (6
    // corners per cell, 24 bytes each; past `detail`, a quarter of the cells
    // and their skirts, 3/8 of the corners in all).
    c.count("screens", 3 << 20);
    let disc = |r: u32| (std::f64::consts::PI * f64::from(r + 16).powi(2)) as usize;
    let (near, all) = (disc(profile.detail), disc(profile.view.max(profile.detail)));
    c.count("vertex buffers", (near + (all - near) * 3 / 8) * 6 * 24);

    // The menu: pictures of areas, animals, weapons, accessories, and the
    // descriptions (MENU/TXT).
    c.scope = "menu".into();
    for n in 1..=areas.iter().filter(|a| a.starts_with("AREA")).count() {
        c.menu_picture(
            &vfs,
            &format!("AREA{n}.TGA"),
            &format!("C2RS/MENU/AREA{n}.TX"),
            256,
        );
    }
    for n in 1..=rules.menu.huntables.len() {
        let name = format!("C2RS/MENU/DINO{n}.TX");
        // An empty frame (Triassic's 10th animal): drawn from the model.
        let blank = vfs
            .read(&format!("HUNTDAT/MENU/PICS/DINO{n}.TGA"))
            .ok()
            .and_then(|d| c2_formats::tga::parse_console(&d).ok())
            .is_some_and(|t| c2_formats::portrait::blank_picture(&t.pixels, t.width, t.height));
        match rules.slot_files.get(&(n - 1)) {
            Some(file) if blank => c.portrait(&vfs, &format!("HUNTDAT/{file}"), &name),
            _ => c.menu_picture(&vfs, &format!("DINO{n}.TGA"), &name, 128),
        }
    }
    for n in 1..=winfos.len() {
        c.menu_picture(
            &vfs,
            &format!("WEAPON{n}.TGA"),
            &format!("C2RS/MENU/WEAPON{n}.TX"),
            128,
        );
    }
    for n in 1..=4 {
        c.menu_picture(
            &vfs,
            &format!("EQUIP{n}.TGA"),
            &format!("C2RS/MENU/EQUIP{n}.TX"),
            128,
        );
    }
    // The title screen: the main menu's art (MENUM.TGA, 800x600), its
    // 800x480 middle at 400x240 on a 512x256 canvas.
    // The menu style's (`--menu-art`), else the game's.
    let style_title = a.menu_art.as_ref().and_then(|d| {
        let mut v = Vfs::new();
        v.push("menu style", Box::new(c2_vfs::DirBackend::new(d).ok()?));
        let hd = v.files().find_map(|(_, r)| {
            let l = r.path.to_ascii_lowercase();
            l.ends_with("menu/menum.tga").then(|| r.path.clone())
        })?;
        v.read(&hd).ok()
    });
    if let Some(p) = style_title
        .or_else(|| vfs.read("HUNTDAT/MENU/MENUM.TGA").ok())
        .and_then(|d| c2_formats::tga::parse_console(&d).ok())
    {
        let px = image_to_rgba8(&p.pixels, false);
        let (y0, h) = (p.height.saturating_sub(480) / 2, p.height.min(480));
        let band = &px[(y0 * p.width * 4).min(px.len())..((y0 + h) * p.width * 4).min(px.len())];
        let fitted = fit(band, p.width, h, 400, 240, 512, 256);
        c.opaque("C2RS/MENU/TITLE.TX", &fitted, 512, 256);
    }
    let txt: Vec<String> = vfs
        .files()
        .filter(|(_, r)| r.path.to_ascii_uppercase().starts_with("HUNTDAT/MENU/TXT/"))
        .map(|(_, r)| r.path.clone())
        .collect();
    for path in txt {
        c.copy(&vfs, &path)?;
    }

    // Areas with water: where the 3DS plans aquatic animals.
    let mut wet = Vec::new();
    for name in &areas {
        if cook_area(&mut c, &vfs, name)? && !name.eq_ignore_ascii_case("TROPHY") {
            wet.push(name.clone());
        }
    }
    // Memory. For each area, the base: the area, the hunter and the
    // ambient animals (measured loading peak; linear memory). Then each
    // pick's share, which the 3DS menu adds up for the real picks; here the
    // three costliest huntable animals and weapons are shown (the menu
    // takes three of each).
    const PICKS: usize = 3;
    let mib = |kb: usize| kb as f32 / 1024.0;
    let sum = |s: &str| c.linear.get(s).map_or(0, |m| m.values().sum::<usize>());
    let heap_of = |s: &str| c.heap.get(s).copied().unwrap_or(0);
    let model_cost = |k: &str| sum(&format!("m:{k}"));
    let always: Vec<String> = cooked_models
        .iter()
        .filter(|m| m.1)
        .map(|m| m.0.clone())
        .collect();
    let mut hunted: Vec<String> = cooked_models
        .iter()
        .filter(|m| !m.1)
        .map(|m| m.0.clone())
        .collect();
    hunted.sort_by_key(|k| std::cmp::Reverse(model_cost(k) + heap_of(&format!("m:{k}"))));
    hunted.truncate(PICKS);
    // A weapon at its costliest model (some hunts use another one).
    let gun = |i: usize, of: &dyn Fn(&str) -> usize| {
        weapons.scopes[i].iter().map(|s| of(s)).max().unwrap_or(0)
    };
    let mut guns: Vec<usize> = (0..winfos.len()).collect();
    guns.sort_by_key(|&i| std::cmp::Reverse(gun(i, &sum)));
    guns.truncate(PICKS);
    if std::env::var_os("C2COOK_DEBUG").is_some() {
        for (k, h) in &cooked_models {
            let kinds = c.linear.get(&format!("m:{k}"));
            eprintln!(
                "  {k:<28} always {h:<5} heap {:>6} KiB  linear {:?}",
                heap_of(&format!("m:{k}")),
                kinds
            );
        }
        for (s, k) in &c.linear {
            if !s.starts_with("m:") {
                eprintln!("  {s:<28} linear {k:?}");
            }
        }
    }
    let picks_linear: usize = hunted.iter().map(|k| model_cost(k)).sum::<usize>()
        + guns.iter().map(|&i| gun(i, &sum)).sum::<usize>();
    let picks_heap: usize = hunted
        .iter()
        .map(|k| heap_of(&format!("m:{k}")))
        .sum::<usize>()
        + guns.iter().map(|&i| gun(i, &heap_of)).sum::<usize>();
    println!(
        "{} pack{}: {} ({} animals, {} models, {} weapons)",
        profile.name,
        if rules.dialect {
            " (Modder's Edition)"
        } else {
            ""
        },
        areas.join(", "),
        infos.len(),
        cooked_models.len(),
        winfos.len()
    );
    if weapons.alternates > 0 {
        println!(
            "  {} other weapon models for the maps, times or picks that use them",
            weapons.alternates
        );
    }
    println!(
        "  3DS memory: base (area, hunter, ambient animals) + the 3 costliest animals and weapons"
    );
    // Areas whose base (area, hunter, every ambient animal there) is over.
    let mut over_areas: Vec<String> = Vec::new();
    let mut worst = false;
    let mut base_heap = BTreeMap::new();
    // The same without the ambient animals, and which models those are:
    // with them the 3DS budgets the ambient animals itself (`budget.rs`).
    let mut bare_heap = BTreeMap::new();
    let mut ambients_by_area = BTreeMap::new();
    let hunters: Vec<String> = infos
        .iter()
        .filter(|d| d.ai == 0)
        .map(|d| c2_formats::cooked::model_key(&d.file))
        .collect();
    for name in &areas {
        let here: Vec<String> = match &rules.raw {
            // The trophy room loads the hunter and what is on display.
            _ if name.eq_ignore_ascii_case("TROPHY") => rules
                .res
                .characters
                .iter()
                .map(DinoInfo::from_def)
                .filter(|d| d.ai == 0)
                .map(|d| c2_formats::cooked::model_key(&d.file))
                .filter(|k| always.contains(k))
                .collect(),
            Some(raw) => {
                let on = ambients_on(raw, name);
                always.iter().filter(|k| on.contains(*k)).cloned().collect()
            }
            None => always.clone(),
        };
        let ambient: usize = here.iter().map(|k| model_cost(k)).sum();
        let base = load_peak(&c.entries, name, rules.dialect, &here, &[])? / 1024;
        let lin = sum("hunt") + sum(name) + ambient;
        base_heap.insert(name.clone(), base);
        let (bare, ambient_models): (Vec<String>, Vec<String>) =
            here.iter().cloned().partition(|k| hunters.contains(k));
        let bare_kb = if ambient_models.is_empty() {
            base
        } else {
            load_peak(&c.entries, name, rules.dialect, &bare, &[])? / 1024
        };
        bare_heap.insert(name.clone(), bare_kb);
        ambients_by_area.insert(name.clone(), ambient_models);
        println!(
            "    {name:<8} heap {:>5.1} + {:>4.1} MiB, linear {:>5.1} + {:>4.1} MiB",
            mib(base),
            mib(picks_heap),
            mib(lin),
            mib(picks_linear)
        );
        if base > profile.heap_kb || lin > profile.linear_kb {
            over_areas.push(name.clone());
        }
        worst |= base + picks_heap > profile.heap_kb || lin + picks_linear > profile.linear_kb;
    }
    println!(
        "    budget: heap {:.0} MiB, linear {:.0} MiB; menu pictures {:.1} MiB (menu only)",
        mib(profile.heap_kb),
        mib(profile.linear_kb),
        mib(sum("menu"))
    );
    if worst && over_areas.is_empty() {
        println!(
            "  The costliest picks don't fit together; the 3DS menu says when picks are too much."
        );
    }
    // The console checks each hunt as picked (the ambient animals it places,
    // the picks) and refuses one that doesn't fit ("Too much for this
    // console"): a pack with some areas over plays the rest (JPHL Special
    // Edition on Old 3DS, owner's hardware). Only a pack where no area fits
    // is refused.
    if !over_areas.is_empty() {
        if over_areas.len() == areas.len() && !a.force {
            bail!(
                "over the {} budget in every area; use --target o3ds for smaller textures, or --force",
                profile.name
            );
        }
        println!(
            "  Over the budget with every ambient animal: {}. The 3DS menu refuses a hunt there that \
             doesn't fit (\"Too much for this console\"); fewer ambient animals or picks may fit.",
            over_areas.join(", ")
        );
    }
    // What each piece costs, for the 3DS menu to check a hunt fits:
    // linear memory (`cost.`) and main memory (`heap.`), KiB.
    let mut info = format!(
        "pack = 5\ntarget = {}\ndialect = {}\nareas = {}\nview = {}\ndetail = {}\n\
         object_view = {}\nsound_rate = {}\nsound = {}\nlinear_kb = {}\nheap_kb = {}\n",
        profile.name,
        u8::from(rules.dialect),
        areas.join(","),
        profile.view,
        profile.detail,
        profile.object_view,
        profile.sound_rate,
        u8::from(c.sound_on),
        profile.linear_kb,
        profile.heap_kb,
    );
    info += &pack_budget::lines(&pack_budget::Figures {
        linear: c
            .linear
            .iter()
            .filter(|(scope, _)| *scope != "menu")
            .map(|(scope, kinds)| (scope.clone(), kinds.values().sum()))
            .collect(),
        heap: c.heap.clone(),
        area_heap: base_heap,
        area_heap_bare: bare_heap,
        ambients: ambients_by_area,
        corners: c.corners.clone(),
        water: wet,
    });
    info += &weapons.info;
    info += &identity.info_lines();
    info += &format!("addons = {}\n", u8::from(addons));
    let snowy = snowy(&vfs, &areas);
    if !snowy.is_empty() {
        info += &format!("snow = {}\n", snowy.join(","));
    }
    // Where each roaming add-on spawns (per area its tables), so the 3DS
    // menu needn't resolve the rules for every area when it opens (seconds
    // on an Old 3DS for a combined game's many).
    if let Some(raw) = &rules.raw {
        info += "roam_map = 1\n";
        for (i, list) in roam_areas(raw, &areas) {
            info += &format!("roam.{i} = {}\n", list.join(","));
        }
    }
    // Missions the memory plan cannot hold stay off the 3DS (warned, never
    // an error: the build goes on without them).
    if let Some(i) = c
        .entries
        .iter()
        .position(|(p, _)| p.eq_ignore_ascii_case(c2_formats::world::PATH))
    {
        let world = c2_formats::world::World::parse(&c.entries[i].1);
        let plan_rules = crate::rules::Rules::load(&vfs)?;
        let skips = mission_skip::skipped(&pack_info::PackInfo::parse(&info), &plan_rules, &world);
        if !skips.is_empty() {
            eprint!("{}", mission_skip::warning(&skips));
            c.entries[i].1 = mission_skip::filtered(&world, &skips)
                .to_text()
                .into_bytes();
        }
        if let Some(f) = &a.skip_list {
            std::fs::write(f, mission_skip::list_text(&skips))
                .with_context(|| format!("writing {}", f.display()))?;
        }
    }
    if a.skip_list_only && a.skip_list.is_some() {
        return Ok(());
    }
    c.entries.push(("C2RS/INFO.TXT".into(), info.into_bytes()));
    let bytes = write_pack_sharing(&c.entries, pack_weapons::shares_data);
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&out, &bytes).with_context(|| format!("writing {}", out.display()))?;
    println!(
        "wrote {} ({:.1} MiB, {} files) — copy it to sdmc:/3ds/c2rs/",
        out.display(),
        bytes.len() as f32 / (1024.0 * 1024.0),
        c.entries.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The console cook's registry carries the same base identity the PC
    /// game reads at hunt load: the same fixture and expectation as the
    /// PC's `species_play` test, read by `Registry::set_bases`.
    #[test]
    #[allow(clippy::expect_used)]
    fn the_cooked_registry_carries_the_written_games_base_identity() {
        let mut m = MemBackend::new();
        m.insert(
            c2_mods::species::packed::PATH,
            include_bytes!("../../../pc-ver/crates/c2-pc/src/species_play/fixture_species.toml")
                .to_vec(),
        );
        m.insert(
            "HUNTDAT/_RES.TXT",
            include_bytes!("../../../pc-ver/crates/c2-pc/src/species_play/fixture_res.txt")
                .to_vec(),
        );
        let mut vfs = Vfs::new();
        vfs.push("game", Box::new(m));
        let Some(cooked) = species_registry(&vfs).expect("cooks") else {
            panic!("an active build cooks a registry");
        };
        let mut out = Vfs::new();
        out.push("cooked", Box::new(cooked));
        let text = String::from_utf8(
            out.read(c2_formats::species_reg::PATH)
                .expect("_SPECIES.TXT"),
        )
        .expect("utf8");
        let reg = c2_formats::species_reg::Registry::parse(&text).expect("parses");
        let bases: Vec<(usize, String, Option<i32>)> = reg
            .characters
            .iter()
            .map(|c| {
                let Some(b) = c.base.clone() else {
                    panic!("character {} has a base", c.index);
                };
                (c.index, b.name, b.ai)
            })
            .collect();
        assert_eq!(
            bases,
            [
                (1, "Stegosaurus (F)".to_string(), Some(10)),
                (2, "Stegosaurus (M)".to_string(), Some(10)),
                (3, "Troodon".to_string(), Some(13)),
                (4, "Utahraptor (F)".to_string(), Some(13)),
            ]
        );
        // Without the game's `_RES.TXT` the older form is written: no base.
        let mut bare = MemBackend::new();
        bare.insert(
            c2_mods::species::packed::PATH,
            include_bytes!("../../../pc-ver/crates/c2-pc/src/species_play/fixture_species.toml")
                .to_vec(),
        );
        let mut vfs = Vfs::new();
        vfs.push("game", Box::new(bare));
        let mut out = Vfs::new();
        let Some(cooked) = species_registry(&vfs).expect("cooks") else {
            panic!("an active build cooks a registry");
        };
        out.push("cooked", Box::new(cooked));
        let text = String::from_utf8(
            out.read(c2_formats::species_reg::PATH)
                .expect("_SPECIES.TXT"),
        )
        .expect("utf8");
        assert!(c2_formats::species_reg::Registry::parse(&text)
            .expect("parses")
            .characters
            .iter()
            .all(|c| c.base.is_none()));
    }

    /// `_GUIDE.TXT` reaches the cooked registry's `char` lines; one that
    /// can't be read leaves the registry as without it.
    #[test]
    #[allow(clippy::expect_used)]
    fn the_cooked_registry_carries_the_games_guide_classes() {
        use c2_formats::guide_class::GuideClass;
        let mut p = c2_mods::species::packed::Packed::parse(include_str!(
            "../../../pc-ver/crates/c2-pc/src/species_play/fixture_species.toml"
        ))
        .expect("fixture");
        let sp = p
            .sources
            .iter_mut()
            .flat_map(|s| &mut s.species)
            .find(|sp| sp.animal.as_deref() == Some("Utahraptor (F)"))
            .expect("roamer");
        sp.wild = Some(c2_mods::species::Wild::Ambient);
        let classes = [(sp.id.0.clone(), GuideClass::Aquatic)];
        let cook = |guide: Option<String>| {
            let mut m = MemBackend::new();
            let toml = p.to_toml().expect("toml");
            m.insert(c2_mods::species::packed::PATH, toml.into_bytes());
            if let Some(g) = guide {
                m.insert(c2_formats::guide_class::PATH, g.into_bytes());
            }
            let mut vfs = Vfs::new();
            vfs.push("game", Box::new(m));
            let mut out = Vfs::new();
            let layer = species_registry(&vfs).expect("cooks").expect("active");
            out.push("cooked", Box::new(layer));
            let text = out.read(c2_formats::species_reg::PATH).expect("cooked");
            String::from_utf8(text).expect("utf8")
        };
        let plain = cook(None);
        assert!(!plain.contains("guide="));
        let classed = cook(Some(c2_formats::guide_class::to_text(&classes)));
        let reg = c2_formats::species_reg::Registry::parse(&classed).expect("parses");
        let got: Vec<(usize, GuideClass)> = reg
            .characters
            .iter()
            .filter_map(|c| Some((c.index, c.guide?)))
            .collect();
        assert_eq!(got, [(4, GuideClass::Aquatic)]);
        assert_eq!(cook(Some("nonsense".into())), plain);
    }

    #[test]
    fn offering_survival_keeps_the_instance_rules() {
        let mut m = MemBackend::new();
        m.insert(c2_formats::rules::PATH, b"times day\nhide Rex\n".to_vec());
        let mut vfs = Vfs::new();
        vfs.push("game", Box::new(m));
        assert!(!c2_core::load::rules(&vfs).survival, "off by default");
        vfs.push("survival", Box::new(offer_survival(&vfs)));
        let r = c2_core::load::rules(&vfs);
        assert!(r.survival);
        assert_eq!(r.times, 0b010);
        assert_eq!(r.hidden, ["Rex"]);
        // A game without a rules file gets one with the line alone.
        let mut bare = Vfs::new();
        bare.push("game", Box::new(MemBackend::new()));
        bare.push("survival", Box::new(offer_survival(&bare)));
        assert!(c2_core::load::rules(&bare).survival);
    }

    #[test]
    fn a_sound_past_the_converted_ceiling_is_left_out() {
        // At 1 Hz every sample becomes 22050: 4000 bytes would become 88 MB.
        assert!(to_mono16(&[0; 4000], 1, 1, 16, 22050).is_empty());
        // 100 samples of a low but usual rate still convert.
        assert_eq!(to_mono16(&[0; 200], 8000, 1, 16, 22050).len(), 275 * 2);
    }

    /// A whole run-length TGA of one colour: under 400 KB for 4097 x 4096.
    fn rle_tga(w: u16, h: u16) -> Vec<u8> {
        let mut d = vec![0, 0, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        d.extend_from_slice(&w.to_le_bytes());
        d.extend_from_slice(&h.to_le_bytes());
        d.extend_from_slice(&[16, 0x20]);
        for _ in 0..(usize::from(w) * usize::from(h)).div_ceil(128) {
            d.extend_from_slice(&[0xff, 0x1f, 0x7c]);
        }
        d
    }

    #[test]
    fn a_picture_past_the_consoles_ceiling_is_not_cooked() {
        assert!(square_middle(&rle_tga(4097, 4096)).is_none());
        assert!(square_middle(&rle_tga(64, 4)).is_some());
    }

    #[test]
    fn downscale_keeps_cutouts() {
        // 2x2 -> 1x1: three opaque red texels, one transparent.
        let px = [255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 0, 0, 0, 0];
        assert_eq!(downscale(&px, 2, 2, 1, 1), vec![255, 0, 0, 255]);
        let clear = [0, 0, 0, 0, 0, 0, 0, 0, 9, 9, 9, 255, 0, 0, 0, 0];
        assert_eq!(downscale(&clear, 2, 2, 1, 1)[3], 0);
    }

    /// Model texture goldens (docs/TEST-INVENTORY.md): a 256x256 model
    /// texture cooks to the same bytes at each profile's size, so HDTEX-2
    /// (any input size) leaves existing packs byte-identical.
    #[test]
    fn model_textures_cook_unchanged_from_256() {
        assert_eq!((N3DS.model_tex, O3DS.model_tex), (128, 64));
        let fnv = |b: &[u8]| {
            b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| {
                (h ^ u64::from(x)).wrapping_mul(0x0100_0000_01b3)
            })
        };
        let mut seed = 0x5eed_c00cu32;
        let texels: Vec<u16> = (0..256 * 256)
            .map(|i| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                if i % 19 == 0 {
                    0
                } else {
                    seed as u16 & 0x7fff
                }
            })
            .collect();
        let rgba = c2_core::color::image_to_rgba8(&texels, true);
        let got: Vec<String> = [N3DS.model_tex, O3DS.model_tex]
            .iter()
            .map(|&side| format!("{:016x}", fnv(&downscale(&rgba, 256, 256, side, side))))
            .collect();
        assert_eq!(
            got,
            ["3d07b33df08a778c", "ebe94851662133ac"],
            "cooked model textures changed"
        );
    }

    #[test]
    fn script_mod_instances_are_refused() -> Result<()> {
        let root = std::env::temp_dir().join(format!("c2-cook-script-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let plain = root.join("plain");
        let direct = root.join("direct");
        let nested = root.join("nested");
        std::fs::create_dir_all(&plain)?;
        std::fs::create_dir_all(&direct)?;
        std::fs::create_dir_all(nested.join("scripts/my-mod"))?;
        std::fs::write(direct.join("main.lua"), "-- lua")?;
        std::fs::write(nested.join("scripts/my-mod/mod.json"), "{}")?;

        assert!(refuse_script_mods(&plain).is_ok());
        assert!(refuse_script_mods(&direct).is_err());
        assert!(refuse_script_mods(&nested).is_err());

        let args = Args {
            mods: vec![direct],
            ..Args::default()
        };
        let Err(err) = merged_game(&args, &plain) else {
            panic!("must refuse --mod with main.lua");
        };
        assert!(err.to_string().contains("script mods"), "{err}");

        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn script_mod_zips_are_refused() -> Result<()> {
        use std::io::Write;
        let root = std::env::temp_dir().join(format!("c2-cook-script-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        let make = |name: &str, entries: &[&str]| -> Result<PathBuf> {
            let p = root.join(name);
            let mut w = zip::ZipWriter::new(std::fs::File::create(&p)?);
            for e in entries {
                w.start_file(*e, zip::write::SimpleFileOptions::default())?;
                w.write_all(b"x")?;
            }
            w.finish()?;
            Ok(p)
        };
        let bad = make("bad.zip", &["HUNTDAT/_RES.TXT", "scripts/x.lua"])?;
        let clean = make("clean.zip", &["HUNTDAT/_RES.TXT"])?;
        assert!(refuse_script_mods(&bad).is_err());
        assert!(refuse_script_mods(&clean).is_ok());
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn recipe_script_mods_and_overlays_are_refused() -> Result<()> {
        let root = std::env::temp_dir().join(format!("c2-cook-script-rcp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let clean = root.join("clean/HUNTDAT");
        let scripted = root.join("scripted");
        std::fs::create_dir_all(&clean)?;
        std::fs::create_dir_all(&scripted)?;
        std::fs::write(scripted.join("main.lua"), "-- lua")?;
        let located = |dir: &Path| c2_mods::recipe::Located {
            id: "m".into(),
            root: Some(dir.to_path_buf()),
            ..Default::default()
        };
        let base = vec![root.join("clean")];
        // A mod found under `--mods`, and a recipe overlay among the bases.
        assert!(refuse_recipe_script_mods(&base, &[located(&root.join("clean"))]).is_ok());
        let Err(err) = refuse_recipe_script_mods(&base, &[located(&scripted)]) else {
            panic!("a script mod found for the recipe must be refused");
        };
        assert!(err.to_string().contains("script mods"), "{err}");
        let with_overlay = vec![root.join("clean"), scripted];
        assert!(refuse_recipe_script_mods(&with_overlay, &[]).is_err());
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
