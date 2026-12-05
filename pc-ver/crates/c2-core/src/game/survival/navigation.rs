//! Reachable terrain, for fitting a survival arena to a map.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
use alloc::{vec, vec::Vec};

use crate::area::Area;

/// Height steps (the map's, 64 units each) a fenced wave animal may stand
/// above the lowest way between its spawn box and the hunter.
const FENCE_MARGIN: u8 = 4;
/// Cells around the hunter and the spawn box the fence covers.
const FENCE_PAD: i32 = 40;

/// The ground between a survival's spawn box and the hunter: the cells
/// reachable from him without climbing more than [`FENCE_MARGIN`] above the
/// highest point of the lowest way to the box (a ravine's floor, not its
/// walls), so the waves come straight on (the owner's ask). Outside its
/// window, nothing.
#[derive(Debug, Clone)]
pub(super) struct Fence {
    x0: i32,
    z0: i32,
    w: i32,
    ok: Vec<bool>,
}

impl Fence {
    pub(super) fn new(area: &Area, hunter: (i32, i32), spawn: [f32; 4]) -> Self {
        let cell = |v: f32| (v / 256.0) as i32;
        let (sx0, sx1) = (cell(spawn[0] - spawn[2]), cell(spawn[0] + spawn[2]));
        let (sz0, sz1) = (cell(spawn[1] - spawn[3]), cell(spawn[1] + spawn[3]));
        let x0 = (hunter.0.min(sx0) - FENCE_PAD).max(4);
        let z0 = (hunter.1.min(sz0) - FENCE_PAD).max(4);
        let x1 = (hunter.0.max(sx1) + FENCE_PAD).min(1019);
        let z1 = (hunter.1.max(sz1) + FENCE_PAD).min(1019);
        let (w, h) = (x1 - x0 + 1, z1 - z0 + 1);
        let at = |x: i32, z: i32| ((z - z0) * w + (x - x0)) as usize;
        let height = |x: i32, z: i32| area.map.height[crate::area::idx(x as usize, z as usize)];
        // The lowest-ceiling way from the hunter to every cell (minimax).
        let mut top = vec![u8::MAX; (w * h) as usize];
        let mut heap = alloc::collections::BinaryHeap::new();
        let start = (hunter.0.clamp(x0, x1), hunter.1.clamp(z0, z1));
        top[at(start.0, start.1)] = height(start.0, start.1);
        heap.push(core::cmp::Reverse((
            top[at(start.0, start.1)],
            start.0,
            start.1,
        )));
        while let Some(core::cmp::Reverse((t, x, z))) = heap.pop() {
            if t > top[at(x, z)] {
                continue;
            }
            for (dx, dz) in AROUND {
                let (nx, nz) = (x + dx, z + dz);
                if nx < x0 || nz < z0 || nx > x1 || nz > z1 {
                    continue;
                }
                let nt = t.max(height(nx, nz));
                if nt < top[at(nx, nz)] {
                    top[at(nx, nz)] = nt;
                    heap.push(core::cmp::Reverse((nt, nx, nz)));
                }
            }
        }
        let centre = (cell(spawn[0]).clamp(x0, x1), cell(spawn[1]).clamp(z0, z1));
        let limit = top[at(centre.0, centre.1)].saturating_add(FENCE_MARGIN);
        Self {
            x0,
            z0,
            w,
            ok: top.iter().map(|&t| t <= limit).collect(),
        }
    }

    /// Whether cell (`x`, `z`) is in.
    pub(super) fn allows(&self, x: i32, z: i32) -> bool {
        let (i, j) = (x - self.x0, z - self.z0);
        (0..self.w).contains(&i)
            && j >= 0
            && self
                .ok
                .get((j * self.w + i) as usize)
                .copied()
                .unwrap_or(false)
    }
}

/// Cells of the window a [`Flow`] covers (a side).
const FLOW_W: i32 = 192;
/// The slopes a way takes: this share of the steepest an animal can climb
/// (`slope_too_steep`), so the way keeps off ground it barely holds on
/// (owner, 2026-11-01: waves climbed the ravine's sides and stuck).
const FLOW_SLOPE: f32 = 0.8;
const AROUND: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// Steps (cells) from each cell of a window to the hunter's, over ground an
/// animal can walk (no water, no steeper than `CheckPlaceCollision`
/// allows): the AIs only steer around what is just ahead, so a ridge
/// between a wave and the hunter would hold it up for good.
#[derive(Debug, Clone, Default)]
pub(super) struct Flow {
    /// The window's first cell.
    x0: i32,
    z0: i32,
    w: i32,
    h: i32,
    dist: Vec<u16>,
}

impl Flow {
    pub(super) fn new(area: &Area, (hx, hz): (i32, i32), fence: Option<&Fence>) -> Self {
        // Boxed survival needs the whole corridor, even when the box is
        // outside the usual hunter-centred window. The fence bounds it.
        let (x0, z0, w, height) = fence
            .map_or((hx - FLOW_W / 2, hz - FLOW_W / 2, FLOW_W, FLOW_W), |f| {
                (f.x0, f.z0, f.w, f.ok.len() as i32 / f.w)
            });
        let n = (w * height) as usize;
        let inside = |x: i32, z: i32| (4..1020).contains(&x) && (4..1020).contains(&z);
        let at = |x: i32, z: i32| ((z - z0) * w + (x - x0)) as usize;
        let mut h = vec![f32::NAN; n];
        for z in z0..z0 + height {
            for x in x0..x0 + w {
                if !inside(x, z) {
                    continue;
                }
                let wet = area.map.flags[crate::area::idx(x as usize, z as usize)]
                    & crate::area::cell_flags::WATER
                    != 0;
                if !wet && fence.is_none_or(|f| f.allows(x, z)) {
                    let (wx, wz) = (x as f32 * 256.0 + 128.0, z as f32 * 256.0 + 128.0);
                    let y = area.land_height(wx, wz);
                    // Match movement's local slope probes. An average across
                    // neighbouring cell centres can hide a steep triangle.
                    let safe = [(-64.0, -64.0), (64.0, -64.0), (-64.0, 64.0), (64.0, 64.0)]
                        .into_iter()
                        .all(|(dx, dz)| {
                            (area.land_height(wx + dx, wz + dz) - y).abs() <= 100.0 * FLOW_SLOPE
                        });
                    if safe {
                        h[at(x, z)] = y;
                    }
                }
            }
        }
        let mut dist = vec![u16::MAX; n];
        let mut queue = alloc::collections::VecDeque::new();
        if inside(hx, hz) && (x0..x0 + w).contains(&hx) && (z0..z0 + height).contains(&hz) {
            dist[at(hx, hz)] = 0;
            queue.push_back((hx, hz));
        }
        while let Some((x, z)) = queue.pop_front() {
            let (d, hh) = (dist[at(x, z)], h[at(x, z)]);
            for (dx, dz) in AROUND {
                let (nx, nz) = (x + dx, z + dz);
                if nx < x0 || nz < z0 || nx >= x0 + w || nz >= z0 + height {
                    continue;
                }
                let j = at(nx, nz);
                // 100 up per 64 across, as `slope_too_steep`; the start
                // (the hunter's cell) may be anything.
                let run = if dx != 0 && dz != 0 { 362.0 } else { 256.0 };
                let steep = d > 0 && (h[j] - hh).abs() > run * 100.0 / 64.0 * FLOW_SLOPE;
                let corner = dx != 0 && dz != 0 && (h[at(nx, z)].is_nan() || h[at(x, nz)].is_nan());
                if dist[j] == u16::MAX && !h[j].is_nan() && !steep && !corner {
                    dist[j] = d + 1;
                    queue.push_back((nx, nz));
                }
            }
        }
        Self {
            x0,
            z0,
            w,
            h: height,
            dist,
        }
    }

    pub(super) fn get(&self, x: i32, z: i32) -> u16 {
        let (i, j) = (x - self.x0, z - self.z0);
        if (0..self.w).contains(&i) && (0..self.h).contains(&j) {
            self.dist[(j * self.w + i) as usize]
        } else {
            u16::MAX
        }
    }
}

#[cfg(test)]
mod flow_tests {
    use super::Flow;
    use crate::area::Area;

    /// A flat area with a wall (cells x 500..=504, z below 560) between
    /// the hunter (480, 500) and the cells east of it.
    fn walled() -> Area {
        let mut a = Area::flat(10);
        for z in 0..560 {
            for x in 500..=504 {
                a.map.height[crate::area::idx(x, z)] = 250;
            }
        }
        a
    }

    #[test]
    fn open_ground_is_reached_and_a_wall_is_walked_round() {
        let open = Flow::new(&Area::flat(10), (480, 500), None);
        assert_ne!(open.get(530, 500), u16::MAX);
        let f = Flow::new(&walled(), (480, 500), None);
        // The wall itself has no way; the ground beyond it has, round its end.
        assert_eq!(f.get(502, 500), u16::MAX);
        assert!(f.get(530, 500) > open.get(530, 500));
    }

    #[test]
    fn a_steep_triangle_has_no_way() {
        let mut area = Area::flat(10);
        area.map.height[crate::area::idx(510, 510)] = 30;
        let f = Flow::new(&area, (500, 500), None);
        assert_eq!(f.get(510, 510), u16::MAX);
    }
}
