//! A hunt without a window, for the headless runners and tests (script
//! conformance, the simulation's golden hash): built from a game folder, no
//! GPU, no scripts, no network.

use std::path::Path;

use anyhow::{Context, Result};
use c2_core::dino::{Herd, PlaceOptions};
use c2_core::game::{Hunt, HuntOptions, Weapons};
use c2_core::player::Player;
use c2_core::rng::MsRand;
use c2_formats::bits::Bits;

/// A hunt without a window: the game's first map, its own animals placed
/// for the first species of the hunt menu, the first weapon.
pub struct HeadlessHunt {
    pub area_name: String,
    pub game: c2_regress::game::Game,
    pub hunt: Hunt,
}

impl HeadlessHunt {
    pub fn load(game_dir: &Path, seed: u32) -> Result<Self> {
        let area_name = first_area(game_dir).context("the game has no HUNTDAT/AREAS/AREA*.MAP")?;
        let game = c2_regress::game::Game::load(game_dir, &area_name)?;
        let area = &game.area;
        let mut rng = MsRand::new(seed);
        let cell = area
            .landings
            .get(seed as usize % area.landings.len().max(1))
            .copied()
            .unwrap_or((512, 512));
        let player = Player::new(area, cell);
        let mut targets = Bits::NONE;
        if let Some(first) = game.species.iter().map(|s| s.info.ai).find(|&ai| ai >= 10) {
            targets.set(first as usize);
        }
        let mut herd = Herd {
            species: game.species.clone(),
            ..Default::default()
        };
        herd.place(
            area,
            (player.x, player.z),
            &mut rng,
            PlaceOptions {
                density: 128,
                opt_agres: 128,
                targets,
                max_ambient: None,
            },
        );
        let infos = game.weapons.iter().map(|w| w.info.clone()).collect();
        let anims = game.weapons.iter().map(|w| w.anims).collect();
        let weapons = Weapons::new(infos, anims, Bits::first(1), false);
        let opts = HuntOptions {
            targets,
            ..Default::default()
        };
        let room = c2_core::profile::new_player("script-test", 0, 0);
        let mut hunt = Hunt::new(area, player, herd, weapons, rng, opts, room);
        hunt.area_no = c2_formats::mee::area_of(&area_name).map_or(0, |n| n as i32);
        Ok(Self {
            area_name,
            game,
            hunt,
        })
    }
}

/// `AREA1`, or the game's first `AREA*.MAP` by name.
fn first_area(game_dir: &Path) -> Option<String> {
    let areas = crate::area_view::find_file(game_dir, "HUNTDAT/AREAS")?;
    let mut names: Vec<String> = std::fs::read_dir(areas)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let ext = p.extension()?.to_string_lossy().to_ascii_uppercase();
            let stem = p.file_stem()?.to_string_lossy().to_ascii_uppercase();
            (ext == "MAP" && stem.starts_with("AREA")).then_some(stem)
        })
        .collect();
    names.sort_by_key(|n| (n.len(), n.clone()));
    names.into_iter().next()
}

#[cfg(test)]
mod golden;
#[cfg(test)]
mod golden_rich;
