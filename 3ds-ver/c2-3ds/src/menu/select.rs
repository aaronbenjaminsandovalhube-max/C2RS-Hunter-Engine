//! The setup grids' selection: the picks and the gear, what an area's
//! island rules allow, each step's grid on its page, and the time and
//! gear cells.

use super::{
    band, by_item, gear_items, paged, Bands, Cell, Menu, Paged, Pick, Step, ANIMAL_BANDS,
    AREA_BANDS, GEAR_BANDS, MAX_PICKS,
};
use c2_vfs::Vfs;

impl Menu {
    /// Keeps the accessory choice in the save, as the original does.
    pub(super) fn store_equipment(&mut self) {
        let e = self.picked_equip;
        let o = &mut self.save.options;
        o.camo = i32::from(e.has(0));
        o.radar = i32::from(e.has(1));
        o.scent = i32::from(e.has(2));
        if self.save.options == self.on_disk.1 {
            return;
        }
        // What can't be written waits (`save`), and the notice says so.
        crate::save::store(&self.save);
        self.on_disk.1 = self.save.options;
    }

    pub(super) fn roamer_picked(&self) -> bool {
        self.dinos
            .iter()
            .enumerate()
            .any(|(i, d)| matches!(d.0, Pick::Roamer(_)) && self.picked_dinos.has(i))
    }

    /// "Native to Area 2, Area 3" (picked, it comes on any map).
    pub(super) fn roam_text(&self, i: usize) -> String {
        let names: Vec<String> = self
            .roams
            .get(&i)
            .map(|v| {
                v.iter()
                    .filter_map(|&a| self.areas.get(a))
                    .map(|a| a.1.name.clone())
                    .collect()
            })
            .unwrap_or_default();
        if names.is_empty() {
            "roams; comes when picked".into()
        } else {
            format!("native to {}", names.join(", "))
        }
    }

    /// Toggles bit `i` of `mask` unless that costs more than is left.
    pub(super) fn toggle(&mut self, which: Step, i: usize, gear: bool) -> String {
        if which == Step::Animals {
            if let Some((Pick::Roamer(r), item)) = self.dinos.get(i) {
                let text = format!("{}  {}", item.name, self.roam_text(r.char));
                self.toggle_bit(which, i, gear);
                return text;
            }
        }
        self.toggle_bit(which, i, gear)
    }

    fn toggle_bit(&mut self, which: Step, i: usize, gear: bool) -> String {
        let (name, price) = match (which, gear) {
            (Step::Animals, _) => (self.dinos[i].1.name.clone(), self.dinos[i].1.price),
            (_, false) => (self.weapons[i].name.clone(), self.weapons[i].price),
            (_, true) => (self.equip[i].name.clone(), self.equip[i].price),
        };
        // The area's island rules (`_DHC.TXT`): a barred item can't be
        // picked; one picked elsewhere can still be dropped.
        if !self.island_offers(which, i, gear) {
            self.message = Some("Not allowed on this island".into());
            return format!("{name}  {price} pts");
        }
        let mask = match (which, gear) {
            (Step::Animals, _) => &mut self.picked_dinos,
            (_, false) => &mut self.picked_weapons,
            (_, true) => &mut self.picked_equip,
        };
        mask.toggle(i);
        let on = mask.has(i);
        let counted = which == Step::Animals || !gear;
        if on && counted && mask.count() > MAX_PICKS as usize {
            mask.toggle(i);
            let what = if which == Step::Animals {
                "animals"
            } else {
                "weapons"
            };
            self.message = Some(format!("{MAX_PICKS} {what} at most"));
            return format!("{name}  {price} pts");
        }
        if on && self.remaining() < 0 {
            let mask = match (which, gear) {
                (Step::Animals, _) => &mut self.picked_dinos,
                (_, false) => &mut self.picked_weapons,
                (_, true) => &mut self.picked_equip,
            };
            mask.toggle(i);
            self.message = Some("Not enough points".into());
        }
        format!("{name}  {price} pts")
    }

    /// Whether item `i` may be picked (or is picked already) on the area:
    /// the island rules, which a survival doesn't have.
    pub(super) fn island_offers(&self, which: Step, i: usize, gear: bool) -> bool {
        use c2_core::dhc::Tab;
        let (tab, on) = match (which, gear) {
            (Step::Animals, _) => (Tab::Targets, self.picked_dinos.has(i)),
            (_, false) => (Tab::Arms, self.picked_weapons.has(i)),
            (_, true) => (Tab::Gear, self.picked_equip.has(i)),
        };
        on || self.survival.is_some() || self.island_allows(tab, i)
    }

    pub(super) fn area_cells(&self) -> Vec<Cell> {
        self.grid_of(Step::Area).cells
    }

    /// The grid on `step`, on its page.
    pub(super) fn grid_of(&self, step: Step) -> Paged {
        let page = match self.page {
            (s, p) if s == step => Some(p),
            _ => None,
        };
        let picked = if step == Step::Area { self.area } else { 0 };
        let lay = |n: usize, bands: &Bands, bottom: f32| {
            let (cols, r) = band(bands, n);
            paged(n, cols, r, bottom, page, picked)
        };
        // A grid over the items listed, its cells by item index.
        let over = |shown: &[usize], items: usize, bands: &Bands, bottom: f32| {
            let g = lay(shown.len(), bands, bottom);
            Paged {
                cells: by_item(shown, &g.cells, items),
                ..g
            }
        };
        match step {
            Step::Area => lay(self.areas.len(), AREA_BANDS, 162.0),
            Step::Animals => {
                let shown = self.listed_animals();
                over(&shown, self.dinos.len(), ANIMAL_BANDS, 210.0)
            }
            Step::Gear => {
                let (nw, ne) = (self.weapons.len(), self.equip.len());
                let shown = gear_items(&self.listed_weapons(), nw, ne);
                over(&shown, nw + ne + 1, GEAR_BANDS, 162.0)
            }
            _ => paged(0, 1, 1.0, 1.0, None, 0),
        }
    }

    /// The menu pictures this screen shows loaded, the others let go: the
    /// grid page's, and the picked area's (the top screen's).
    pub fn sync_pics(&mut self, vfs: &Vfs) {
        if self.terminal_active() {
            self.term_sync(vfs);
            return;
        }
        if self.guide_active() {
            self.guide_sync(vfs);
            return;
        }
        if self.missions_active() {
            self.missions_sync(vfs);
            return;
        }
        let shown = |m: &Self, step: Step| {
            if m.step == step {
                m.grid_of(step).cells
            } else {
                Vec::new()
            }
        };
        let areas = shown(self, Step::Area);
        let dinos = shown(self, Step::Animals);
        let gear = shown(self, Step::Gear);
        let on = |cells: &[Cell], i: usize| cells.get(i).is_some_and(|c| c.2 > 0.0);
        let picked = self.area;
        for (i, a) in self.areas.iter_mut().enumerate() {
            a.1.want_pic(vfs, i == picked || on(&areas, i));
        }
        for (i, d) in self.dinos.iter_mut().enumerate() {
            d.1.want_pic(vfs, on(&dinos, i));
        }
        let nw = self.weapons.len();
        for (i, w) in self.weapons.iter_mut().enumerate() {
            w.want_pic(vfs, on(&gear, i));
        }
        for (i, e) in self.equip.iter_mut().enumerate() {
            e.want_pic(vfs, on(&gear, nw + i));
        }
    }

    /// Another page of this step's grid (`d` -1 or +1), if it has pages.
    pub fn flip_page(&mut self, d: i32) {
        if self.shadow_ask {
            return;
        }
        if self.step == Step::Settings {
            self.settings_tab = (self.settings_tab as i32 + d).rem_euclid(3) as usize;
            self.clear_armed = false;
            return;
        }
        let g = self.grid_of(self.step);
        if g.pages < 2 {
            return;
        }
        let p = (g.page as i32 + d).rem_euclid(g.pages as i32) as usize;
        self.page = (self.step, p);
    }

    pub(super) fn time_cells() -> [Cell; 3] {
        [
            (116.0, 176.0, 16.0),
            (160.0, 176.0, 16.0),
            (204.0, 176.0, 16.0),
        ]
    }

    /// Smaller hexagons when there are many animals (add-ons), in pages
    /// past 70.
    pub(super) fn dino_cells(&self) -> Vec<Cell> {
        self.grid_of(Step::Animals).cells
    }

    /// Weapons, accessories, extra ammo.
    pub(super) fn gear_cells(&self) -> Vec<Cell> {
        self.grid_of(Step::Gear).cells
    }
}
