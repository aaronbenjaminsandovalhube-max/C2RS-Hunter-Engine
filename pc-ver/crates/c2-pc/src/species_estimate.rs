//! `c2-pc mod estimate <GAME_DIR> [--hunts N]`: simulated encounter
//! estimates for the launcher (docs/SPECIES-VARIANTS.md D20, D51). Every map
//! of a built game, each time of day, with everything and with nothing
//! picked: `hunts` placements each, as a hunt places them (recipe cards and
//! the species registry applied, the skin stream from each seed), by the
//! loop `c2-parity spawns` uses (`c2_core::dino::estimate`). Written to
//! `SPECIES-ESTIMATES.TOML` beside the game's `HUNTDAT`.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Context as _, Result};
use c2_core::area::{Area, TimeOfDay};
use c2_core::dino::{DinoInfo, Species};
use c2_formats::bits::Bits;
use c2_formats::car::{self, Car};
use c2_formats::res_txt::{ResData, ResTxt};
use c2_mods::species::estimates::{Context, Estimates, Row, VERSION};

use crate::area_view::find_file;

/// The characters as `res` resolves them, each model read once (`cache`).
fn species(
    huntdat: &Path,
    res: &ResData,
    cache: &mut HashMap<String, Option<Car>>,
) -> Vec<Species> {
    let empty = Car {
        name_raw: [0; 32],
        mesh: Default::default(),
        animations: vec![],
        sounds: vec![],
        anim_sounds: None,
        trailing: Vec::new(),
    };
    res.characters
        .iter()
        .map(|d| {
            let info = DinoInfo::from_def(d);
            let car = cache
                .entry(info.file.to_ascii_lowercase())
                .or_insert_with(|| {
                    find_file(huntdat, &info.file)
                        .and_then(|p| std::fs::read(p).ok())
                        .and_then(|d| car::parse(&d).ok())
                });
            Species::new(info, car.as_ref().unwrap_or(&empty))
        })
        .collect()
}

pub fn run(game: &Path, hunts: u32) -> Result<()> {
    let huntdat = find_file(game, "HUNTDAT").context("no HUNTDAT")?;
    let areas_dir = find_file(&huntdat, "AREAS").context("no AREAS")?;
    let text = std::fs::read(find_file(&huntdat, "_RES.TXT").context("no _RES.TXT")?)?;
    let raw = ResTxt::parse(&String::from_utf8_lossy(&text))?;
    anyhow::ensure!(
        c2_formats::mee::is_dialect(&raw),
        "this game places animals the original way; estimates cover Modder's Edition-style games"
    );
    let roamers = crate::menu::roamer_slots(&huntdat, &raw);
    let registry = crate::species_play::active_registry(&huntdat);
    let cooked = registry
        .as_ref()
        .map(|p| crate::species_play::cooked_registry(&huntdat, p));
    // Each character's skin ID, for the launcher.
    let mut ids: HashMap<usize, String> = HashMap::new();
    for sp in registry
        .iter()
        .flat_map(|p| &p.sources)
        .flat_map(|s| &s.species)
    {
        for v in sp.morphs.iter().flat_map(|m| &m.variants) {
            ids.insert(v.index, v.id.0.clone());
        }
        for m in &sp.models {
            if let Some(i) = m.index {
                ids.insert(i, m.id.0.clone());
            }
        }
    }
    let mut cache = HashMap::new();
    let mut out = Estimates {
        version: VERSION,
        hunts,
        ..Default::default()
    };
    let mut names: Vec<String> = Vec::new();
    let mut columns: Vec<(Vec<u32>, Vec<u32>)> = Vec::new();
    for a in 1..=99u32 {
        let (Some(map_path), Some(rsc_path)) = (
            find_file(&areas_dir, &format!("AREA{a}.MAP")),
            find_file(&areas_dir, &format!("AREA{a}.RSC")),
        ) else {
            continue;
        };
        let (map_data, rsc_data) = (std::fs::read(&map_path)?, std::fs::read(rsc_path)?);
        println!("estimating map {a}");
        for t in [0u8, 1, 2] {
            let time = match t {
                0 => TimeOfDay::Dusk,
                2 => TimeOfDay::Night,
                _ => TimeOfDay::Day,
            };
            let area = Area::new(
                c2_formats::map::parse(&map_data)?,
                c2_formats::rsc::parse(&rsc_data)?,
                time,
            );
            for picked in [true, false] {
                let h = c2_formats::mee::Hunt {
                    area: Some(a),
                    time: t,
                    picked: if picked { Bits::ALL } else { Bits::NONE },
                };
                let m = c2_core::mee::read_hunt(&raw, &h, &roamers);
                let mut sp = species(&huntdat, &m.res, &mut cache);
                c2_core::mee::tune(&mut sp, &m.tables);
                crate::hunt_view::variants::load(&huntdat, &map_path, &mut sp)?;
                if let Some(reg) = &cooked {
                    c2_core::dino::registry::apply(&mut sp, reg, Some(a));
                }
                if names.len() < sp.len() {
                    names = sp.iter().map(|s| s.info.name.clone()).collect();
                }
                let t = c2_core::dino::estimate::tally(&area, sp, &m.tables, hunts);
                out.contexts.push(Context {
                    area: a,
                    time: h.time,
                    picked,
                });
                columns.push((t.present, t.total));
            }
        }
    }
    anyhow::ensure!(
        !out.contexts.is_empty(),
        "no maps in {}",
        areas_dir.display()
    );
    for (index, name) in names.iter().enumerate() {
        let cell = |c: &Vec<u32>| c.get(index).copied().unwrap_or(0);
        let present: Vec<u32> = columns.iter().map(|c| cell(&c.0)).collect();
        if present.iter().all(|&p| p == 0) {
            continue;
        }
        out.rows.push(Row {
            index,
            name: name.clone(),
            id: ids.get(&index).cloned(),
            present,
            total: columns.iter().map(|c| cell(&c.1)).collect(),
        });
    }
    out.write(game).map_err(anyhow::Error::msg)?;
    println!(
        "estimates: {} characters over {} contexts ({hunts} hunts each) in {}",
        out.rows.len(),
        out.contexts.len(),
        game.join(c2_mods::species::estimates::FILE).display()
    );
    Ok(())
}
