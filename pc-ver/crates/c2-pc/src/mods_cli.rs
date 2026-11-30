//! `c2-pc mod ...`: detecting and combining add-on mods (`c2-mods`).

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use c2_mods::{build, load_mod, materialize, vanilla};

/// The base game folder (`--base`, or `play`'s game folder) and the
/// `--overlay` folders copied over it.
pub fn bases(base: Option<&str>, overlays: &[&str]) -> Result<Vec<PathBuf>> {
    let base = base.context("--base GAME_DIR is required")?;
    Ok(std::iter::once(base)
        .chain(overlays.iter().copied())
        .map(PathBuf::from)
        .collect())
}

/// Whether `game` is Carnivores: Ice Age (played through a combined game
/// folder: its rules rewritten in the dialect, `c2_mods::ice_age`).
pub fn is_ice_age(game: &Path) -> bool {
    c2_mods::ice_age::is_ice_age_dir(game)
}

/// The base + `mods`, combined in memory.
pub fn combine(bases: &[PathBuf], mods: &[PathBuf]) -> Result<c2_mods::Pack> {
    let v = vanilla(bases)?;
    let sources = mods
        .iter()
        .map(|m| load_mod(&v, m).with_context(|| format!("reading mod {}", m.display())))
        .collect::<Result<Vec<_>>>()?;
    Ok(build(bases, sources)?)
}

/// Puts a balance file's prices and scores over `pack` (a layer of
/// rewritten `_RES.TXT` / `_MENU.TXT` / `.c2map` files).
fn balance(pack: &mut c2_mods::Pack, file: Option<&Path>) -> Result<()> {
    let Some(file) = file else { return Ok(()) };
    let b = c2_mods::balance::Balance::load(file)?;
    let layer = c2_mods::balance::apply(&pack.vfs, &b)
        .with_context(|| format!("applying {}", file.display()))?;
    pack.vfs.push("balance", Box::new(layer));
    pack.notes
        .push(format!("balance file {} applied", file.display()));
    Ok(())
}

/// `c2-pc balance`: the combined game's prices and scores as a balance
/// file (every value), for the launcher's editor.
pub fn print_balance(bases: &[PathBuf], mods: &[PathBuf]) -> Result<()> {
    let pack = combine(bases, mods)?;
    print!("{}", c2_mods::balance::read(&pack.vfs)?.to_toml());
    Ok(())
}

/// Builds the base + `mods` (and a balance file) into `out` and prints a
/// summary.
pub fn build_pack(
    bases: &[PathBuf],
    mods: &[PathBuf],
    balance_file: Option<&Path>,
    out: &Path,
) -> Result<()> {
    let mut pack = combine(bases, mods)?;
    balance(&mut pack, balance_file)?;
    materialize(&pack, out).with_context(|| format!("writing {}", out.display()))?;
    let conflicts = pack.file_conflicts().len() + pack.merged.conflicts.len();
    tracing::info!(
        "built {} ({} mods, {} conflicts) — see {}",
        out.display(),
        pack.mods.len(),
        conflicts,
        out.join(c2_mods::pack::REPORT_FILE).display()
    );
    Ok(())
}

/// Standalone games combined beside the base (README M16) into `out`, then
/// add-ons and a balance file over that.
pub fn build_combined(
    bases: &[PathBuf],
    standalones: &[PathBuf],
    mods: &[PathBuf],
    balance_file: Option<&Path>,
    ambients: c2_mods::standalone::Ambients,
    skip: Vec<c2_mods::standalone::Skip>,
    out: &Path,
) -> Result<()> {
    use c2_mods::standalone::{add_ons, build, Options};
    let o = Options {
        ambients,
        skip,
        unlisted: Vec::new(),
    };
    let games = if mods.is_empty() && balance_file.is_none() {
        out.to_path_buf()
    } else {
        PathBuf::from(format!("{}.games", out.display()))
    };
    let built = build(bases, standalones, &games, &o)?;
    print!("{}", built.report);
    if games != out {
        let mut pack = add_ons(&games, mods, &built, &o)?;
        balance(&mut pack, balance_file)?;
        materialize(&pack, out).with_context(|| format!("writing {}", out.display()))?;
    }
    // A base built from a mobile APK stays marked as one (the Android app
    // goes by it), with its Survive waves (the 3DS cook takes them).
    for name in [
        c2_mods::mobile_base::SOURCE_APK,
        c2_mods::mobile::MOBILE_SURVIVAL,
    ] {
        if let Some(src) = bases.first().map(|b| b.join(name)).filter(|p| p.is_file()) {
            std::fs::copy(&src, out.join(name)).with_context(|| format!("copying {name}"))?;
        }
    }
    Ok(())
}

/// Where `play --standalone` keeps its combined game (named after the
/// standalones; add-ons, if any, after them).
pub fn combined_dir(standalones: &[PathBuf], mods: &[PathBuf]) -> PathBuf {
    let p = pack_dir(standalones, mods);
    let name = p
        .file_name()
        .map_or_else(|| "base".into(), |n| n.to_string_lossy().into_owned());
    p.with_file_name(format!("combined-{name}"))
}

/// Where `play --mod` keeps its combined games (named after the overlays
/// and mods).
pub fn pack_dir(overlays: &[PathBuf], mods: &[PathBuf]) -> PathBuf {
    let names: Vec<String> = overlays
        .iter()
        .chain(mods)
        .map(|m| {
            c2_mods::manifest::slug(
                &m.file_name()
                    .map_or_else(|| "mod".into(), |n| n.to_string_lossy().into_owned()),
            )
        })
        .collect();
    let mut name = if names.is_empty() {
        "base".to_string()
    } else {
        names.join("+")
    };
    // File names stop at 255 bytes: a long list keeps its start and a hash
    // of the whole (the full list is in its MERGE_REPORT.md).
    if name.len() > 120 {
        let hash = c2_mods::recipe::sha256(name.as_bytes());
        let hash = hash.trim_start_matches("sha256:");
        let start: String = name.chars().take(80).collect();
        name = format!(
            "{start}+{}-mods-{}",
            names.len(),
            &hash[..12.min(hash.len())]
        );
    }
    crate::save::data_dir().join("packs").join(name)
}

/// `c2-pc mod detect|build ...`.
pub fn run(args: &[String], bases: Vec<PathBuf>, out: Option<&str>, write: bool) -> Result<()> {
    let Some((sub, rest)) = args.split_first() else {
        bail!("usage: c2-pc mod detect|build ...");
    };
    match sub.as_str() {
        "detect" => {
            let v = vanilla(&bases)?;
            for m in rest {
                let dir = PathBuf::from(m);
                let src = load_mod(&v, &dir)?;
                let text = src.manifest.to_toml();
                eprintln!(
                    "{}: {} files changed, {} identical to vanilla, {} _RES.TXT changes{}",
                    dir.display(),
                    src.files.len(),
                    src.identical,
                    src.res_changes.len(),
                    if src.inferred { "" } else { " (from mod.toml)" }
                );
                if write {
                    let p = dir.join("mod.toml");
                    if p.exists() {
                        bail!("{} exists; not overwriting it", p.display());
                    }
                    std::fs::write(&p, &text)?;
                    eprintln!("wrote {}", p.display());
                } else {
                    println!("{text}");
                }
            }
            Ok(())
        }
        "build" => {
            let out = PathBuf::from(out.context("--out DIR is required")?);
            let mods: Vec<PathBuf> = rest
                .iter()
                .flat_map(|m| c2_mods::expand_addons(Path::new(m)))
                .collect();
            build_pack(&bases, &mods, None, &out)
        }
        _ => bail!("unknown mod command {sub:?}"),
    }
}

/// Verifies a recipe; returns the located mods, printing a report.
/// `accept_base`: the player chose to use a game whose files differ from
/// the recipe's base (another version of it); a missing or broken hash
/// list and a game not built from the recipe's APK are never accepted.
/// `accept_overlays`: the ids of the pinned overlays the player chose to
/// use although they differ ([`c2_mods::recipe::OverlayCheck`]).
fn verify(
    recipe_path: &Path,
    r: &c2_mods::recipe::Recipe,
    bases: &[PathBuf],
    mods_dirs: &[PathBuf],
    accept_base: bool,
    accept_overlays: &[String],
) -> Result<Verified> {
    use c2_mods::recipe::{check_game, locate, read_base, unreadable_base};
    use c2_mods::recipe::{GameCheck, OverlayCheck};
    // Every folder given must hold game data, but the hash list describes
    // the base game: it is checked without the overlays, which change
    // listed files (the Modder's Edition).
    c2_mods::pack::vanilla_files(bases)?;
    let game = bases.first().context("which game?")?;
    println!(
        "recipe {} — {} {}",
        r.recipe.id, r.recipe.name, r.recipe.version
    );
    let name = &r.recipe.base;
    let base_problem = match read_base(recipe_path, r) {
        Err(e) => {
            println!("  base '{name}': {e}");
            Some(unreadable_base(&r.recipe.id, &e))
        }
        Ok(None) => None,
        Ok(Some(b)) => {
            let found = check_game(&b, game)?;
            match &found {
                GameCheck::Apk => println!("  base '{name}': ok (built from that APK)"),
                GameCheck::Matches(n) => println!("  base '{name}': ok ({n} files)"),
                GameCheck::WrongApk => println!(
                    "  base '{name}': not built from that APK (c2-pc mobile-base APK --out DIR; another version differs)"
                ),
                GameCheck::Differs {
                    missing,
                    mismatched,
                } => {
                    println!(
                        "  base '{name}': {} missing, {} different (a different game version or edited files)",
                        missing.len(),
                        mismatched.len()
                    );
                    for p in missing.iter().chain(mismatched).take(10) {
                        println!("    {p}");
                    }
                    if accept_base {
                        println!("    used anyway (--accept-base)");
                    }
                }
            }
            found.refusal(&r.recipe.id, name, accept_base)
        }
    };
    let found = locate(r, mods_dirs);
    let overlays = c2_mods::recipe::locate_games(&r.overlays, mods_dirs);
    let games = c2_mods::recipe::locate_games(&r.standalones, mods_dirs);
    let kinds = overlays
        .iter()
        .map(|l| ("overlay", l))
        .chain(games.iter().map(|l| ("standalone", l)))
        .chain(found.iter().map(|l| ("mod", l)));
    for (kind, l) in kinds {
        let status = if l.complete() {
            "ok"
        } else {
            "NEEDS ATTENTION"
        };
        let at = l
            .root
            .as_ref()
            .map_or_else(|| "not found".to_string(), |p| p.display().to_string());
        println!("  {kind} {}: {status} ({at})", l.id);
        for p in &l.missing {
            println!("    missing {p}");
        }
        for (p, _, _) in &l.mismatched {
            println!("    different {p}");
        }
        if !l.complete() && !l.url.is_empty() {
            println!("    get it from {}", l.url);
        }
        if kind == "overlay"
            && accept_overlays.contains(&l.id)
            && matches!(l.overlay_check(), OverlayCheck::Differs(_))
        {
            println!("    used anyway (--accept-overlay {})", l.id);
        }
    }
    Ok(Verified {
        mods: found,
        overlays,
        games,
        base_problem,
        accepted_overlays: accept_overlays.to_vec(),
    })
}

/// What [`verify`] found: the recipe's mods, overlays and standalones.
pub struct Verified {
    pub mods: Vec<c2_mods::recipe::Located>,
    pub overlays: Vec<c2_mods::recipe::Located>,
    pub games: Vec<c2_mods::recipe::Located>,
    /// Why the game can't be used as the recipe's base, if it can't.
    pub base_problem: Option<String>,
    /// The ids of the pinned overlays used although they differ.
    pub accepted_overlays: Vec<String>,
}

impl Verified {
    /// Every add-on and standalone as pinned (overlays:
    /// [`Self::overlay_roots`]).
    fn complete(&self) -> bool {
        self.mods.iter().chain(&self.games).all(|l| l.complete())
    }

    /// The folders of the pinned overlays, or why one can't be used.
    pub fn overlay_roots(&self) -> Result<Vec<PathBuf>> {
        c2_mods::recipe::overlay_roots(&self.overlays, &self.accepted_overlays)
            .map_err(anyhow::Error::msg)
    }

    /// The game folders of `list`, or an error naming one to download.
    fn roots(list: &[c2_mods::recipe::Located]) -> Result<Vec<PathBuf>> {
        list.iter()
            .map(|l| match (&l.root, l.complete()) {
                (Some(r), true) => Ok(r.clone()),
                _ => bail!(
                    "'{}' is missing or doesn't match (get it from {})",
                    l.id,
                    if l.url.is_empty() { "?" } else { &l.url }
                ),
            })
            .collect()
    }
}

/// The species registry gate of a recipe build (docs/SPECIES-VARIANTS.md
/// §5, D31, D40): off, shadow or active (the default), per instance
/// (`[settings.species] registry`) or per build (`--species-registry`,
/// `--species-registry-active`, `--no-species-registry`).
pub use c2_mods::species::settings::RegistryMode as SpeciesMode;

/// The gate the command line sets, if it sets one: `--no-species-registry`
/// beats `--species-registry-active`, which beats `--species-registry`.
pub fn species_mode(shadow: bool, active: bool, off: bool) -> Option<SpeciesMode> {
    match (shadow, active, off) {
        (_, _, true) => Some(SpeciesMode::Off),
        (_, true, false) => Some(SpeciesMode::Active),
        (true, false, false) => Some(SpeciesMode::Shadow),
        (false, false, false) => None,
    }
}

/// Verifies and builds a recipe into `out`. `classic`: Play Vanilla's
/// build, without the recipe's enhanced rules ([`c2_mods::classic`]).
/// `species`: the command line's registry gate, which wins when given;
/// otherwise the recipe's own (`[settings.species] registry`, active by
/// default) applies ([`SpeciesMode`]; [`crate::species_cli`]).
#[allow(clippy::too_many_arguments)]
pub fn build_recipe(
    recipe_path: &Path,
    bases: &[PathBuf],
    mods_dirs: &[PathBuf],
    balance_file: Option<&Path>,
    out: &Path,
    accept_base: bool,
    accept_overlays: &[String],
    classic: bool,
    species: Option<SpeciesMode>,
) -> Result<()> {
    let (r, warnings) = c2_mods::recipe::Recipe::load_checked(recipe_path)?;
    for w in warnings {
        tracing::warn!("{}: {w}", recipe_path.display());
    }
    let r = if classic {
        let left_out = c2_mods::classic::advanced_summary(&r);
        if !left_out.is_empty() {
            let names: Vec<String> = left_out.iter().map(|a| a.key()).collect();
            tracing::info!("Play Vanilla: leaving out {}", names.join(", "));
        }
        c2_mods::classic::classic_recipe(&r)
    } else {
        r
    };
    let species = species.unwrap_or(r.settings.species.registry);
    // Custom rarity that does not total 100 refuses the build (R13).
    let mut wrong = c2_mods::species::rarity::check(&r.settings.species.rarity);
    wrong.extend(c2_mods::species::links::check(&r.settings.species.link));
    if !wrong.is_empty() {
        bail!("{}: {}", recipe_path.display(), wrong.join("; "));
    }
    let s = &r.settings.species;
    if species != SpeciesMode::Active && !(s.rarity.is_empty() && s.link.is_empty()) {
        tracing::warn!(
            "{}: custom rarity and cross-mod links need the species registry active; not applied",
            recipe_path.display()
        );
    }
    // Shadow builds report this from the registry's own notes.
    if species == SpeciesMode::Off && !s.class.is_empty() {
        tracing::warn!(
            "{}: Field Guide classes ([[settings.species.class]]) need the species registry \
             active; not applied",
            recipe_path.display()
        );
    }
    let found = verify(
        recipe_path,
        &r,
        bases,
        mods_dirs,
        accept_base,
        accept_overlays,
    )?;
    if let Some(e) = &found.base_problem {
        bail!("{e}");
    }

    let before = if species != SpeciesMode::Off {
        crate::species_cli::previous(out)
    } else {
        None
    };
    let games_dir = PathBuf::from(format!("{}.games", out.display()));
    let p = prepare_build(
        recipe_path,
        r,
        &found,
        bases,
        balance_file,
        &games_dir,
        species,
        before.as_ref(),
    )?;
    let Prepared {
        r,
        pack,
        registries,
        addons,
        merged,
        lost,
        generated,
        changed,
        overridden,
        ..
    } = p;
    materialize(&pack, out).with_context(|| format!("writing {}", out.display()))?;
    // An earlier build's Field Guide classes, or a source's, never stay: the
    // registry below writes this build's.
    c2_mods::species::guide_class::write(&out.join("HUNTDAT"), &[])
        .with_context(|| format!("removing {}", c2_mods::species::guide_class::PATH))?;
    if species != SpeciesMode::Off {
        match crate::species_cli::write_packed(
            out,
            &registries,
            &addons,
            &merged,
            &r.settings.species,
            &crate::species_cli::BuildFacts {
                active: species == SpeciesMode::Active,
                lost: &lost,
                generated: &generated,
                changed: &changed,
                overridden: &overridden,
            },
        ) {
            Ok(notes) => {
                for n in notes.iter().take(20) {
                    tracing::info!("species registry: {n}");
                }
            }
            Err(e) => tracing::warn!("species registry not written: {e:#}"),
        }
    }
    tracing::info!(
        "built {} — see {}",
        out.display(),
        out.join(c2_mods::pack::REPORT_FILE).display()
    );
    Ok(())
}

/// What a recipe build has made before it writes the game: the pack (its
/// files, the registry's layers included) and the species registry's
/// sources and decisions. A build writes it out ([`build_recipe`]); the
/// launcher's preview reads the registry from it without writing a game
/// ([`crate::preview_cli`]).
pub struct Prepared {
    pub r: c2_mods::recipe::Recipe,
    pub pack: c2_mods::Pack,
    pub registries: Vec<c2_mods::species::Registry>,
    pub addons: Vec<c2_mods::species::addon::AddonSource>,
    pub merged: c2_formats::res_txt::ResTxt,
    pub lost: Vec<(String, Vec<c2_mods::species::rebind::Lost>)>,
    pub generated: Vec<c2_mods::species::skins::Generated>,
    pub changed: Vec<(String, c2_formats::mee::MenuIdentity)>,
    /// `(variant ID, declared slot)` for identity answers that pick an
    /// animal otherwise than its source declares.
    pub overridden: Vec<(String, usize)>,
    /// Registry sources that could not be read: without them the registry
    /// is incomplete.
    pub unread: Vec<String>,
    /// Huntables whose menu identity the registry could not decide (kept
    /// as the game has it).
    pub unresolved: Vec<String>,
}

/// Everything [`build_recipe`] does before writing the game, from the
/// recipe `r` (Play Vanilla's already applied), what `verify` found, the
/// gate `species`, and the previous build's registry (`before`, for lost
/// IDs). Standalones are combined into `games_dir`.
#[allow(clippy::too_many_arguments)]
pub fn prepare_build(
    recipe_path: &Path,
    r: c2_mods::recipe::Recipe,
    found: &Verified,
    bases: &[PathBuf],
    balance_file: Option<&Path>,
    games_dir: &Path,
    species: SpeciesMode,
    before: Option<&c2_mods::species::packed::Packed>,
) -> Result<Prepared> {
    let mut unread = Vec::new();
    let mut unresolved = Vec::new();
    // The recipe's own overlays, when it lists them, over the given game.
    let bases: Vec<PathBuf> = if r.overlays.is_empty() {
        bases.to_vec()
    } else {
        std::iter::once(bases.first().context("which game?")?.clone())
            .chain(found.overlay_roots()?)
            .collect()
    };
    let bases = &bases[..];
    // The species registry, read from each source's own files, and the
    // previous build's, read before it is replaced (warnings only, never
    // fatal).
    let mut registries = if species != SpeciesMode::Off {
        let games: Vec<(String, PathBuf)> = r
            .standalones
            .iter()
            .map(|m| m.id.clone())
            .zip(Verified::roots(&found.games)?)
            .collect();
        let (regs, problems) = species_registries(bases, &games);
        unread.extend(problems);
        regs
    } else {
        Vec::new()
    };
    // The base and each combined standalone's parts in the built game (for
    // map groups naming a `game`); empty when no standalones are combined.
    let mut residents = Vec::new();
    let mut pack = if r.standalones.is_empty() {
        let v = vanilla(bases)?;
        let (sources, opts) = c2_mods::recipe::prepare(recipe_path, &r, &found.mods, &v)?;
        c2_mods::build_with(bases, sources, &opts)?
    } else {
        // Standalones combined beside the base; the add-ons over that.
        use c2_mods::standalone::{add_on_sources, build, Ambients, Options};
        let ids: Vec<String> = r.standalones.iter().map(|m| m.id.clone()).collect();
        let o = Options {
            ambients: match r.combine.as_ref().map(|c| c.ambients.as_str()) {
                Some("random") => Ambients::Random,
                _ => Ambients::Tied,
            },
            skip: r.standalones.iter().map(|m| m.skip.clone()).collect(),
            // Variants sharing another animal's menu entry leave the menu
            // as their game is combined.
            unlisted: c2_mods::variants::unlisted(&r.variants, &ids),
        };
        let games = Verified::roots(&found.games)?;
        let games_dir = games_dir.to_path_buf();
        let built = build(bases, &games, &games_dir, &o)?;
        print!("{}", built.report);
        // Where the combine put each standalone's characters, for the
        // registry's mapping onto the written game.
        for (id, placed) in ids.iter().zip(&built.games) {
            if let Some(reg) = registries.iter_mut().find(|r| r.source == *id) {
                reg.combined = Some(placed.indices.clone());
            }
        }
        // The base's own, from the same combiner.
        if let Some(reg) = registries
            .iter_mut()
            .find(|r| r.source == c2_mods::variants::BASE)
        {
            reg.combined = Some(built.base.indices.clone());
        }
        let v = vanilla(std::slice::from_ref(&games_dir))?;
        let (sources, mut opts) = c2_mods::recipe::prepare(recipe_path, &r, &found.mods, &v)?;
        opts.residents = built.residents(&ids);
        residents.clone_from(&opts.residents);
        add_on_sources(&games_dir, sources, &built, &o, &opts)?
    };
    // The base game's own parts left out (they come first in the combined
    // game, so the numbers hold with standalones and add-ons after them).
    if c2_mods::standalone::leave_out::push(&mut pack.vfs, &r.recipe.skip)? {
        tracing::info!("left out of the base game: {}", r.recipe.skip.to_arg());
    }
    let mut layout = c2_vfs::MemBackend::new();
    layout.insert(
        "HUNTDAT/_MOBILE_CARDS.TXT",
        if r.settings.mobile_card_layout {
            b"1".to_vec()
        } else {
            b"0".to_vec()
        },
    );
    pack.vfs.push("mobile menu layout", Box::new(layout));
    balance(&mut pack, balance_file)?;
    if let Some(p) = &r.settings.predation {
        if p.push(&mut pack.vfs) {
            pack.notes.push("predation settings applied".into());
        }
    }
    if let Some(f) = &r.settings.flee {
        if f.push(&mut pack.vfs) {
            pack.notes.push("flee limits applied".into());
        }
    }
    if let Some(b) = &r.settings.behavior {
        if b.push(&mut pack.vfs) {
            pack.notes.push("behavior settings applied".into());
        }
    }
    if let Some(d) = &r.settings.dhc {
        if d.push(&mut pack.vfs, &residents)? {
            pack.notes.push("DHC terminal rules applied".into());
        }
    }
    if let Some(w) = &r.settings.world {
        if w.push(&mut pack.vfs)? {
            pack.notes.push("world zones applied".into());
        }
    }
    c2_mods::weapon_rules::push(&mut pack.vfs, &r.settings.weapon_restrictions)?;
    if c2_mods::hands::push(&mut pack.vfs, &r.settings.hands)? {
        pack.notes.push("weapon hand rules applied".into());
    }
    if r.settings.push_rules(&mut pack.vfs)? {
        pack.notes.push("instance rules applied".into());
    }
    // What looks wrong in the recipe's settings (warnings only).
    let names = c2_mods::validate::Names::read(&pack.vfs).ok();
    let platform = c2_mods::validate::Platform::Pc;
    for w in c2_mods::validate::validate(&r, names.as_ref(), platform) {
        tracing::warn!("{}: {w}", recipe_path.display());
    }
    // Models and kill animations the finished game names but lacks (advisory:
    // the engine skips what it cannot load, nothing is substituted).
    for f in c2_mods::resource_check::check_vfs(&pack.vfs).unwrap_or_default() {
        match f.severity {
            c2_mods::resource_check::Severity::Required
            | c2_mods::resource_check::Severity::Conditional => tracing::warn!("{f}"),
            _ => tracing::info!("{f}"),
        }
    }
    // Add-ons, read from the build itself (their provenance is in the merge,
    // not in the written `_RES.TXT`).
    let (addons, merged) = if species != SpeciesMode::Off {
        let others: Vec<&str> = registries.iter().map(|r| r.source.as_str()).collect();
        let addons = crate::species_cli::addon_sources(&pack, &others, &mut unread);
        (addons, pack.merged.res.clone())
    } else {
        (Vec::new(), Default::default())
    };
    // Variant IDs the previous build had and this one lacks (D21).
    let lost = {
        let all: Vec<&c2_mods::species::Registry> = registries
            .iter()
            .chain(addons.iter().map(|a| &a.registry))
            .collect();
        crate::species_cli::lost_ids(before, &all, &r.settings.species)
    };
    crate::species_cli::print_rebinds(&lost);
    let mut generated = Vec::new();
    let mut changed = Vec::new();
    let mut overridden = Vec::new();
    if species == SpeciesMode::Active {
        let menu = names
            .as_ref()
            .map(|n| n.animals.clone())
            .unwrap_or_default();
        let ids = crate::species_cli::apply_identity(
            &mut pack,
            &registries,
            &addons,
            &merged,
            &menu,
            &r.settings.rules.hidden,
            &r.settings.species,
        )
        .context("species registry: resolving menu identities")?;
        for line in ids.report().lines() {
            tracing::info!("species registry: {line}");
        }
        unresolved = ids
            .entries
            .iter()
            .filter(|e| {
                matches!(
                    e.identity,
                    c2_mods::species::identity::Identity::Unresolved(_)
                )
            })
            .map(|e| e.name.clone())
            .collect();
        changed = ids
            .entries
            .iter()
            .filter(|e| e.write.is_some() && !e.by_user)
            .filter_map(|e| Some((e.variant.as_ref()?.0.clone(), e.today?)))
            .collect();
        overridden = ids.overrides();
        crate::species_cli::apply_scores(
            &mut pack,
            &registries,
            &addons,
            &merged,
            &r.settings.species.score,
        )
        .context("species registry: species scores")?;
        generated = crate::species_cli::apply_skins(
            &mut pack,
            &registries,
            &addons,
            &merged,
            &r.settings.species,
        )
        .context("species registry: skin entries")?;
        // Cross-mod links' members leave the hunt menu (P9), and so do menu
        // species the recipe leaves out entirely (D53).
        let mut hide = crate::species_cli::link_hidden(
            &pack,
            &registries,
            &addons,
            &merged,
            &r.settings.species.link,
            &menu,
        )
        .context("species registry: cross-mod links")?;
        if !hide.is_empty() {
            tracing::info!(
                "species registry: linked, off the hunt menu: {}",
                hide.join(", ")
            );
        }
        let unused = crate::species_cli::unused_hidden(
            &pack,
            &registries,
            &addons,
            &merged,
            &r.settings.species,
            &menu,
        )
        .context("species registry: skins left out")?;
        if !unused.is_empty() {
            tracing::info!(
                "species registry: left out, off the hunt menu: {}",
                unused.join(", ")
            );
        }
        for n in unused {
            if !hide.contains(&n) {
                hide.push(n);
            }
        }
        if !hide.is_empty() {
            let mut s = r.settings.clone();
            s.rules.hidden.extend(hide);
            s.push_rules(&mut pack.vfs)?;
        }
    } else if !r.settings.species.score.is_empty() {
        tracing::warn!(
            "{}: species scores ([[settings.species.score]]) need the species registry active; \
             not applied",
            recipe_path.display()
        );
    }
    // Named in the build report, so a build without them, an older c2-pc's
    // too, replaces this build's folder and its `_GUIDE.TXT` with it.
    if species == SpeciesMode::Active && !r.settings.species.class.is_empty() {
        pack.notes
            .push("Field Guide classes set by the recipe".into());
    }
    // The Field Guide pictures modders supply for their models (D56).
    let pictures = c2_mods::skin_pictures::layer(&pack.vfs);
    for n in &pictures.skipped {
        tracing::warn!("skin picture left out: {n}");
    }
    if pictures.copied > 0 {
        tracing::info!("{} skin pictures for the Field Guide", pictures.copied);
        pack.vfs
            .push("field guide: skin pictures", Box::new(pictures.layer));
    }
    Ok(Prepared {
        r,
        pack,
        registries,
        addons,
        merged,
        lost,
        generated,
        changed,
        overridden,
        unread,
        unresolved,
    })
}

/// Each source's species registry, and a line for each source that can't
/// be read (left out, with a warning).
fn species_registries(
    bases: &[PathBuf],
    games: &[(String, PathBuf)],
) -> (Vec<c2_mods::species::Registry>, Vec<String>) {
    let mut problems = Vec::new();
    let regs = crate::species_cli::recipe_sources(bases, games)
        .iter()
        .filter_map(|s| match crate::species_cli::registry(s) {
            Ok(r) => Some(r),
            Err(e) => {
                tracing::warn!("species registry: source '{}': {e:#}", s.id);
                problems.push(format!("source '{}' could not be read: {e:#}", s.id));
                None
            }
        })
        .collect();
    (regs, problems)
}

/// Where `play --recipe` keeps its combined game; a classic build (Play
/// Vanilla) beside it, so neither replaces the other.
pub fn recipe_pack_dir(recipe_path: &Path, classic: bool) -> PathBuf {
    let id = c2_mods::recipe::Recipe::load(recipe_path)
        .map(|r| r.recipe.id)
        .unwrap_or_default();
    let id = if id.is_empty() {
        "recipe".into()
    } else {
        c2_mods::manifest::slug(&id)
    };
    crate::save::data_dir().join("packs").join(format!(
        "recipe-{id}{}",
        if classic { CLASSIC_SUFFIX } else { "" }
    ))
}

/// A classic pack's folder: the recipe's, with this after it. Slugs hold
/// only `a-z`, `0-9` and `-`, so no recipe's own folder ends in it.
pub const CLASSIC_SUFFIX: &str = ".classic";

pub struct RecipeArgs<'a> {
    pub bases: Vec<PathBuf>,
    /// `--mods DIR` (repeatable): downloads folders, or one mod's folder.
    pub mods: Vec<PathBuf>,
    pub out: Option<&'a str>,
    pub id: Option<&'a str>,
    pub name: Option<&'a str>,
    /// `recipe new --base-id`: the base profile it expects (default
    /// `c2-vanilla`; `ice-age` for Ice Age).
    pub base_id: Option<&'a str>,
    /// `recipe new --standalone DIR`: standalone games to pin.
    pub standalones: Vec<PathBuf>,
    /// `--accept-base`: use a game whose files differ from the recipe's
    /// base (another version of it).
    pub accept_base: bool,
    /// `--accept-overlay ID` (repeatable): use that pinned overlay's folder
    /// although it differs from the recipe.
    pub accept_overlays: Vec<String>,
    /// `recipe build --classic`: Play Vanilla's build (no enhanced rules).
    pub classic: bool,
    /// `recipe build --species-registry[-active]`, `--no-species-registry`.
    pub species: Option<SpeciesMode>,
}

/// `c2-pc recipe verify|build|new|base ...`.
pub fn run_recipe(args: &[String], a: &RecipeArgs<'_>) -> Result<()> {
    let Some((sub, rest)) = args.split_first() else {
        bail!("usage: c2-pc recipe verify|build|new|base ...");
    };
    let bases = &a.bases;
    let first = || rest.first().map(PathBuf::from).context("which recipe?");
    match sub.as_str() {
        "verify" => {
            let p = first()?;
            let r = c2_mods::recipe::Recipe::load(&p)?;
            let dirs = mods_dirs(&r, &a.mods)?;
            let found = verify(&p, &r, bases, &dirs, a.accept_base, &a.accept_overlays)?;
            // A previous build's species IDs this one no longer has.
            let pack_dir = recipe_pack_dir(&p, false);
            if let Some(before) = crate::species_cli::previous(&pack_dir) {
                if let Ok(games) = Verified::roots(&found.games) {
                    let ids = r.standalones.iter().map(|m| m.id.clone());
                    let games: Vec<(String, PathBuf)> = ids.zip(games).collect();
                    let bases: Vec<PathBuf> = if r.overlays.is_empty() {
                        bases.to_vec()
                    } else {
                        bases
                            .iter()
                            .take(1)
                            .cloned()
                            .chain(found.overlay_roots().unwrap_or_default())
                            .collect()
                    };
                    let (regs, _) = species_registries(&bases, &games);
                    let regs: Vec<&c2_mods::species::Registry> = regs.iter().collect();
                    let lost =
                        crate::species_cli::lost_ids(Some(&before), &regs, &r.settings.species);
                    crate::species_cli::print_rebinds(&lost);
                }
            }
            if let Some(e) = &found.base_problem {
                bail!("{e}")
            }
            found.overlay_roots()?;
            if found.complete() {
                println!("everything matches; `recipe build` will work");
                Ok(())
            } else {
                bail!("some mods are missing or different")
            }
        }
        "build" => {
            let p = first()?;
            let r = c2_mods::recipe::Recipe::load(&p)?;
            let out = PathBuf::from(a.out.context("--out DIR is required")?);
            build_recipe(
                &p,
                bases,
                &mods_dirs(&r, &a.mods)?,
                None,
                &out,
                a.accept_base,
                &a.accept_overlays,
                a.classic,
                a.species,
            )
        }
        "new" => {
            let id = a.id.context("--id ID is required")?;
            let v = vanilla(bases)?;
            let sources = rest
                .iter()
                .map(|m| load_mod(&v, Path::new(m)).with_context(|| format!("reading mod {m}")))
                .collect::<Result<Vec<_>>>()?;
            let mut r = c2_mods::recipe::new_recipe(
                id,
                a.name.unwrap_or(id),
                a.base_id.unwrap_or("c2-vanilla"),
                &sources,
            )?;
            // Overlays and standalones, pinned whole (credits and URLs to
            // fill in).
            for o in bases.iter().skip(1) {
                r.overlays.push(c2_mods::recipe::pin_game(o)?);
            }
            for g in &a.standalones {
                r.standalones.push(c2_mods::recipe::pin_game(g)?);
            }
            if !r.standalones.is_empty() {
                r.combine = Some(c2_mods::recipe::Combine {
                    ambients: "tied".into(),
                });
            }
            write_new(a.out, &r.to_toml())
        }
        "base" => {
            if bases.len() > 1 {
                bail!(
                    "a hash list describes the base game alone: leave out --overlay (a recipe pins its overlays in [[overlays]])"
                );
            }
            // The files as they are on disk: a hash list must not record the
            // engine's compatibility layers (`pack::vanilla`), which
            // `check_base` (over `vanilla_files`) would then never match.
            let v = c2_mods::pack::vanilla_files(bases)?;
            let b = c2_mods::recipe::base_profile(
                a.id.unwrap_or("c2-vanilla"),
                a.name
                    .unwrap_or("SHA-256 of every HUNTDAT file of the base game"),
                &v,
            )?;
            write_new(a.out, &toml::to_string_pretty(&b).unwrap_or_default())
        }
        _ => bail!("unknown recipe command {sub:?}"),
    }
}

/// The `--mods` folders, which a recipe listing anything to find needs.
pub fn mods_dirs(r: &c2_mods::recipe::Recipe, mods: &[PathBuf]) -> Result<Vec<PathBuf>> {
    if mods.is_empty() && c2_mods::recipe::entries(r).next().is_some() {
        bail!("--mods DIR is required (repeatable: downloads folders, or a mod's own folder)");
    }
    Ok(mods.to_vec())
}

/// Prints `text`, or writes it to a file that must not exist yet.
fn write_new(out: Option<&str>, text: &str) -> Result<()> {
    match out {
        None => {
            print!("{text}");
            Ok(())
        }
        Some(p) => {
            let p = Path::new(p);
            if p.exists() {
                bail!("{} exists; not overwriting it", p.display());
            }
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d)?;
            }
            std::fs::write(p, text)?;
            eprintln!("wrote {}", p.display());
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game whose one data file differs from the recipe's base `sa`;
    /// `with_list`: whether `bases/sa.toml` exists.
    fn fixture(name: &str, with_list: bool) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("c2rs-cli-{name}-{}", std::process::id()));
        let h = dir.join("game/HUNTDAT");
        std::fs::create_dir_all(&h).expect("game");
        std::fs::write(h.join("X.CAR"), b"zz").expect("file");
        if with_list {
            std::fs::create_dir_all(dir.join("bases")).expect("bases");
            let list = format!(
                "[base]\nid = \"sa\"\n\n[files]\n\"HUNTDAT/X.CAR\" = \"{}\"\n",
                c2_mods::recipe::sha256(b"sa")
            );
            std::fs::write(dir.join("bases/sa.toml"), list).expect("list");
        }
        let recipe = dir.join("sa.toml");
        std::fs::write(&recipe, "[recipe]\nid = \"sa\"\nbase = \"sa\"\n").expect("recipe");
        (dir.clone(), recipe, dir.join("game"))
    }

    fn problem(recipe: &Path, game: &Path, accept: bool) -> Option<String> {
        let r = c2_mods::recipe::Recipe::load(recipe).expect("load");
        verify(recipe, &r, &[game.to_path_buf()], &[], accept, &[])
            .expect("verify")
            .base_problem
    }

    #[test]
    fn a_different_game_is_refused_unless_accepted() {
        let (dir, recipe, game) = fixture("mismatch", true);
        let refused = problem(&recipe, &game, false);
        let accepted = problem(&recipe, &game, true);
        std::fs::remove_dir_all(&dir).expect("clean");
        assert!(refused.is_some_and(|e| e.contains("--accept-base")));
        assert_eq!(accepted, None);
    }

    #[test]
    fn a_missing_hash_list_is_refused_even_when_accepted() {
        let (dir, recipe, game) = fixture("nolist", false);
        let refused = problem(&recipe, &game, true);
        std::fs::remove_dir_all(&dir).expect("clean");
        assert!(refused.is_some_and(|e| e.contains("not found")));
    }

    /// An overlay folder beside the fixture's game, its `X.CAR` holding `data`.
    fn overlay(dir: &Path, data: &[u8]) -> PathBuf {
        let h = dir.join("overlay/HUNTDAT");
        std::fs::create_dir_all(&h).expect("overlay");
        std::fs::write(h.join("X.CAR"), data).expect("file");
        dir.join("overlay")
    }

    fn check(recipe: &Path, bases: &[PathBuf]) -> Result<Option<String>> {
        let r = c2_mods::recipe::Recipe::load(recipe)?;
        Ok(verify(recipe, &r, bases, &[], false, &[])?.base_problem)
    }

    #[test]
    fn an_overlay_changing_base_files_is_not_a_base_mismatch() {
        let (dir, recipe, game) = fixture("overlay-over-base", true);
        std::fs::write(game.join("HUNTDAT/X.CAR"), b"sa").expect("file");
        let over = overlay(&dir, b"changed by the overlay");
        let found = check(&recipe, &[game, over]);
        std::fs::remove_dir_all(&dir).expect("clean");
        assert_eq!(found.expect("verify"), None);
    }

    #[test]
    fn an_overlay_does_not_hide_a_different_game() {
        let (dir, recipe, game) = fixture("overlay-hides", true);
        // The game differs; the overlay holds the listed file.
        let over = overlay(&dir, b"sa");
        let found = check(&recipe, &[game, over]);
        std::fs::remove_dir_all(&dir).expect("clean");
        assert!(found
            .expect("verify")
            .is_some_and(|e| e.contains("1 different")));
    }

    #[test]
    fn an_overlay_without_game_data_is_still_an_error() {
        let (dir, recipe, game) = fixture("overlay-empty", true);
        std::fs::write(game.join("HUNTDAT/X.CAR"), b"sa").expect("file");
        let found = check(&recipe, &[game, dir.join("nothing")]);
        std::fs::remove_dir_all(&dir).expect("clean");
        assert!(found.is_err());
    }

    #[test]
    fn a_hash_list_is_not_made_from_a_game_with_overlays() {
        let (dir, _, game) = fixture("base-overlay", false);
        let over = overlay(&dir, b"changed by the overlay");
        let out = dir.join("list.toml");
        let mut args = RecipeArgs {
            bases: vec![game, over],
            mods: Vec::new(),
            out: out.to_str(),
            id: None,
            name: None,
            base_id: None,
            standalones: Vec::new(),
            accept_base: false,
            accept_overlays: Vec::new(),
            classic: false,
            species: None,
        };
        let refused = run_recipe(&["base".into()], &args);
        let wrote_refused = out.exists();
        args.bases.truncate(1);
        let alone = run_recipe(&["base".into()], &args);
        let wrote_alone = out.exists();
        std::fs::remove_dir_all(&dir).expect("clean");
        assert!(refused.is_err_and(|e| e.to_string().contains("--overlay")));
        assert!(!wrote_refused);
        assert!(alone.is_ok() && wrote_alone);
    }
}
