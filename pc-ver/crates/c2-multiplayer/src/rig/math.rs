//! A rotation-and-shift transform, enough for a joint hierarchy.

type Mat = [[f32; 3]; 3];

/// `v -> m * v + t`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Affine {
    m: Mat,
    t: [f32; 3],
}

fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut o = [[0.0; 3]; 3];
    for (i, row) in o.iter_mut().enumerate() {
        for (j, c) in row.iter_mut().enumerate() {
            *c = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    o
}

fn rot(m: &Mat, v: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

fn about_x(a: f32) -> Mat {
    let (s, c) = a.sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

fn about_y(a: f32) -> Mat {
    let (s, c) = a.sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

fn about_z(a: f32) -> Mat {
    let (s, c) = a.sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

impl Affine {
    /// A turn of `m` about the point `pivot`.
    fn about(m: Mat, pivot: [f32; 3]) -> Self {
        let r = rot(&m, pivot);
        Self {
            m,
            t: [pivot[0] - r[0], pivot[1] - r[1], pivot[2] - r[2]],
        }
    }

    /// A turn of `angle` about the lateral (`x`) axis through `pivot`.
    pub fn turn_about_x(angle: f32, pivot: [f32; 3]) -> Self {
        Self::about(about_x(angle), pivot)
    }

    /// A joint: `pitch` about the lateral axis, `roll` about the forward
    /// axis, then `yaw` about the vertical axis, all through `pivot`.
    pub fn joint(pitch: f32, yaw: f32, roll: f32, pivot: [f32; 3]) -> Self {
        Self::about(
            mul(&about_y(yaw), &mul(&about_z(roll), &about_x(pitch))),
            pivot,
        )
    }

    /// `self` applied after `local` (the parent's transform, then the joint's).
    pub fn then(&self, local: &Self) -> Self {
        let t = rot(&self.m, local.t);
        Self {
            m: mul(&self.m, &local.m),
            t: [t[0] + self.t[0], t[1] + self.t[1], t[2] + self.t[2]],
        }
    }

    pub fn apply(&self, v: [f32; 3]) -> [f32; 3] {
        let r = rot(&self.m, v);
        [r[0] + self.t[0], r[1] + self.t[1], r[2] + self.t[2]]
    }
}
