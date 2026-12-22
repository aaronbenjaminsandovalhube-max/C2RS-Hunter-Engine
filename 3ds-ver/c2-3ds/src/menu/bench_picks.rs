//! The hunts the benchmark plays, picked through the setup menu as a player
//! would: the same lists, memory plan, island rules and survival roll, over
//! default settings and a new hunter. Nothing is read from the card's
//! settings or saves, and nothing is written.

use c2_core::dhc::Tab;
use c2_core::game::SurvivalKind;
use c2_vfs::Vfs;

use super::{unstick, Menu, MAX_PICKS};
use crate::hunt::{PackInfo, Setup};
use crate::rules::Rules;
use crate::settings::Settings;

/// A benchmark hunt and how many picks it holds.
pub struct BenchHunt {
    pub setup: Setup,
    pub animals: usize,
    pub weapons: usize,
}

impl Menu {
    /// The menu over default settings (and the pack's locks on them) and a
    /// new hunter, with points enough for any pick.
    pub fn bench(vfs: &Vfs, info: PackInfo) -> anyhow::Result<Self> {
        let rules = Rules::load(vfs)?;
        let inst = crate::instance_rules::load(vfs);
        let settings = crate::instance_rules::apply(
            Settings {
                test_points: true,
                dhc_terminal: false,
                ..Settings::default()
            },
            &inst,
        );
        let save = unstick(c2_core::profile::new_player("Benchmark", 0, 0), &rules.menu);
        Self::with(
            vfs,
            info,
            rules,
            inst,
            settings,
            save,
            c2_core::record::Record::default(),
        )
    }

    /// A day hunt on `area` (else the first) with as many weapons, then
    /// animals, as a hunt takes ([`MAX_PICKS`]), in menu order, skipping
    /// any that no longer fits in memory or the island bars.
    pub fn bench_hunt(&mut self, area: &str) -> Result<BenchHunt, &'static str> {
        self.area = self
            .areas
            .iter()
            .position(|a| a.0.eq_ignore_ascii_case(area))
            .unwrap_or(0);
        self.time = crate::instance_rules::get().allowed_time(1);
        self.observer = false;
        self.survival = None;
        for i in self.listed_weapons() {
            if self.picked_weapons.count() < MAX_PICKS as usize && self.island_allows(Tab::Arms, i)
            {
                self.picked_weapons.set(i);
                if !self.memory().fits {
                    self.picked_weapons.clear(i);
                }
            }
        }
        for i in self.listed_animals() {
            if self.picked_dinos.count() < MAX_PICKS as usize && self.island_allows(Tab::Targets, i)
            {
                self.picked_dinos.set(i);
                if !self.memory().fits {
                    self.picked_dinos.clear(i);
                }
            }
        }
        self.can_hunt()?;
        Ok(BenchHunt {
            setup: self.setup(),
            animals: self.picked_dinos.count(),
            weapons: self.picked_weapons.count(),
        })
    }

    /// The Modded survival, as the title page starts it, its animals drawn
    /// from `seed`.
    pub fn bench_survival(&mut self, seed: u32) -> Result<Setup, String> {
        self.fixed_seed = Some(seed);
        self.start_survival(SurvivalKind::Modded).ok_or_else(|| {
            self.message
                .clone()
                .unwrap_or_else(|| "no survival in this pack".into())
        })
    }
}
