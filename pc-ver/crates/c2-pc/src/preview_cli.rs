//! `c2-pc recipe preview RECIPE --recipe-path PATH --base GAME --mods ...
//! --out DIR` (docs/SPECIES-VARIANTS.md D54): the species registry a build
//! of the recipe would make, for the launcher's Variant manager, without
//! writing a game.
//!
//! It runs a build's own steps ([`crate::mods_cli::prepare_build`],
//! [`crate::species_cli::final_packed`]) on the pack in memory and stops
//! before the game is written, so its identities are a build's. Two things
//! differ, both said in its status: mod files are found by name, their
//! contents not hashed (a build checks them), and the base game's hash list
//! is not checked. Standalones are combined in a folder of the preview's
//! own, removed when it is done. Nothing of the recipe's instance (its
//! build, its recipe file) is written.
//!
//! `RECIPE` is the recipe's text as the launcher has it (possibly not
//! saved yet); `--recipe-path` is where the recipe lives, against which its
//! own relative paths (patches) are read.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use c2_mods::recipe::Match;
use c2_mods::species::preview::{Status, FILE};

use crate::mods_cli::{prepare_build, SpeciesMode, Verified};

/// Writes the preview of the recipe in `text_path` into `out`.
pub fn run(
    text_path: &Path,
    recipe_path: &Path,
    bases: &[PathBuf],
    mods_dirs: &[PathBuf],
    accept_overlays: &[String],
    out: &Path,
) -> Result<()> {
    let mut status = Status::default();
    let result = preview(
        text_path,
        recipe_path,
        bases,
        mods_dirs,
        accept_overlays,
        out,
        &mut status,
    );
    // The standalones' combine is the preview's own; the pack read from it
    // is gone by now.
    let _ = std::fs::remove_dir_all(out.join("games"));
    if let Err(e) = &result {
        status.complete = false;
        status.problems.push(format!("{e:#}"));
    }
    std::fs::create_dir_all(out).with_context(|| format!("creating {}", out.display()))?;
    let text = status.to_toml().map_err(anyhow::Error::msg)?;
    std::fs::write(out.join(FILE), text)
        .with_context(|| format!("writing {}", out.join(FILE).display()))?;
    result
}

fn preview(
    text_path: &Path,
    recipe_path: &Path,
    bases: &[PathBuf],
    mods_dirs: &[PathBuf],
    accept_overlays: &[String],
    out: &Path,
    status: &mut Status,
) -> Result<()> {
    let text = std::fs::read_to_string(text_path)
        .with_context(|| format!("reading {}", text_path.display()))?;
    let (r, warnings) = c2_mods::recipe::Recipe::parse_checked(&text)?;
    status.warnings.extend(warnings);
    let species = r.settings.species.registry;
    status.registry = format!("{species:?}").to_lowercase();
    // A clean folder: a stale registry is never read as this one.
    for f in ["HUNTDAT/SPECIES.TOML", "HUNTDAT/_RES.TXT"] {
        let _ = std::fs::remove_file(out.join(f));
    }
    if species == SpeciesMode::Off {
        bail!(
            "the species registry is off for this recipe ([settings.species] registry = \"off\")"
        );
    }
    let mut refused = c2_mods::species::rarity::check(&r.settings.species.rarity);
    refused.extend(c2_mods::species::links::check(&r.settings.species.link));
    for w in refused {
        status
            .problems
            .push(format!("a build is refused until this is fixed: {w}"));
    }
    let found = locate(&r, mods_dirs, accept_overlays)?;
    let previous = crate::species_cli::previous(&pack_dir(&r));
    let games_dir = out.join("games");
    let prepared = prepare_build(
        recipe_path,
        r,
        &found,
        bases,
        None,
        &games_dir,
        species,
        previous.as_ref(),
    );
    let p = prepared?;
    status.problems.extend(p.unread.iter().cloned());
    if !p.unresolved.is_empty() {
        status.warnings.push(format!(
            "{} animal(s) whose hunt-menu identity the registry could not decide keep the game's \
             own: {}",
            p.unresolved.len(),
            p.unresolved.join(", ")
        ));
    }
    let res = read_res(&p.pack.vfs)?;
    let menu = c2_mods::standalone::parts_in(&p.pack.vfs)
        .map(|parts| parts.huntables)
        .unwrap_or_default();
    let (packed, _, notes) = crate::species_cli::final_packed(
        &res,
        &menu,
        &p.registries,
        &p.addons,
        &p.merged,
        &p.r.settings.species,
        &crate::species_cli::BuildFacts {
            active: species == SpeciesMode::Active,
            lost: &p.lost,
            generated: &p.generated,
            changed: &p.changed,
            overridden: &p.overridden,
        },
    );
    status.warnings.extend(notes);
    let all: Vec<&c2_mods::species::Registry> = p
        .registries
        .iter()
        .chain(p.addons.iter().map(|a| &a.registry))
        .collect();
    let check = c2_mods::species::packed::check_sources(&packed, &all, &res);
    if !check.mismatches.is_empty() {
        status.problems.push(format!(
            "{} of {} variants do not map onto the combined game",
            check.mismatches.len(),
            check.variants
        ));
    }
    status.warnings.extend(
        check
            .unverified
            .iter()
            .map(|u| format!("species registry: not fully checked: {u}")),
    );
    status.maps = maps(&p.pack.vfs);
    let huntdat = out.join("HUNTDAT");
    std::fs::create_dir_all(&huntdat).with_context(|| format!("creating {}", huntdat.display()))?;
    std::fs::write(
        huntdat.join("SPECIES.TOML"),
        packed.to_toml().map_err(anyhow::Error::msg)?,
    )?;
    std::fs::write(huntdat.join("_RES.TXT"), res.write())?;
    status.warnings.push(
        "mod files were found by name; their contents are checked when the instance is built"
            .into(),
    );
    status.complete = status.problems.is_empty();
    Ok(())
}

/// The recipe's mods, overlays and standalones found by file name only; an
/// accepted overlay may be missing some.
fn locate(
    r: &c2_mods::recipe::Recipe,
    mods_dirs: &[PathBuf],
    accept_overlays: &[String],
) -> Result<Verified> {
    let found = Verified {
        mods: c2_mods::recipe::locate_as(r, mods_dirs, Match::Presence),
        overlays: c2_mods::recipe::locate_games_as(&r.overlays, mods_dirs, Match::Presence),
        games: c2_mods::recipe::locate_games_as(&r.standalones, mods_dirs, Match::Presence),
        base_problem: None,
        accepted_overlays: accept_overlays.to_vec(),
    };
    let mut missing: Vec<String> = found
        .mods
        .iter()
        .chain(&found.games)
        .filter(|l| !l.complete())
        .map(|l| match &l.root {
            None => format!("'{}' not found", l.id),
            Some(_) => format!("'{}' is missing {} file(s)", l.id, l.missing.len()),
        })
        .collect();
    if let Err(why) = found.overlay_roots() {
        missing.push(why.to_string());
    }
    if !missing.is_empty() {
        bail!("{}", missing.join("; "));
    }
    Ok(found)
}

/// Where `play --recipe` keeps this recipe's build: read for the previous
/// registry only (lost IDs).
fn pack_dir(r: &c2_mods::recipe::Recipe) -> PathBuf {
    let id = c2_mods::manifest::slug(&r.recipe.id);
    let id = if id.is_empty() { "recipe".into() } else { id };
    crate::save::data_dir()
        .join("packs")
        .join(format!("recipe-{id}"))
}

fn read_res(v: &c2_vfs::Vfs) -> Result<c2_formats::res_txt::ResTxt> {
    let data = v.read("HUNTDAT/_RES.TXT")?;
    Ok(c2_formats::res_txt::ResTxt::parse(
        &String::from_utf8_lossy(&data),
    )?)
}

/// The game's maps (`AREAS/AREAn.MAP`), named by the first line of
/// `MENU/TXT/AREAn.TXT` when it has one.
fn maps(v: &c2_vfs::Vfs) -> Vec<(u32, String)> {
    (1..=99)
        .filter(|n| v.resolve(&format!("HUNTDAT/AREAS/AREA{n}.MAP")).is_some())
        .map(|n| {
            let name = v
                .read(&format!("HUNTDAT/MENU/TXT/AREA{n}.TXT"))
                .ok()
                .and_then(|d| {
                    String::from_utf8_lossy(&d)
                        .lines()
                        .map(str::trim)
                        .find(|l| !l.is_empty())
                        .map(str::to_string)
                })
                .unwrap_or_else(|| format!("Area {n}"));
            (n, name)
        })
        .collect()
}
