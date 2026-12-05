//! The species registry's build steps, shared by `c2-pc recipe build` and
//! `c2-cook --recipe` (docs/SPECIES-VARIANTS.md): the registry of each
//! source, the active build's identity, score, radar, skin and link
//! answers, and the registry mapped onto the written game.

use std::path::{Path, PathBuf};

use c2_formats::res_txt::ResTxt;

use super::addon::AddonSource;
use super::{packed, rebind, Registry};
use crate::ModError;

type Result<T> = std::result::Result<T, ModError>;

/// One source: its recipe source ID and its game folders (a base may have
/// overlays).
pub struct SourceDir {
    pub id: String,
    pub dirs: Vec<PathBuf>,
}

pub fn read_res(v: &c2_vfs::Vfs, path: &str) -> Result<ResTxt> {
    let data = v.read(path)?;
    Ok(ResTxt::parse(&String::from_utf8_lossy(&data))?)
}

/// The registry of one source, read from its own files.
pub fn registry(s: &SourceDir) -> Result<Registry> {
    super::source::from_dirs(&s.id, &s.dirs, true).map_err(ModError::Recipe)
}

/// The recipe's sources as registry inputs: the base (with its overlays),
/// then each standalone by its recipe ID.
pub fn recipe_sources(bases: &[PathBuf], standalones: &[(String, PathBuf)]) -> Vec<SourceDir> {
    std::iter::once(SourceDir {
        id: crate::variants::BASE.into(),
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
    settings: &super::settings::SpeciesSettings,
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

/// The add-ons of a built `pack` as registry sources (an add-on that can't
/// be read is left out with a warning), and the source-ID collisions among
/// them and `others`, each named in a warning.
pub fn addon_sources(
    pack: &crate::Pack,
    others: &[&str],
    problems: &mut Vec<String>,
) -> Vec<AddonSource> {
    let list: Vec<AddonSource> = super::addon::discover_addons(pack)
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
    for (id, n) in super::addon::id_collisions(&ids) {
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
            let (kept, lost) = super::addon::follow(&a.indices, merged, res);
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
            if r.source == crate::variants::BASE {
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
            let (kept, lost) = super::addon::follow(from, merged, res);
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
    pub generated: &'a [super::skins::Generated],
    /// Menu identities the registry itself changed: `(variant ID, its
    /// identity before)`, kept in `SPECIES.TOML` for the launcher's review.
    pub changed: &'a [(String, c2_formats::mee::MenuIdentity)],
    /// `(variant ID, declared slot)`: identity answers that depart from
    /// the slot the animal's source declares.
    pub overridden: &'a [(String, usize)],
}

/// The built game's registry: `registries` and `addons` mapped onto `res`
/// (the game's `_RES.TXT`, `merged` the merge's), with `menu` its hunt
/// menu in slot order. `build.active`: the build acts on it, so the file
/// says so. `settings`' answers are applied to it
/// ([`super::confirm::apply`]), and each species gets the name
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
    settings: &super::settings::SpeciesSettings,
    build: &BuildFacts<'_>,
) -> (
    packed::Packed,
    Vec<(String, super::guide_class::GuideClass)>,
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
    notes.extend(super::confirm::apply(&mut p, &all, settings));
    super::skins::record(&mut p, generated);
    super::placement::mark_secrets(&mut p, settings);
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
            .map(|(_, i)| super::review::slot_of_identity(*i));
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
        notes.extend(super::rarity::apply(&mut p, &settings.rarity));
        notes.extend(super::links::apply(&mut p, &settings.link));
    }
    let (classes, more) = super::guide_class::select(&p, &settings.class, active);
    notes.extend(more);
    packed::record_names(&mut p, res, menu);
    (p, classes, super::orphans::collapse(notes))
}

/// The registry's menu identities for the game `pack` is about to write
/// (P5, active builds only; [`super::identity`]): resolves
/// them from `registries` and `addons` (`merged`, the merge's `_RES.TXT`),
/// with `menu` the hunt menu in slot order and `hidden` the menu names the
/// instance hides, then what the recipe's skin placements imply (D53), its
/// corrections (D42, which win) and the skins it leaves out (never
/// picked), and writes each changed `menuSlot` into a new `_RES.TXT`
/// layer. Nothing else in the game changes.
#[allow(clippy::too_many_arguments)]
pub fn apply_identity(
    pack: &mut crate::Pack,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    menu: &[String],
    hidden: &[String],
    settings: &super::settings::SpeciesSettings,
) -> Result<super::identity::Resolution> {
    use super::placement;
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
                super::addon::Relation::Superseded { character, by } => {
                    let id = a.registry.characters.get(*character)?.id.clone();
                    Some((a.registry.source.clone(), id, by.clone()))
                }
                _ => None,
            })
        })
        .collect();
    let mut r = super::identity::resolve(&p, &all, &superseded, &res, menu, hidden);
    let follows = placement::identity_follows(&p, settings);
    let mut notes = r.follow(&p, &follows);
    notes.extend(r.choose(&p, &settings.identity));
    for n in super::orphans::collapse(notes) {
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
/// [`super::scores`]): each chosen species' variants rescaled
/// from their sources' scores into a new `_RES.TXT` layer. Logs each
/// variant written and each choice that could not be applied.
pub fn apply_scores(
    pack: &mut crate::Pack,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    choices: &[super::settings::ScoreChoice],
) -> Result<usize> {
    const RES: &str = "HUNTDAT/_RES.TXT";
    let mut res = read_res(&pack.vfs, RES)?;
    let (p, _) = packed_for(&res, registries, addons, merged);
    let all: Vec<&Registry> = registries
        .iter()
        .chain(addons.iter().map(|a| &a.registry))
        .collect();
    let (written, notes) = super::scores::apply(&p, &all, choices, &mut res);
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
/// [`super::radar`]), written into a new `_RES.TXT` layer.
pub fn apply_radar(
    pack: &mut crate::Pack,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    choices: &[super::radar::RadarChoice],
) -> Result<usize> {
    const RES: &str = "HUNTDAT/_RES.TXT";
    if choices.is_empty() {
        return Ok(0);
    }
    let mut res = read_res(&pack.vfs, RES)?;
    let (p, _) = packed_for(&res, registries, addons, merged);
    let (written, notes) = super::radar::apply(&p, choices, &mut res);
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
/// [`super::skins`]): a copy of each chosen skin's species'
/// default entry with its model, appended in a new `_RES.TXT` layer.
pub fn apply_skins(
    pack: &mut crate::Pack,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    settings: &super::settings::SpeciesSettings,
) -> Result<Vec<super::skins::Generated>> {
    use super::skins;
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
/// only; [`super::links::hidden_names`]), `menu` being the hunt
/// menu in slot order. Logs a note for each name kept.
pub fn link_hidden(
    pack: &crate::Pack,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    links: &[super::settings::LinkChoice],
    menu: &[String],
) -> Result<Vec<String>> {
    if links.is_empty() {
        return Ok(Vec::new());
    }
    let res = read_res(&pack.vfs, "HUNTDAT/_RES.TXT")?;
    let (p, _) = packed_for(&res, registries, addons, merged);
    let (hide, notes) = super::links::hidden_names(&p, links, &res, menu);
    for n in notes {
        tracing::warn!("species registry: {n}");
    }
    Ok(hide)
}

/// What [`apply_answers`] changed, for the build's species registry file.
#[derive(Default)]
pub struct Answered {
    /// Model-only skins given entries (D44).
    pub generated: Vec<super::skins::Generated>,
    /// `(variant ID, its identity before)` for identities the registry changed.
    pub changed: Vec<(String, c2_formats::mee::MenuIdentity)>,
    /// `(variant ID, declared slot)` for identity answers that pick an animal
    /// otherwise than its source declares.
    pub overridden: Vec<(String, usize)>,
    /// Huntables whose menu identity the registry could not decide.
    pub unresolved: Vec<String>,
}

/// The recipe's species answers over the game `pack` is about to write:
/// menu identities, scores, radar dots, skin entries and cross-mod links
/// (`active` builds only), then the menu names they leave out. `menu`: the
/// hunt menu in slot order. The same for `c2-pc recipe build` and
/// `c2-cook --recipe`.
pub fn apply_answers(
    pack: &mut crate::Pack,
    r: &crate::recipe::Recipe,
    active: bool,
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    menu: &[String],
) -> Result<Answered> {
    let mut out = Answered::default();
    let Answered {
        generated,
        changed,
        overridden,
        unresolved,
    } = &mut out;
    if active {
        let ids = apply_identity(
            pack,
            registries,
            addons,
            merged,
            menu,
            &r.settings.rules.hidden,
            &r.settings.species,
        )
        .map_err(|e| {
            ModError::Recipe(format!("species registry: resolving menu identities: {e}"))
        })?;
        for line in ids.report().lines() {
            tracing::info!("species registry: {line}");
        }
        *unresolved = ids
            .entries
            .iter()
            .filter(|e| {
                matches!(
                    e.identity,
                    crate::species::identity::Identity::Unresolved(_)
                )
            })
            .map(|e| e.name.clone())
            .collect();
        *changed = ids
            .entries
            .iter()
            .filter(|e| e.write.is_some() && !e.by_user)
            .filter_map(|e| Some((e.variant.as_ref()?.0.clone(), e.today?)))
            .collect();
        *overridden = ids.overrides();
        apply_scores(pack, registries, addons, merged, &r.settings.species.score)
            .map_err(|e| ModError::Recipe(format!("species registry: species scores: {e}")))?;
        *generated = apply_skins(pack, registries, addons, merged, &r.settings.species)
            .map_err(|e| ModError::Recipe(format!("species registry: skin entries: {e}")))?;
        apply_radar(pack, registries, addons, merged, &r.settings.species.radar)
            .map_err(|e| ModError::Recipe(format!("species registry: radar dots: {e}")))?;
        // Cross-mod links' members leave the hunt menu (P9), and so do menu
        // entries the recipe's answers leave without an animal (D53).
        let mut hide = link_hidden(
            pack,
            registries,
            addons,
            merged,
            &r.settings.species.link,
            menu,
        )
        .map_err(|e| ModError::Recipe(format!("species registry: cross-mod links: {e}")))?;
        if !hide.is_empty() {
            tracing::info!(
                "species registry: linked, off the hunt menu: {}",
                hide.join(", ")
            );
        }
        let emptied = ids.emptied_menu_names(menu);
        if !emptied.is_empty() {
            tracing::info!(
                "species registry: no animal left, off the hunt menu: {}",
                emptied.join(", ")
            );
        }
        for n in emptied {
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
            "species scores ([[settings.species.score]]) need the species registry active; not applied"
        );
    }
    if active && !r.settings.species.class.is_empty() {
        pack.notes
            .push("Field Guide classes set by the recipe".into());
    }
    Ok(out)
}

/// The built game's registry as files over `vfs` (`HUNTDAT/SPECIES.TOML`,
/// and `_GUIDE.TXT` when the recipe sets Field Guide classes), for a console
/// cook that reads the game from memory instead of a written folder
/// ([`final_packed`] is the same as a written build's).
pub fn registry_layer(
    vfs: &c2_vfs::Vfs,
    menu: &[String],
    registries: &[Registry],
    addons: &[AddonSource],
    merged: &ResTxt,
    settings: &super::settings::SpeciesSettings,
    build: &BuildFacts<'_>,
) -> Result<c2_vfs::MemBackend> {
    let res = read_res(vfs, "HUNTDAT/_RES.TXT")?;
    let (p, classes, _) = final_packed(&res, menu, registries, addons, merged, settings, build);
    let mut layer = c2_vfs::MemBackend::new();
    let text = p.to_toml().map_err(ModError::Recipe)?;
    layer.insert(packed::PATH, text.into_bytes());
    if !classes.is_empty() {
        layer.insert(
            super::guide_class::PATH,
            c2_formats::guide_class::to_text(&classes).into_bytes(),
        );
    }
    Ok(layer)
}
