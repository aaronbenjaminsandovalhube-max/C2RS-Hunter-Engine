//! The species registry from the command line (docs/SPECIES-VARIANTS.md
//! P1, P4), shadow mode only:
//!
//! - `c2-pc mod species GAME_DIR... [--combined BUILT_GAME_DIR]` prints the
//!   registry of each game folder and, with a built combined game, where
//!   today's name lookups pick another character than the registry would.
//! - `recipe build --species-registry` writes `HUNTDAT/SPECIES.TOML` beside
//!   the pack's other files and prints rebinds a previous build's IDs need.
//!   Nothing else changes (shadow mode).
//! - `--species-registry-active` does that and also writes the registry's
//!   menu identities into the game (P5, [`apply_identity`]): a huntable
//!   whose `callNo` reuses another species' slot is no longer picked with
//!   it. Records, trophies, saves and the Field Guide never read the
//!   registry.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use c2_formats::res_txt::ResTxt;
use c2_mods::species::addon::AddonSource;
use c2_mods::species::{self, packed, rebind, Registry};

/// One source: its recipe source ID and its game folders (a base may have
/// overlays).
pub struct SourceDir {
    pub id: String,
    pub dirs: Vec<PathBuf>,
}

fn read_res(v: &c2_vfs::Vfs, path: &str) -> Result<ResTxt> {
    let data = v.read(path)?;
    Ok(ResTxt::parse(&String::from_utf8_lossy(&data))?)
}

/// The registry of one source, read from its own files.
pub fn registry(s: &SourceDir) -> Result<Registry> {
    c2_mods::species::source::from_dirs(&s.id, &s.dirs, true).map_err(anyhow::Error::msg)
}

/// `ID=DIR` or a bare folder (its ID the folder's slug).
fn source_arg(arg: &str) -> SourceDir {
    match arg.split_once('=') {
        Some((id, dir)) if !id.contains(['/', '\\']) => SourceDir {
            id: id.to_string(),
            dirs: vec![PathBuf::from(dir)],
        },
        _ => {
            let dir = PathBuf::from(arg);
            let id = dir
                .file_name()
                .map(|n| c2_mods::manifest::slug(&n.to_string_lossy()))
                .unwrap_or_else(|| "source".into());
            SourceDir {
                id,
                dirs: vec![dir],
            }
        }
    }
}

/// `c2-pc mod species ...`.
pub fn report(args: &[String], combined: Option<&Path>) -> Result<()> {
    if args.is_empty() {
        bail!("usage: c2-pc mod species [ID=]GAME_DIR... [--combined BUILT_GAME_DIR]");
    }
    let combined = combined
        .map(|d| -> Result<(ResTxt, Vec<String>)> {
            let v = c2_mods::vanilla(&[d.to_path_buf()])?;
            let res = read_res(&v, "HUNTDAT/_RES.TXT")?;
            let menu = c2_mods::standalone::parts(d)
                .map(|p| p.huntables)
                .unwrap_or_default();
            Ok((res, menu))
        })
        .transpose()?;
    for a in args {
        let s = source_arg(a);
        let reg = registry(&s)?;
        print!("{}", species::report::text(&reg));
        if let Some((res, menu)) = &combined {
            combined_diffs(&reg, res, menu);
        }
        println!();
    }
    Ok(())
}

/// `c2-pc mod species --base GAME [--overlay DIR]... --mod ADDON...`: the
/// base and each add-on (a collection's children each) as sources, built in
/// memory as `mod build` would (nothing is written). Add-on IDs are their
/// folder's slug (and child folder), as a recipe would name them.
pub fn report_build(bases: &[PathBuf], mods: &[PathBuf]) -> Result<()> {
    let v = c2_mods::vanilla(bases)?;
    let mut sources = Vec::new();
    for dir in mods {
        let children = c2_mods::expand_addons(dir);
        let collection = children.len() > 1;
        let id = dir
            .file_name()
            .map(|n| c2_mods::manifest::slug(&n.to_string_lossy()))
            .unwrap_or_else(|| "addon".into());
        for child in children {
            let mut m = c2_mods::load_mod(&v, &child)
                .with_context(|| format!("reading mod {}", child.display()))?;
            let name = child
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            m.variant_origin = Some((id.clone(), collection.then_some(name)));
            sources.push(m);
        }
    }
    let pack = c2_mods::build(bases, sources)?;
    let base = registry(&SourceDir {
        id: c2_mods::variants::BASE.into(),
        dirs: bases.to_vec(),
    })?;
    print!("{}", species::report::text(&base));
    println!();
    let addons = addon_sources(&pack, &[c2_mods::variants::BASE], &mut Vec::new());
    for a in &addons {
        print!("{}", a.report());
        println!();
    }
    let ids: Vec<String> = std::iter::once(base.source.clone())
        .chain(addons.iter().map(|a| a.registry.source.clone()))
        .collect();
    for (id, n) in c2_mods::species::addon::id_collisions(&ids) {
        println!("source-ID collision: {n} sources are '{id}'");
    }
    let own = packed::base_indices(&base).unwrap_or_default();
    let sources: Vec<(&Registry, packed::Mapping<'_>)> = std::iter::once((
        &base,
        packed::Mapping::Combined {
            prefix: None,
            indices: &own,
        },
    ))
    .chain(
        addons
            .iter()
            .map(|a| (&a.registry, packed::Mapping::Indices(&a.indices))),
    )
    .collect();
    let (p, notes) = packed::pack(&sources, &pack.merged.res);
    let check = packed::check(&p, &pack.merged.res);
    println!(
        "combined game: {} variants mapped, {} not in it, {} check mismatches",
        check.variants,
        notes.len(),
        check.mismatches.len()
    );
    for n in notes.iter().take(30) {
        println!("  {n}");
    }
    for m in check.mismatches.iter().take(30) {
        println!("  check: {m}");
    }
    Ok(())
}

/// Where the combined game's name lookups (the first character with a menu
/// entry's name) differ from the registry's default variants.
fn combined_diffs(reg: &Registry, res: &ResTxt, menu: &[String]) {
    let prefix = packed::infer_prefix(reg, res);
    let (p, notes) = packed::pack(&[(reg, packed::Mapping::Prefix(prefix.as_deref()))], res);
    let blocks = res.section("characters").map_or(&[][..], |s| &s.blocks);
    let name_of = |i: usize| {
        blocks
            .get(i)
            .and_then(|b| b.get(&["name"]))
            .map(|n| n.trim().trim_matches('\'').trim().to_string())
            .unwrap_or_default()
    };
    let canon = c2_mods::variants::canonical;
    println!(
        "  combined game (prefix {}): {} variants mapped, {} not found",
        prefix.as_deref().unwrap_or("none"),
        p.sources
            .iter()
            .flat_map(|s| &s.species)
            .flat_map(|s| &s.morphs)
            .map(|m| m.variants.len())
            .sum::<usize>(),
        notes.len()
    );
    // This source's characters in the combined game, by index.
    let mine: std::collections::BTreeMap<usize, &species::VariantId> = p
        .sources
        .iter()
        .flat_map(|s| &s.species)
        .flat_map(|s| &s.morphs)
        .flat_map(|m| &m.variants)
        .map(|v| (v.index, &v.id))
        .collect();
    for s in p.sources.iter().flat_map(|s| &s.species) {
        let Some(slot) = s.slot else { continue };
        let Some(default) = s
            .morphs
            .iter()
            .flat_map(|m| &m.variants)
            .find(|v| v.id == s.default)
        else {
            continue;
        };
        // The combined menu entries this species may be listed under (the
        // combine appends " (game)" to a clashing name).
        let own = canon(&s.name);
        let mut entries: Vec<(String, usize)> = Vec::new();
        for m in menu
            .iter()
            .filter(|m| canon(m) == own || canon(m).starts_with(&format!("{own} (")))
        {
            match entries.iter_mut().find(|(n, _)| n == m) {
                Some(e) => e.1 += 1,
                None => entries.push((m.clone(), 1)),
            }
        }
        for (m, times) in entries {
            let today = (0..blocks.len()).find(|&i| canon(&name_of(i)) == canon(&m));
            if today == Some(default.index) {
                continue;
            }
            let found = match today {
                None => "no character".to_string(),
                Some(i) => match mine.get(&i) {
                    Some(id) => format!("#{i} {id}"),
                    None => format!("#{i} '{}' of another source", name_of(i)),
                },
            };
            let times = if times > 1 {
                format!(" (listed {times} times)")
            } else {
                String::new()
            };
            println!(
                "    menu '{m}'{times}, source slot {slot}: today {found}; registry default #{} {}",
                default.index, default.id
            );
        }
    }
    let check = packed::check(&p, res);
    for m in check.mismatches.iter().take(20) {
        println!("    check: {m}");
    }
}

/// The recipe's sources as registry inputs: the base (with its overlays),
/// then each standalone by its recipe ID.
pub fn recipe_sources(bases: &[PathBuf], standalones: &[(String, PathBuf)]) -> Vec<SourceDir> {
    std::iter::once(SourceDir {
        id: c2_mods::variants::BASE.into(),
        dirs: bases.to_vec(),
    })
    .chain(standalones.iter().map(|(id, dir)| SourceDir {
        id: id.clone(),
        dirs: vec![dir.clone()],
    }))
    .collect()
}

/// The previous build's registry, if it wrote one.
pub fn previous(pack_dir: &Path) -> Option<packed::Packed> {
    let text = std::fs::read_to_string(pack_dir.join(packed::PATH)).ok()?;
    match packed::Packed::parse(&text) {
        Ok(p) => Some(p),
        Err(e) => {
            tracing::warn!("{}: {e}", pack_dir.join(packed::PATH).display());
            None
        }
    }
}

/// The lost variant IDs of each of `registries` against `before` (the
/// previous build's registry), less those `settings` answered: newly lost
/// ones with their proposals, and ones `before` already kept (D21).
pub fn lost_ids(
    before: Option<&packed::Packed>,
    registries: &[&Registry],
    settings: &c2_mods::species::settings::SpeciesSettings,
) -> Vec<(String, Vec<rebind::Lost>)> {
    let Some(before) = before else {
        return Vec::new();
    };
    registries
        .iter()
        .filter_map(|reg| {
            let old = before.sources.iter().find(|s| s.id == reg.source)?;
            let lost = rebind::lost(&old.known, &old.lost, reg, |id| settings.answered_lost(id));
            (!lost.is_empty()).then(|| (reg.source.clone(), lost))
        })
        .collect()
}

/// Prints each lost variant ID and what may replace it. Each is
/// unresolved: it is applied only when the recipe rebinds it (the launcher's
/// Variant manager, or `[[settings.species.rebind]]`); until then its
/// trophies stay hidden and nothing is bound to the new ID.
pub fn print_rebinds(lost: &[(String, Vec<rebind::Lost>)]) -> usize {
    let mut n = 0;
    for l in lost.iter().flat_map(|(_, l)| l) {
        n += 1;
        let what = match l.proposals.as_slice() {
            [] => "no replacement found".to_string(),
            [p] => format!("proposed {p}"),
            many => format!(
                "{} possible: {}",
                many.len(),
                many.iter()
                    .map(|p| p.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        };
        println!(
            "  species: unresolved rebind {} '{}': {what}; not applied (rebind or dismiss it in the \
             launcher's Variant manager, or [[settings.species.rebind]] in the recipe)",
            l.old.id, l.old.name
        );
    }
    n
}

/// The add-ons of a built `pack` as registry sources (an add-on that can't
/// be read is left out with a warning), and the source-ID collisions among
/// them and `others`, each named in a warning.
pub fn addon_sources(
    pack: &c2_mods::Pack,
    others: &[&str],
    problems: &mut Vec<String>,
) -> Vec<AddonSource> {
    let list: Vec<AddonSource> = c2_mods::species::addon::discover_addons(pack)
        .into_iter()
        .filter_map(|r| match r {
            Ok(a) => Some(a),
            Err(e) => {
                tracing::warn!("species registry: {e}");
                problems.push(format!("an add-on could not be read: {e}"));
                None
            }
        })
        .collect();
    let ids: Vec<String> = others
        .iter()
        .map(|s| s.to_string())
        .chain(list.iter().map(|a| a.registry.source.clone()))
        .collect();
    for (id, n) in c2_mods::species::addon::id_collisions(&ids) {
        tracing::warn!("species registry: {n} sources share the ID '{id}'");
    }
    list
}

/// `registries` (base, standalones) mapped onto `res` by file prefix, and
/// `addons` by the merge's indices carried from `merged` (the build's
/// merged `_RES.TXT`) onto `res`. Returns the mapping and its notes.
fn packed_for(
    res: &ResTxt,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
) -> (packed::Packed, Vec<String>) {
    let mut notes = Vec::new();
    let followed: Vec<Vec<(usize, usize)>> = addons
        .iter()
        .map(|a| {
            let (kept, lost) = c2_mods::species::addon::follow(&a.indices, merged, res);
            for c in lost {
                notes.push(format!(
                    "{}: character {c} is not in the written game",
                    a.registry.source
                ));
            }
            kept
        })
        .collect();
    // A combined standalone's characters are where the combiner put them
    // (its provenance, carried to the written game); the base, and a
    // source with none, by file prefix and source order.
    let prefixes: Vec<Option<String>> = registries
        .iter()
        .map(|r| {
            if r.source == c2_mods::variants::BASE {
                None
            } else {
                packed::infer_prefix(r, res)
            }
        })
        .collect();
    let placed: Vec<Option<Vec<(usize, usize)>>> = registries
        .iter()
        .map(|r| {
            // The base's characters keep their indices in the merged game.
            let own = packed::base_indices(r);
            let from = r.combined.as_deref().or(own.as_deref())?;
            let (kept, lost) = c2_mods::species::addon::follow(from, merged, res);
            for c in lost {
                notes.push(format!(
                    "{}: character {c} is not in the written game",
                    r.source
                ));
            }
            Some(kept)
        })
        .collect();
    for (r, p) in registries.iter().zip(&placed) {
        if p.is_none() {
            notes.push(format!(
                "{}: no combiner provenance; placed by file prefix and source order",
                r.source
            ));
        }
    }
    let sources: Vec<(&Registry, packed::Mapping<'_>)> = registries
        .iter()
        .zip(prefixes.iter().zip(&placed))
        .map(|(r, (s, placed))| match placed {
            Some(indices) => (
                r,
                packed::Mapping::Combined {
                    prefix: s.as_deref(),
                    indices,
                },
            ),
            None => (r, packed::Mapping::Prefix(s.as_deref())),
        })
        .chain(
            addons
                .iter()
                .zip(&followed)
                .map(|(a, i)| (&a.registry, packed::Mapping::Indices(i))),
        )
        .collect();
    let (p, more) = packed::pack(&sources, res);
    notes.extend(more);
    (p, notes)
}

/// What a build found and made that its `SPECIES.TOML` keeps.
pub struct BuildFacts<'a> {
    /// The build acts on the registry.
    pub active: bool,
    /// Lost variant IDs not yet answered (D21).
    pub lost: &'a [(String, Vec<rebind::Lost>)],
    /// Model-only skins given entries (D44).
    pub generated: &'a [c2_mods::species::skins::Generated],
    /// Menu identities the registry itself changed: `(variant ID, its
    /// identity before)`, kept in `SPECIES.TOML` for the launcher's review.
    pub changed: &'a [(String, c2_formats::mee::MenuIdentity)],
    /// `(variant ID, declared slot)`: identity answers that depart from
    /// the slot the animal's source declares.
    pub overridden: &'a [(String, usize)],
}

/// Writes `HUNTDAT/SPECIES.TOML` into the built pack at `out`: the
/// registry mapped onto the written `_RES.TXT` ([`final_packed`]). Only an
/// active build's is read for play. Returns the notes.
pub fn write_packed(
    out: &Path,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    settings: &c2_mods::species::settings::SpeciesSettings,
    build: &BuildFacts<'_>,
) -> Result<Vec<String>> {
    let v = c2_mods::vanilla(&[out.to_path_buf()])?;
    let res = read_res(&v, "HUNTDAT/_RES.TXT")?;
    let menu = c2_mods::standalone::parts(out)
        .map(|parts| parts.huntables)
        .unwrap_or_default();
    let (p, classes, notes) =
        final_packed(&res, &menu, registries, addons, merged, settings, build);
    let text = p.to_toml().map_err(anyhow::Error::msg)?;
    let path = out.join(packed::PATH);
    std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
    c2_mods::species::guide_class::write(&out.join("HUNTDAT"), &classes)
        .context(c2_mods::species::guide_class::PATH)?;
    let all: Vec<&Registry> = registries
        .iter()
        .chain(addons.iter().map(|a| &a.registry))
        .collect();
    let check = packed::check_sources(&p, &all, &res);
    for m in check.mismatches.iter().take(20) {
        tracing::warn!("species registry: check: {m}");
    }
    for u in &check.unverified {
        tracing::warn!("species registry: not fully checked: {u}");
    }
    tracing::info!(
        "species registry: {} variants written to {}, {} check mismatches",
        check.variants,
        path.display(),
        check.mismatches.len()
    );
    Ok(notes)
}

/// The built game's registry: `registries` and `addons` mapped onto `res`
/// (the game's `_RES.TXT`, `merged` the merge's), with `menu` its hunt
/// menu in slot order. `build.active`: the build acts on it, so the file
/// says so. `settings`' answers are applied to it
/// ([`c2_mods::species::confirm::apply`]), and each species gets the name
/// the record and the Field Guide use ([`packed::record_names`]). With it,
/// the Field Guide classes the game carries beside it. The same
/// for a build ([`write_packed`]) and the launcher's preview.
#[allow(clippy::too_many_arguments)]
pub fn final_packed(
    res: &ResTxt,
    menu: &[String],
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    settings: &c2_mods::species::settings::SpeciesSettings,
    build: &BuildFacts<'_>,
) -> (
    packed::Packed,
    Vec<(String, c2_mods::species::guide_class::GuideClass)>,
    Vec<String>,
) {
    let (active, lost, generated) = (build.active, build.lost, build.generated);
    let (mut p, mut notes) = packed_for(res, registries, addons, merged);
    p.active = active;
    // Before the placements move variants: whose menu picture is whose.
    packed::menu_pictures(&mut p, merged);
    for s in &mut p.sources {
        if let Some((_, l)) = lost.iter().find(|(id, _)| *id == s.id) {
            s.lost = l.clone();
        }
    }
    let all: Vec<&Registry> = registries
        .iter()
        .chain(addons.iter().map(|a| &a.registry))
        .collect();
    notes.extend(c2_mods::species::confirm::apply(&mut p, &all, settings));
    c2_mods::species::skins::record(&mut p, generated);
    c2_mods::species::placement::mark_secrets(&mut p, settings);
    for v in p
        .sources
        .iter_mut()
        .flat_map(|s| &mut s.species)
        .flat_map(|sp| &mut sp.morphs)
        .flat_map(|m| &mut m.variants)
    {
        v.before = build
            .changed
            .iter()
            .find(|(id, _)| *id == v.id.0)
            .map(|(_, i)| c2_mods::species::review::slot_of_identity(*i));
    }
    for (id, slot) in build.overridden {
        if let Some(v) = p
            .sources
            .iter_mut()
            .flat_map(|s| &mut s.species)
            .flat_map(|sp| &mut sp.morphs)
            .flat_map(|m| &mut m.variants)
            .find(|v| v.id.0 == *id)
        {
            v.declared = Some(*slot);
            v.declared_name = menu.get(*slot).cloned();
            let declared = menu
                .get(*slot)
                .map_or(format!("slot {slot}"), |n| n.clone());
            notes.push(format!(
                "{}: your menu answer differs from its source's ({declared}); your answer is kept",
                v.name
            ));
        }
    }
    if active {
        notes.extend(c2_mods::species::rarity::apply(&mut p, &settings.rarity));
        notes.extend(c2_mods::species::links::apply(&mut p, &settings.link));
    }
    let (classes, more) = c2_mods::species::guide_class::select(&p, &settings.class, active);
    notes.extend(more);
    packed::record_names(&mut p, res, menu);
    (p, classes, c2_mods::species::orphans::collapse(notes))
}

/// The registry's menu identities for the game `pack` is about to write
/// (P5, active builds only; [`c2_mods::species::identity`]): resolves
/// them from `registries` and `addons` (`merged`, the merge's `_RES.TXT`),
/// with `menu` the hunt menu in slot order and `hidden` the menu names the
/// instance hides, then what the recipe's skin placements imply (D53), its
/// corrections (D42, which win) and the skins it leaves out (never
/// picked), and writes each changed `menuSlot` into a new `_RES.TXT`
/// layer. Nothing else in the game changes.
#[allow(clippy::too_many_arguments)]
pub fn apply_identity(
    pack: &mut c2_mods::Pack,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    menu: &[String],
    hidden: &[String],
    settings: &c2_mods::species::settings::SpeciesSettings,
) -> Result<c2_mods::species::identity::Resolution> {
    use c2_mods::species::placement;
    const RES: &str = "HUNTDAT/_RES.TXT";
    let mut res = read_res(&pack.vfs, RES)?;
    let (p, _) = packed_for(&res, registries, addons, merged);
    let all: Vec<&Registry> = registries
        .iter()
        .chain(addons.iter().map(|a| &a.registry))
        .collect();
    let superseded: Vec<_> = addons
        .iter()
        .flat_map(|a| {
            a.relations.iter().filter_map(move |rel| match rel {
                c2_mods::species::addon::Relation::Superseded { character, by } => {
                    let id = a.registry.characters.get(*character)?.id.clone();
                    Some((a.registry.source.clone(), id, by.clone()))
                }
                _ => None,
            })
        })
        .collect();
    let mut r = c2_mods::species::identity::resolve(&p, &all, &superseded, &res, menu, hidden);
    let follows = placement::identity_follows(&p, settings);
    let mut notes = r.follow(&p, &follows);
    notes.extend(r.choose(&p, &settings.identity));
    for n in c2_mods::species::orphans::collapse(notes) {
        tracing::warn!("species registry: {n}");
    }
    r.exclude(&placement::unused(&p, settings));
    if r.apply(&mut res) > 0 {
        let mut layer = c2_vfs::MemBackend::new();
        layer.insert(RES, res.write().into_bytes());
        pack.vfs
            .push("species registry: menu identity", Box::new(layer));
    }
    Ok(r)
}

/// The recipe's species scores (P6, active builds only;
/// [`c2_mods::species::scores`]): each chosen species' variants rescaled
/// from their sources' scores into a new `_RES.TXT` layer. Logs each
/// variant written and each choice that could not be applied.
pub fn apply_scores(
    pack: &mut c2_mods::Pack,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    choices: &[c2_mods::species::settings::ScoreChoice],
) -> Result<usize> {
    const RES: &str = "HUNTDAT/_RES.TXT";
    let mut res = read_res(&pack.vfs, RES)?;
    let (p, _) = packed_for(&res, registries, addons, merged);
    let all: Vec<&Registry> = registries
        .iter()
        .chain(addons.iter().map(|a| &a.registry))
        .collect();
    let (written, notes) = c2_mods::species::scores::apply(&p, &all, choices, &mut res);
    for n in notes {
        tracing::warn!("species registry: {n}");
    }
    for w in &written {
        tracing::info!(
            "species registry: score #{} {} ({}): {} -> {} ({:?})",
            w.index,
            w.variant,
            w.species,
            w.before,
            w.score,
            w.origin
        );
    }
    if !written.is_empty() {
        let mut layer = c2_vfs::MemBackend::new();
        layer.insert(RES, res.write().into_bytes());
        pack.vfs.push("species registry: scores", Box::new(layer));
    }
    Ok(written.len())
}

/// The recipe's radar dot choices (active builds only;
/// [`c2_mods::species::radar`]), written into a new `_RES.TXT` layer.
pub fn apply_radar(
    pack: &mut c2_mods::Pack,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    choices: &[c2_mods::species::radar::RadarChoice],
) -> Result<usize> {
    const RES: &str = "HUNTDAT/_RES.TXT";
    if choices.is_empty() {
        return Ok(0);
    }
    let mut res = read_res(&pack.vfs, RES)?;
    let (p, _) = packed_for(&res, registries, addons, merged);
    let (written, notes) = c2_mods::species::radar::apply(&p, choices, &mut res);
    for n in notes {
        tracing::warn!("species registry: {n}");
    }
    for w in &written {
        tracing::info!("species registry: radar dot of #{} {}", w.index, w.id);
    }
    if !written.is_empty() {
        let mut layer = c2_vfs::MemBackend::new();
        layer.insert(RES, res.write().into_bytes());
        pack.vfs.push("species registry: radar", Box::new(layer));
    }
    Ok(written.len())
}

/// Entries for model-only skins (D44, active builds only;
/// [`c2_mods::species::skins`]): a copy of each chosen skin's species'
/// default entry with its model, appended in a new `_RES.TXT` layer.
pub fn apply_skins(
    pack: &mut c2_mods::Pack,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    settings: &c2_mods::species::settings::SpeciesSettings,
) -> Result<Vec<c2_mods::species::skins::Generated>> {
    use c2_mods::species::skins;
    const RES: &str = "HUNTDAT/_RES.TXT";
    let mut res = read_res(&pack.vfs, RES)?;
    let (p, _) = packed_for(&res, registries, addons, merged);
    let all: Vec<&Registry> = registries
        .iter()
        .chain(addons.iter().map(|a| &a.registry))
        .collect();
    let picks = skins::chosen(&all, settings);
    let vfs = &pack.vfs;
    let (generated, notes) = skins::generate(&p, &picks, &mut res, |f| {
        vfs.resolve(&format!("HUNTDAT/{f}")).is_some()
    });
    for n in notes {
        tracing::warn!("species registry: {n}");
    }
    for g in &generated {
        tracing::info!(
            "species registry: skin {} of {} given entry #{}{}",
            g.id,
            g.species,
            g.index,
            if g.auto { " (by default)" } else { "" }
        );
    }
    if !generated.is_empty() {
        let mut layer = c2_vfs::MemBackend::new();
        layer.insert(RES, res.write().into_bytes());
        pack.vfs
            .push("species registry: skin entries", Box::new(layer));
    }
    Ok(generated)
}

/// The hunt-menu names cross-mod links' members leave by (P9, active builds
/// only; [`c2_mods::species::links::hidden_names`]), `menu` being the hunt
/// menu in slot order. Logs a note for each name kept.
pub fn link_hidden(
    pack: &c2_mods::Pack,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    links: &[c2_mods::species::settings::LinkChoice],
    menu: &[String],
) -> Result<Vec<String>> {
    if links.is_empty() {
        return Ok(Vec::new());
    }
    let res = read_res(&pack.vfs, "HUNTDAT/_RES.TXT")?;
    let (p, _) = packed_for(&res, registries, addons, merged);
    let (hide, notes) = c2_mods::species::links::hidden_names(&p, links, &res, menu);
    for n in notes {
        tracing::warn!("species registry: {n}");
    }
    Ok(hide)
}

/// The hunt-load check (P4): reads the pack's `SPECIES.TOML`, if there is
/// one, and logs how it matches the loaded game. Never acted on.
pub fn check_hunt(huntdat: &Path) {
    let Some(path) = crate::area_view::find_file(huntdat, "SPECIES.TOML") else {
        return;
    };
    let result = std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|t| packed::Packed::parse(&t))
        .and_then(|p| {
            let res = crate::area_view::find_file(huntdat, "_RES.TXT")
                .ok_or_else(|| "no _RES.TXT".to_string())
                .and_then(|r| std::fs::read(r).map_err(|e| e.to_string()))
                .and_then(|d| {
                    ResTxt::parse(&String::from_utf8_lossy(&d)).map_err(|e| e.to_string())
                })?;
            Ok(packed::check(&p, &res))
        });
    match result {
        Ok(c) if c.mismatches.is_empty() => {
            tracing::info!(
                "species registry: {} variants match the loaded game",
                c.variants
            );
        }
        Ok(c) => {
            tracing::warn!(
                "species registry: {} of {} variants do not match the loaded game",
                c.mismatches.len(),
                c.variants
            );
            for m in c.mismatches.iter().take(20) {
                tracing::warn!("species registry: {m}");
            }
        }
        Err(e) => tracing::warn!("species registry: {}: {e}", path.display()),
    }
}
