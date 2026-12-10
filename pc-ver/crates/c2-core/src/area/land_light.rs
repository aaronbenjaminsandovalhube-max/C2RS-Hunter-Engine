//! The light under a point, interpolated between cells, and the weapon in
//! hand lit by it.

use c2_formats::map::MAP_SIZE;

use super::{idx, Area};

impl Area {
    /// `Game.cpp: GetLandLt`: the light at world (x, z), 0..255, bilinear
    /// between the four cells around it. [`Area::ground_light`]
    /// (`GetLandLt2`) reads every other cell instead.
    pub fn land_light(&self, x: f32, z: f32) -> f32 {
        let max = MAP_SIZE - 1;
        let at = |cx: usize, cy: usize| self.light_at(idx(cx.min(max), cy.min(max)));
        // The original truncates to whole world units first.
        let (xi, zi) = (x.max(0.0) as usize, z.max(0.0) as usize);
        let (cx, cy) = ((xi / 256).min(max), (zi / 256).min(max));
        let (dx, dy) = ((xi % 256) as f32, (zi % 256) as f32);
        let (h1, h2, h3, h4) = (
            at(cx, cy),
            at(cx + 1, cy),
            at(cx + 1, cy + 1),
            at(cx, cy + 1),
        );
        ((h1 * (256.0 - dx) + h2 * dx) * (256.0 - dy) + (h4 * (256.0 - dx) + h3 * dx) * dy)
            / 256.0
            / 256.0
    }

    /// The brightness of the weapon held at world (x, z), 0..1:
    /// `Hunt2.cpp: DrawPostObjects`'s `wpnlight`, a whole number of 255ths.
    pub fn weapon_light(&self, x: f32, z: f32) -> f32 {
        f32::from((96.0 + self.land_light(x, z) / 4.0) as u8) / 255.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cells (4, 6), (5, 6), (5, 7) and (4, 7) lit 40, 80, 200 and 120.
    fn four_cells() -> Area {
        let mut a = Area::flat(0);
        let day = &mut a.map.light[a.time as usize];
        for (x, y, l) in [(4, 6, 40), (5, 6, 80), (5, 7, 200), (4, 7, 120)] {
            day[idx(x, y)] = l;
        }
        a
    }

    #[test]
    fn land_light_blends_the_four_cells_around_a_point() {
        let a = four_cells();
        let at = |dx: f32, dz: f32| a.land_light(4.0 * 256.0 + dx, 6.0 * 256.0 + dz);
        assert_eq!(at(0.0, 0.0), 40.0, "on a corner, that cell");
        assert_eq!(at(128.0, 0.0), 60.0, "along x");
        assert_eq!(at(0.0, 128.0), 80.0, "along z");
        assert_eq!(at(128.0, 128.0), 110.0, "the mean in the middle");
        // (40 * 192 + 80 * 64) * 0.25 + (120 * 192 + 200 * 64) * 0.75, /256.
        assert_eq!(at(64.0, 192.0), 117.5);
        assert_eq!(at(128.9, 0.0), at(128.0, 0.0), "whole world units");
        // No jump on crossing into the next cell.
        assert!((at(255.0, 0.0) - at(256.0, 0.0)).abs() < 1.0);
    }

    #[test]
    fn land_light_holds_the_edge_cells_outside_the_map() {
        let mut a = Area::flat(0);
        let day = &mut a.map.light[a.time as usize];
        day[idx(0, 0)] = 10;
        day[idx(MAP_SIZE - 1, MAP_SIZE - 1)] = 90;
        assert_eq!(a.land_light(-500.0, -500.0), 10.0);
        let far = MAP_SIZE as f32 * 256.0 + 1000.0;
        assert_eq!(a.land_light(far, far), 90.0);
    }

    #[test]
    fn the_weapon_is_lit_96_plus_a_quarter_of_the_ground() {
        let a = four_cells();
        let (x, z) = (4.0 * 256.0, 6.0 * 256.0);
        assert_eq!(a.weapon_light(x, z), 106.0 / 255.0);
        // 117.5 / 4 = 29.375: a whole number, as the original's int.
        assert_eq!(a.weapon_light(x + 64.0, z + 192.0), 125.0 / 255.0);
    }
}
