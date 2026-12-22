//! The title page: the places of its buttons and which of them are
//! usable, and the survival modes, which start a hunt directly.

use super::{title_layout, Menu, TitleButton};
use crate::hunt::Setup;
use c2_core::game::SurvivalKind;
use c2_formats::bits::Bits;

impl Menu {
    /// APK-independent modes; Classic needs stock animal identities. None
    /// unless the pack offers survival, so the menus show none.
    /// The title page's buttons as drawn and tapped (`title_layout.rs`).
    pub(super) fn title_layout(&self) -> Vec<(TitleButton, [f32; 4])> {
        title_layout::title_layout(
            !self.survival_modes().is_empty(),
            self.settings.dhc_terminal,
            self.has_missions(),
        )
    }

    /// Whether a title button can be used: the trophy room only when the
    /// pack has its area.
    pub(super) fn title_enabled(&self, b: TitleButton) -> bool {
        b != TitleButton::Trophies || self.trophy_room
    }

    pub(super) fn survival_modes(&self) -> Vec<(SurvivalKind, &'static str)> {
        let mut v = Vec::new();
        if !self.survival_offered {
            return v;
        }
        if self.classic_survival {
            v.push((SurvivalKind::Classic, "CLASSIC"));
        }
        v.push((SurvivalKind::Modded, "MODDED"));
        v
    }

    /// Choosing a mode launches directly into the mobile survival arena:
    /// Mount Ravan with the shotgun, or in a standalone game its last area
    /// and third weapon (`c2_core::game::survival_area`, `survival_weapon`).
    pub(super) fn start_survival(&mut self, kind: SurvivalKind) -> Option<Setup> {
        let stems: Vec<&str> = self.areas.iter().map(|a| a.0.as_str()).collect();
        let Some(area) = c2_core::game::survival_area(&stems, self.classic_survival) else {
            self.message = Some("Survival needs an area".into());
            return None;
        };
        let named: Vec<(&str, &str)> = self.weapons.iter().map(|w| (w.name.as_str(), "")).collect();
        let Some(shotgun) = c2_core::game::survival_weapon(&named) else {
            self.message = Some("Survival needs a weapon".into());
            return None;
        };
        self.area = area;
        self.survival = Some(kind);
        self.observer = false;
        self.picked_weapons = Bits::bit(shotgun);
        self.picked_equip = Bits::NONE;
        self.extra_ammo = 0;
        self.roll_survival();
        match self.can_hunt() {
            Ok(()) => Some(self.setup()),
            Err(e) => {
                self.message = Some(e.into());
                None
            }
        }
    }
}
