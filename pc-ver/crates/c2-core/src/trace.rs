//! Ray tests: `mathematics.cpp: TraceShot`, `TraceLook`, `TraceCheckPlane`,
//! `TraceModel`, `TraceCharacter`.

#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use crate::portable_math::FloatMath;
#[cfg(not(feature = "std"))]
#[allow(unused_imports)]
use alloc::{
    boxed::Box,
    collections::{BinaryHeap, VecDeque},
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};

use c2_formats::car::Car;
use c2_formats::map::MAP_SIZE;
use c2_formats::model::{face_flags, Face, Mesh, TEXTURE_WIDTH};

use crate::area::{cell_flags, idx, Area, NO_OBJECT};
use crate::dino::{pose, Character, Species};
use crate::{CELL, H_SCALE};

type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}
fn norm(a: V3) -> V3 {
    let l = len(a);
    if l > 0.0 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        a
    }
}

/// What a shot hit (`tres*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    Ground,
    Model,
    Water,
    /// A character; `mortal` = a vital-zone face (`sfMortal`).
    Character {
        index: usize,
        mortal: bool,
    },
}

/// A ray from `a` toward `b`; `b` shrinks to the nearest hit.
struct Ray {
    a: V3,
    b: V3,
    nv: V3,
}

impl Ray {
    fn new(a: V3, b: V3) -> Self {
        Self {
            a,
            b,
            nv: norm(sub(b, a)),
        }
    }

    /// `TraceCheckPlane`: does the segment cross triangle (a, b, c) closer
    /// than the current end point? Moves the end point there if so.
    fn check_plane(&mut self, a: V3, b: V3, c: V3) -> bool {
        let pnv = norm(cross(sub(b, a), sub(c, a)));
        let sa = dot(sub(self.a, a), pnv);
        let sb = dot(sub(self.b, a), pnv);
        if sa * sb > -1.0 {
            return false;
        }
        let scvn = dot(self.nv, pnv);
        if scvn == 0.0 {
            return false;
        }
        let k = (sa / scvn).abs();
        let hp = [
            self.a[0] + self.nv[0] * k,
            self.a[1] + self.nv[1] * k,
            self.a[2] + self.nv[2] * k,
        ];
        if dot(cross(sub(b, a), sub(hp, a)), pnv) < 0.0
            || dot(cross(sub(c, b), sub(hp, b)), pnv) < 0.0
            || dot(cross(sub(a, c), sub(hp, c)), pnv) < 0.0
        {
            return false;
        }
        if len(sub(hp, self.a)) < len(sub(self.b, self.a)) {
            self.b = hp;
            return true;
        }
        false
    }

    /// `PointToVectorD`: distance from `c` to the ray's line.
    fn dist_to(&self, c: V3) -> f32 {
        len(cross(self.nv, sub(c, self.a)))
    }

    /// Whether the ray's line passes over cell (x, z), seen from above.
    fn passes_over(&self, x: usize, z: usize) -> bool {
        let dx = (x as f32 + 0.5) * CELL - self.a[0];
        let dz = (z as f32 + 0.5) * CELL - self.a[2];
        let (nx, nz) = (self.nv[0], self.nv[2]);
        // A cell's corners are 0.71 of a cell from its middle.
        let within = 0.75 * CELL;
        let across = dx * nz - dz * nx;
        across * across <= within * within * (nx * nx + nz * nz)
    }

    /// Cells to test: the ray's bounding box plus a 2-cell margin.
    fn cells(&self) -> impl Iterator<Item = (usize, usize)> {
        cells_between(self.a, self.b)
    }
}

/// The cells of the bounding box of `a`-`b` plus a 2-cell margin, clipped to
/// the playable cells 2..=1010, row by row. Borrows nothing.
fn cells_between(a: V3, b: V3) -> impl Iterator<Item = (usize, usize)> {
    let ci = |v: f32| (v / CELL) as i32;
    let (x1, x2) = (ci(a[0]).min(ci(b[0])) - 2, ci(a[0]).max(ci(b[0])) + 2);
    let (z1, z2) = (ci(a[2]).min(ci(b[2])) - 2, ci(a[2]).max(ci(b[2])) + 2);
    (z1..=z2)
        .flat_map(move |z| (x1..=x2).map(move |x| (x, z)))
        .filter(|&(x, z)| (2..=1010).contains(&x) && (2..=1010).contains(&z))
        .map(|(x, z)| (x as usize, z as usize))
}

fn ground_v(area: &Area, x: usize, z: usize) -> V3 {
    [
        x as f32 * CELL,
        f32::from(area.map.height[idx(x.min(MAP_SIZE - 1), z.min(MAP_SIZE - 1))]) * H_SCALE,
        z as f32 * CELL,
    ]
}

/// The two ground triangles of a cell, split along `fmReverse`.
fn ground_tris(area: &Area, x: usize, z: usize) -> [[V3; 3]; 2] {
    let g = |dx, dz| ground_v(area, x + dx, z + dz);
    if area.map.flags[idx(x, z)] & cell_flags::REVERSE != 0 {
        [[g(0, 0), g(1, 0), g(0, 1)], [g(0, 1), g(1, 0), g(1, 1)]]
    } else {
        [[g(0, 0), g(1, 0), g(1, 1)], [g(0, 0), g(1, 1), g(0, 1)]]
    }
}

/// `TraceModel`: an RSC object's solid faces. Note the original rotates by
/// `(FMap >> 2) & 7` eighth-turns here although it renders with `& 3` quarter
/// turns; reproduced as-is.
fn trace_model(ray: &mut Ray, area: &Area, x: usize, z: usize, ob: usize) -> bool {
    let Some(o) = area.rsc.objects.get(ob) else {
        return false;
    };
    let i = idx(x, z);
    let base = [
        x as f32 * CELL + 128.0,
        f32::from(area.map.object_height[i]) * H_SCALE,
        z as f32 * CELL + 128.0,
    ];
    if ray.dist_to([base[0], base[1] + 700.0, base[2]]) > 1400.0 {
        return false;
    }
    let malp = f32::from((area.map.flags[i] >> 2) & 7) * 2.0 * core::f32::consts::PI / 8.0;
    let (sa, ca) = malp.sin_cos();
    let m = &o.model.mesh;
    let verts: Vec<V3> = m
        .vertices
        .iter()
        .map(|v| {
            let (vx, vy, vz) = (v.x * 2.0, v.y * 2.0, v.z * -2.0);
            [
                vx * ca + vz * sa + base[0],
                vy + base[1],
                vz * ca - vx * sa + base[2],
            ]
        })
        .collect();
    let mut hit = false;
    for f in &m.faces {
        if f.flags & (face_flags::OPACITY | face_flags::TRANSPARENT) != 0 {
            continue;
        }
        let g = |k: usize| verts.get(f.v[k] as usize).copied();
        if let (Some(a), Some(b), Some(c)) = (g(0), g(1), g(2)) {
            hit |= ray.check_plane(a, b, c);
        }
    }
    hit
}

/// `TraceShot`: nearest hit from `a` toward `b`. Returns the hit and the
/// point just in front of it (16 units back, 32 for characters).
pub fn trace_shot(
    area: &Area,
    chars: &[Character],
    species: &[Species],
    cars: &[Option<&Car>],
    a: V3,
    b: V3,
) -> Option<(Hit, V3)> {
    trace_shot_world(area, chars, species, cars, a, b, true)
}

/// [`trace_shot`]; with `world` false only animals stop the round, not the
/// ground, water or objects (Classic survival).
pub fn trace_shot_world(
    area: &Area,
    chars: &[Character],
    species: &[Species],
    cars: &[Option<&Car>],
    a: V3,
    b: V3,
    world: bool,
) -> Option<(Hit, V3)> {
    let mut ray = Ray::new(a, b);
    let mut res = None;
    let cells: Vec<_> = if world {
        ray.cells().collect()
    } else {
        Vec::new()
    };
    for (x, z) in cells {
        for t in ground_tris(area, x, z) {
            if ray.check_plane(t[0], t[1], t[2]) {
                res = Some(Hit::Ground);
            }
        }
        if area.map.flags[idx(x, z)] & cell_flags::WATER_ANY != 0 {
            if let Some(l) = area.water_level(x, z) {
                let w = |dx: usize, dz: usize| [(x + dx) as f32 * CELL, l, (z + dz) as f32 * CELL];
                if ray.check_plane(w(0, 0), w(1, 0), w(1, 1))
                    | ray.check_plane(w(0, 0), w(1, 1), w(0, 1))
                {
                    res = Some(Hit::Water);
                }
            }
        }
        let ob = area.map.objects[idx(x, z)];
        if ob != NO_OBJECT && trace_model(&mut ray, area, x, z, usize::from(ob)) {
            res = Some(Hit::Model);
        }
    }

    // TraceCharacter
    for (i, c) in chars.iter().enumerate() {
        if ray.dist_to(c.pos) > 1024.0 {
            continue;
        }
        let Some(car) = cars.get(c.ctype).copied().flatten() else {
            continue;
        };
        let rig = species.get(c.ctype).map(Species::rig).unwrap_or_default();
        let Some(verts) = pose::pose(c, car, rig) else {
            continue;
        };
        let al = -c.alpha + core::f32::consts::FRAC_PI_2;
        let (sa, ca) = al.sin_cos();
        let world: Vec<V3> = verts
            .iter()
            .map(|v| {
                [
                    v[0] * ca + v[2] * sa + c.pos[0],
                    v[1] + c.pos[1],
                    v[2] * ca - v[0] * sa + c.pos[2],
                ]
            })
            .collect();
        for f in &car.mesh.faces {
            if f.flags & (face_flags::OPACITY | face_flags::TRANSPARENT) != 0 {
                continue;
            }
            let g = |k: usize| world.get(f.v[k] as usize).copied();
            if let (Some(a), Some(b), Some(cc)) = (g(0), g(1), g(2)) {
                if ray.check_plane(a, b, cc) {
                    res = Some(Hit::Character {
                        index: i,
                        mortal: f.flags & face_flags::MORTAL != 0,
                    });
                }
            }
        }
    }

    let hit = res?;
    let back = if matches!(hit, Hit::Character { .. }) {
        32.0
    } else {
        16.0
    };
    Some((
        hit,
        [
            ray.b[0] - ray.nv[0] * back,
            ray.b[1] - ray.nv[1] * back,
            ray.b[2] - ray.nv[2] * back,
        ],
    ))
}

/// `TraceLook`: is the line from `a` to `b` blocked by terrain? Also counts
/// objects close to the line on the way (`ObjectsOnLook`, bigger ones count
/// twice) — cover that makes the hunter harder to see.
pub fn trace_look(area: &Area, a: V3, b: V3) -> (bool, i32) {
    let mut ray = Ray::new(a, b);
    let flat = norm([ray.nv[0], 0.0, ray.nv[2]]);
    let mut objects = 0;
    // A hit returns at once, so the end point stays `b` while walking. Cells
    // the line does not pass over cannot hold a ground hit (the hit point lies
    // on the line and inside the cell) nor an object within 180 units of it
    // (`passes_over` allows 0.75 cells = 192), so they are skipped; the order
    // of the others is unchanged, so the object count at a hit is too.
    for (x, z) in cells_between(a, b) {
        if !ray.passes_over(x, z) {
            continue;
        }
        for t in ground_tris(area, x, z) {
            if ray.check_plane(t[0], t[1], t[2]) {
                return (true, objects);
            }
        }
        let ob = area.map.objects[idx(x, z)];
        if ob == NO_OBJECT {
            continue;
        }
        let mut v = [x as f32 * CELL + 128.0, ray.b[1], z as f32 * CELL + 128.0];
        let s1 = -dot(sub(v, ray.b), ray.nv);
        v[1] = ray.a[1];
        let s2 = dot(sub(v, ray.a), ray.nv);
        let flat_ray = Ray {
            a: ray.a,
            b: ray.b,
            nv: flat,
        };
        if s1 > 0.0 && s2 > 0.0 && flat_ray.dist_to(v) < 180.0 {
            objects += 1;
            if area
                .rsc
                .objects
                .get(usize::from(ob))
                .is_some_and(|o| o.info.radius * 2 > 32)
            {
                objects += 1;
            }
        }
    }
    (false, objects)
}

/// Original bounding-box walk, kept as the equivalence reference.
#[cfg(test)]
fn trace_look_reference(area: &Area, a: V3, b: V3) -> (bool, i32) {
    let mut ray = Ray::new(a, b);
    let flat = norm([ray.nv[0], 0.0, ray.nv[2]]);
    let mut objects = 0;
    let cells: Vec<_> = ray.cells().collect();
    for (x, z) in cells {
        for t in ground_tris(area, x, z) {
            if ray.check_plane(t[0], t[1], t[2]) {
                return (true, objects);
            }
        }
        let ob = area.map.objects[idx(x, z)];
        if ob == NO_OBJECT {
            continue;
        }
        let mut v = [x as f32 * CELL + 128.0, ray.b[1], z as f32 * CELL + 128.0];
        let s1 = -dot(sub(v, ray.b), ray.nv);
        v[1] = ray.a[1];
        let s2 = dot(sub(v, ray.a), ray.nv);
        let flat_ray = Ray {
            a: ray.a,
            b: ray.b,
            nv: flat,
        };
        if s1 > 0.0 && s2 > 0.0 && flat_ray.dist_to(v) < 180.0 {
            objects += 1;
            if area
                .rsc
                .objects
                .get(usize::from(ob))
                .is_some_and(|o| o.info.radius * 2 > 32)
            {
                objects += 1;
            }
        }
    }
    (false, objects)
}

/// How many of the segments from `eye` to `ends` the ground or an object
/// stops, as a depth buffer would see it: objects turned as they are drawn
/// (not by [`trace_model`]'s eighth turns), cut-out faces solid only where
/// their texel is (the sun between leaves). Stands in for the depth samples
/// of `renderd3d.cpp: GetTraceK` (`crate::glare`).
pub fn sight_blocked(area: &Area, eye: [f32; 3], ends: &[[f32; 3]]) -> Vec<bool> {
    let mut rays: Vec<Ray> = ends.iter().map(|&b| Ray::new(eye, b)).collect();
    let mut blocked = vec![false; rays.len()];
    // One walk over the cells for all: the rays lie close together.
    let mut cells: Vec<(usize, usize)> = rays.iter().flat_map(Ray::cells).collect();
    cells.sort_unstable();
    cells.dedup();
    for (x, z) in cells {
        for (ray, hit) in rays.iter_mut().zip(&mut blocked) {
            if !*hit && ray.passes_over(x, z) {
                for t in ground_tris(area, x, z) {
                    *hit |= ray.check_plane(t[0], t[1], t[2]);
                }
            }
        }
        let ob = area.map.objects[idx(x, z)];
        if ob != NO_OBJECT {
            block_by_model(&mut rays, &mut blocked, area, x, z, usize::from(ob));
        }
    }
    blocked
}

/// [`sight_blocked`] against the object on cell (x, z).
fn block_by_model(
    rays: &mut [Ray],
    blocked: &mut [bool],
    area: &Area,
    x: usize,
    z: usize,
    ob: usize,
) {
    let Some(o) = area.rsc.objects.get(ob) else {
        return;
    };
    let i = idx(x, z);
    let base = [
        x as f32 * CELL + 128.0,
        f32::from(area.map.object_height[i]) * H_SCALE,
        z as f32 * CELL + 128.0,
    ];
    let m = &o.model.mesh;
    // The model's reach from its foot, doubled as it is drawn.
    let reach = 2.0
        * m.vertices
            .iter()
            .map(|v| len([v.x, v.y, v.z]))
            .fold(0.0, f32::max);
    if !rays
        .iter()
        .zip(blocked.iter())
        .any(|(r, &hit)| !hit && r.dist_to(base) <= reach)
    {
        return;
    }
    let turns = (area.map.flags[i] >> cell_flags::OBJ_DIR_SHIFT) & 3;
    let (sa, ca) = (f32::from(turns) * core::f32::consts::FRAC_PI_2).sin_cos();
    let verts: Vec<V3> = m
        .vertices
        .iter()
        .map(|v| {
            let (vx, vy, vz) = (v.x * 2.0, v.y * 2.0, v.z * -2.0);
            [
                vx * ca + vz * sa + base[0],
                vy + base[1],
                vz * ca - vx * sa + base[2],
            ]
        })
        .collect();
    for f in &m.faces {
        let g = |k: usize| verts.get(f.v[k] as usize).copied();
        let (Some(a), Some(b), Some(c)) = (g(0), g(1), g(2)) else {
            continue;
        };
        let cut_out = f.flags & (face_flags::OPACITY | face_flags::TRANSPARENT) != 0;
        for (ray, hit) in rays.iter_mut().zip(blocked.iter_mut()) {
            if *hit {
                continue;
            }
            let end = ray.b;
            if !ray.check_plane(a, b, c) {
                continue;
            }
            if cut_out && !solid_at(m, f, [a, b, c], ray.b) {
                // Through a hole: the ray goes on.
                ray.b = end;
            } else {
                *hit = true;
            }
        }
    }
}

/// Whether the face's texel at point `p` of the triangle is drawn (texel 0
/// is see-through).
fn solid_at(m: &Mesh, f: &Face, [a, b, c]: [V3; 3], p: V3) -> bool {
    let n = cross(sub(b, a), sub(c, a));
    let area = dot(n, n);
    if area <= 0.0 {
        return false;
    }
    let wb = dot(cross(sub(p, a), sub(c, a)), n) / area;
    let wc = dot(cross(sub(b, a), sub(p, a)), n) / area;
    let at = |t: [i32; 3]| {
        let t = t.map(|v| v as f32);
        t[0] + (t[1] - t[0]) * wb + (t[2] - t[0]) * wc
    };
    let u = (at(f.tu).max(0.0) as usize).min(TEXTURE_WIDTH - 1);
    let v = at(f.tv).max(0.0) as usize;
    m.texture
        .get(v * TEXTURE_WIDTH + u)
        .is_some_and(|&t| t & 0x7fff != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shot_hits_flat_ground() {
        let area = Area::flat(10);
        let (hit, p) = trace_shot(
            &area,
            &[],
            &[],
            &[],
            [500.0 * 256.0, 2000.0, 500.0 * 256.0],
            [503.0 * 256.0, 0.0, 500.0 * 256.0],
        )
        .expect("hit");
        assert_eq!(hit, Hit::Ground);
        assert!((p[1] - 640.0).abs() < 20.0, "{p:?}");
    }

    #[test]
    fn shot_into_the_sky_misses() {
        let area = Area::flat(10);
        assert!(trace_shot(
            &area,
            &[],
            &[],
            &[],
            [500.0 * 256.0, 2000.0, 500.0 * 256.0],
            [510.0 * 256.0, 4000.0, 500.0 * 256.0]
        )
        .is_none());
    }

    #[test]
    fn look_is_blocked_by_a_hill() {
        let mut area = Area::flat(10);
        for z in 495..505 {
            area.map.height[idx(500, z)] = 200;
        }
        let a = [495.0 * 256.0, 900.0, 500.0 * 256.0];
        let b = [505.0 * 256.0, 900.0, 500.0 * 256.0];
        assert!(trace_look(&area, a, b).0);
        let c = [495.0 * 256.0, 900.0, 490.0 * 256.0];
        assert!(!trace_look(&area, a, c).0);
    }

    /// An area with one object, a square wall of side 1024 facing along x,
    /// on cell (503, 500). Its texture is one texel row, `texel` everywhere.
    fn walled(flags: u16, texel: u16) -> Area {
        use c2_formats::model::{StaticModel, Vertex};
        use c2_formats::rsc::{Object, ObjectInfo};
        let mut area = Area::flat(0);
        let v = |y: f32, z: f32| Vertex {
            x: 0.0,
            y,
            z,
            owner: 0,
            hide: 0,
        };
        let face = |v: [i32; 3]| Face {
            v,
            tu: [0, 8, 0],
            tv: [0, 0, 0],
            flags,
            dmask: 0,
            distant: 0,
            next: 0,
            group: 0,
            reserved: [0; 12],
        };
        area.rsc.objects.push(Object {
            info: ObjectInfo {
                radius: 512,
                y_lo: 0,
                y_hi: 1024,
                line_length: 0,
                line_intensity: 0,
                circle_radius: 0,
                circle_intensity: 0,
                flags: 0,
                grass_radius: 0,
                default_light: 0,
                last_ani_time: 0,
                bound_r: 512.0,
                reserved: [0; 16],
            },
            model: StaticModel {
                mesh: Mesh {
                    vertices: vec![
                        v(0.0, -256.0),
                        v(512.0, -256.0),
                        v(512.0, 256.0),
                        v(0.0, 256.0),
                    ],
                    faces: vec![face([0, 1, 2]), face([0, 2, 3])],
                    texture: vec![texel; TEXTURE_WIDTH],
                },
                bones: vec![],
            },
            sprite: vec![],
            animation: None,
        });
        area.map.objects[idx(503, 500)] = 0;
        area
    }

    /// Level segments along x: through the wall's place, and far to one side.
    fn past_the_wall(area: &Area) -> Vec<bool> {
        let at = |x: f32, z: f32| [x * CELL, 500.0, z * CELL];
        let eye = at(500.0, 500.5);
        sight_blocked(area, eye, &[at(510.0, 500.5), at(510.0, 510.0)])
    }

    #[test]
    fn sight_is_blocked_by_an_object() {
        assert_eq!(past_the_wall(&walled(0, 0x7fff)), [true, false]);
    }

    #[test]
    fn sight_passes_a_cut_out_hole_but_not_its_solid_texels() {
        let flags = face_flags::OPACITY;
        assert_eq!(past_the_wall(&walled(flags, 0)), [false, false]);
        assert_eq!(past_the_wall(&walled(flags, 0x7fff)), [true, false]);
        // A face not flagged cut-out is solid whatever its texels.
        assert_eq!(past_the_wall(&walled(0, 0)), [true, false]);
    }

    #[test]
    fn sight_is_blocked_by_a_hill() {
        let mut area = Area::flat(10);
        for z in 495..505 {
            area.map.height[idx(500, z)] = 200;
        }
        let a = [495.0 * CELL, 900.0, 500.0 * CELL];
        let over = [505.0 * CELL, 30_000.0, 500.0 * CELL];
        let into = [505.0 * CELL, 900.0, 500.0 * CELL];
        assert_eq!(sight_blocked(&area, a, &[over, into]), [false, true]);
    }

    /// `trace_look` visits only the cells the ray crosses; it must agree with
    /// the original bounding-box walk on blocked flag and object count.
    #[test]
    fn look_matches_the_bounding_box_walk() {
        use crate::rng::MsRand;
        let mut area = walled(0, 0x7fff);
        let mut rng = MsRand::new(7);
        // Steep, jagged ground and scattered objects around two regions: the
        // middle and a corner of the map, with mixed triangle splits.
        for (cx, cz) in [(500usize, 500usize), (1000, 8)] {
            for z in cz.saturating_sub(40)..(cz + 40).min(1024) {
                for x in cx.saturating_sub(40)..(cx + 40).min(1024) {
                    let i = idx(x, z);
                    area.map.height[i] = (rng.r_rand(40) * 3) as u8;
                    area.map.flags[i] = if rng.r_rand(1) == 0 {
                        cell_flags::REVERSE
                    } else {
                        0
                    };
                    if rng.r_rand(30) == 0 {
                        area.map.objects[i] = 0;
                    }
                }
            }
        }
        let pt = |rng: &mut MsRand, cx: i32, cz: i32, r: i32| -> V3 {
            let c = |c: i32, rng: &mut MsRand| {
                (c + rng.r_rand(2 * r) - r).clamp(0, 1023) as f32 * CELL + rng.r_rand(255) as f32
            };
            let x = c(cx, rng);
            [x, rng.r_rand(900) as f32 - 100.0, c(cz, rng)]
        };
        let mut checked = 0;
        let mut blocked = 0;
        for (cx, cz, r) in [
            (500, 500, 40),
            (1000, 8, 30),
            (3, 1020, 6),
            (1010, 1010, 25),
        ] {
            for n in 0..2500 {
                let a = pt(&mut rng, cx, cz, r);
                let mut b = pt(&mut rng, cx, cz, r);
                match n % 5 {
                    0 => b[2] = a[2],
                    1 => b[0] = a[0],
                    2 => {
                        let d = b[0] - a[0];
                        b[2] = a[2] + d;
                    }
                    3 => b[1] = a[1],
                    _ => {}
                }
                let want = trace_look_reference(&area, a, b);
                assert_eq!(trace_look(&area, a, b), want, "{a:?} -> {b:?}");
                checked += 1;
                blocked += usize::from(want.0);
            }
        }
        assert!(checked > 0 && blocked > 100 && blocked < checked);
    }
}
