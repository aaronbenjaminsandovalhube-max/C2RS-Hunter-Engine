//! Weapon view models. Each weapon has its own entries (`C2RS/WPN{i}.TX`,
//! sounds `W{i}_`, figures `wpn{i}`), holding the model a neutral hunt names.
//! A Modder's Edition `_RES.TXT` can name other models for some maps, times
//! of day or picked animals (`overwrite area4 { file = ... }`): each of
//! those goes in once as `C2RS/WALT{n}`, and the 3DS takes the one its rules
//! name for the hunt (`PackInfo::weapon_model`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Result;
use c2_core::area::TimeOfDay;
use c2_core::game::WeaponInfo;
use c2_formats::bits::Bits;
use c2_formats::mee::{area_of, reachable, Hunt};
use c2_formats::res_txt::{Block, ResTxt, WeaponDef};
use c2_mods::resource_check::Kind;
use c2_vfs::Vfs;

use crate::pack_info::{weapon_key, PackInfo, WeaponModel};
use crate::rules::Rules;
use crate::Cooker;

/// The HUD's weapon picture, 64 x 64 RGBA5551: a hunt loads it with
/// whichever model it carries.
const PICTURE_BYTES: usize = 64 * 64 * 2;

/// Whether `entry` is another model's: its bytes may be stored with an
/// earlier entry's, as such a model often differs by its skin alone.
pub fn shares_data(entry: &str) -> bool {
    entry.starts_with("C2RS/WALT") || entry.starts_with("C2RS/SND/WALT")
}

/// What went in the pack for the weapons.
pub struct Cooked {
    /// The `weapon_base.*` and `weapon_alt.*` lines of `C2RS/INFO.TXT`;
    /// empty when no weapon changes model.
    pub info: String,
    /// Per weapon, the figure scopes it can take in some hunt.
    pub scopes: Vec<Vec<String>>,
    /// Other models packed.
    pub alternates: usize,
}

/// The files weapon block `block` can name in a hunt on `areas`, once per
/// [`weapon_key`], in the order met. Conditions are the engine's own
/// (`c2_formats::mee`): a block for a map the pack lacks, or for a word the
/// game has nothing for (`area_unmapped1`), names nothing.
fn named_files(block: &Block, areas: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    // The trophy room carries no weapons.
    for area in areas.iter().filter_map(|a| area_of(a)) {
        for time in 0..3 {
            let hunt = Hunt {
                area: Some(area),
                time,
                picked: Bits::ALL,
            };
            for entry in reachable(block, "file", &hunt) {
                let alone = Block {
                    entries: vec![entry.clone()],
                    ..Block::default()
                };
                let Some(file) = WeaponDef::from_block(&alone).file else {
                    continue;
                };
                if !file.trim().is_empty() && seen.insert(weapon_key(&file)) {
                    out.push(file);
                }
            }
        }
    }
    out
}

/// Cooks every weapon: `weapons` as the neutral hunt resolved them, and
/// from `raw` (a dialect `_RES.TXT`) the other models `areas` can ask for.
pub fn cook(
    c: &mut Cooker,
    vfs: &Vfs,
    weapons: &[WeaponInfo],
    raw: Option<&ResTxt>,
    areas: &[String],
) -> Result<Cooked> {
    let blocks = raw
        .and_then(|r| r.section("weapons"))
        .map_or(&[][..], |s| &s.blocks);
    let there = |file: &str| vfs.resolve(&format!("HUNTDAT/WEAPONS/{file}")).is_some();
    let mut scopes: Vec<Vec<String>> = (0..weapons.len())
        .map(|i| vec![format!("wpn{i}")])
        .collect();
    // Each weapon's other files; the base ones go in first, so the others
    // can share their bytes.
    let others: Vec<Vec<String>> = weapons
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let named = blocks
                .get(i)
                .map_or_else(Vec::new, |b| named_files(b, areas));
            let base = weapon_key(&w.file);
            named
                .into_iter()
                .filter(|f| weapon_key(f) != base)
                .collect()
        })
        .collect();
    let mut bases = BTreeMap::new();
    for (i, w) in weapons.iter().enumerate() {
        let own = there(&w.file);
        if !own && !others[i].iter().any(|f| there(f)) {
            continue;
        }
        c.scope = format!("wpn{i}");
        if own {
            let m = WeaponModel::own(i, &w.file);
            let rgba = c.car(vfs, &m.car, &format!("W{i}_"))?;
            c.model_texture(m.texture, &rgba);
            bases.insert(i, weapon_key(&w.file));
        }
        c.menu_picture(
            vfs,
            &format!("WEAPON{}.TGA", i + 1),
            &format!("C2RS/WPNPIC{i}.TX"),
            64,
        );
    }
    // By key: the number it went in as.
    let mut alternates: BTreeMap<String, usize> = BTreeMap::new();
    for (i, files) in others.iter().enumerate() {
        for file in files.iter().filter(|f| there(f)) {
            let key = weapon_key(file);
            let n = match alternates.get(&key) {
                Some(&n) => n,
                None => {
                    let n = alternates.len();
                    let m = WeaponModel::alternate(n);
                    c.scope = m.scope;
                    let from = format!("HUNTDAT/WEAPONS/{file}");
                    let rgba = c.car_as(vfs, &from, &m.car, &format!("WALT{n}/"))?;
                    c.model_texture(m.texture, &rgba);
                    c.count("textures", PICTURE_BYTES);
                    alternates.insert(key, n);
                    n
                }
            };
            scopes[i].push(WeaponModel::alternate(n).scope);
        }
    }
    // Models the game names and lacks, as the PC build reports them: those
    // hunts have the weapon without a view model.
    for f in c2_mods::resource_check::check_vfs(vfs).unwrap_or_default() {
        use c2_mods::resource_check::Severity;
        if f.kind == Kind::MissingModel
            && f.severity != Severity::Optional
            && f.owner.starts_with("weapon ")
        {
            eprintln!("  {f}");
        }
    }
    let mut info = String::new();
    if !alternates.is_empty() {
        for (i, key) in &bases {
            info += &format!("weapon_base.{i} = {key}\n");
        }
        for (key, n) in &alternates {
            info += &format!("weapon_alt.{n} = {key}\n");
        }
    }
    c.scope = "hunt".into();
    Ok(Cooked {
        info,
        scopes,
        alternates: alternates.len(),
    })
}

/// What [`verify`] found.
#[derive(Debug, Default)]
pub struct Verified {
    /// Weapon and hunt combinations looked at.
    pub contexts: usize,
    /// Combinations without a view model: (weapon, file) to the areas.
    pub absent: BTreeMap<(usize, String), BTreeSet<String>>,
    /// Entries the pack lists and can't give.
    pub broken: BTreeSet<String>,
}

/// Every weapon of every hunt `areas` offer, at each time of day with
/// nothing and everything picked, looked up as the 3DS does it.
pub fn verify(vfs: &Vfs, info: &PackInfo, rules: &Rules, areas: &[String]) -> Verified {
    let mut out = Verified::default();
    // Each model read once: whether it loads.
    let mut loads: BTreeMap<String, bool> = BTreeMap::new();
    for area in areas {
        for time in [TimeOfDay::Dusk, TimeOfDay::Day, TimeOfDay::Night] {
            for picked in [Bits::NONE, Bits::ALL] {
                let hunt = rules.hunt(area, time, picked);
                for (i, def) in hunt.res.weapons.iter().enumerate() {
                    let file = def.file.clone().unwrap_or_default();
                    if file.trim().is_empty() {
                        continue;
                    }
                    out.contexts += 1;
                    let model = info.weapon_model(i, &file);
                    let listed = info.weapon_bases.get(&i) == Some(&weapon_key(&file))
                        || info.weapon_alts.contains_key(&weapon_key(&file));
                    let ok = model.as_ref().is_some_and(|m| {
                        *loads.entry(m.car.clone()).or_insert_with(|| {
                            vfs.read(&m.car)
                                .is_ok_and(|d| c2_formats::car::parse(&d).is_ok())
                        }) && vfs.resolve(&m.texture).is_some()
                    });
                    if ok {
                        continue;
                    }
                    if listed {
                        let m = model.map_or_else(String::new, |m| m.car);
                        out.broken.insert(format!("weapon {i}: {file} ({m})"));
                    }
                    out.absent
                        .entry((i, file))
                        .or_default()
                        .insert(area.clone());
                }
            }
        }
    }
    out
}

/// [`verify`] for `--check`: says what it found; `false` when the pack
/// lists a model it can't give.
pub fn report(pack: &Path, vfs: &Vfs, rules: &Rules, areas: &[String]) -> Result<bool> {
    let info = PackInfo::parse(&String::from_utf8_lossy(&vfs.read("C2RS/INFO.TXT")?));
    let found = verify(vfs, &info, rules, areas);
    println!(
        "weapon models: {} weapon hunts, {} other models packed",
        found.contexts,
        info.weapon_alts.len()
    );
    for ((i, file), areas) in &found.absent {
        println!(
            "  NOTE: weapon {i} has no view model for {file} on {} ({} has none to give: the \
             game lacks it, or the pack predates per-hunt weapon models)",
            areas.iter().cloned().collect::<Vec<_>>().join(", "),
            pack.display()
        );
    }
    for b in &found.broken {
        println!("  MISSING: {b}");
    }
    Ok(found.broken.is_empty())
}
