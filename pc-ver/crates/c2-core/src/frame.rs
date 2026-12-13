//! The shared frame: the coordinates the network protocol and the script API
//! use, against C2RS's own (`Herbivores/specs/ASSETS.md` section 5, and
//! `docs/DECISIONS.md`).
//!
//! The shared frame is the PC map transposed: shared `x` = C2RS `z` and
//! shared `z` = -C2RS `x`. Height is the same, and 128 units are one metre
//! in both, so nothing is scaled. The hunter's heading is turned by 90
//! degrees: his 0 looks along C2RS -z, a creature's along C2RS +x.

/// A C2RS world position in the shared frame.
pub fn shared(p: [f32; 3]) -> [f64; 3] {
    [f64::from(p[2]), f64::from(p[1]), -f64::from(p[0])]
}

/// A shared `x`, `z` as C2RS `x`, `z`.
pub fn local(x: f64, z: f64) -> (f32, f32) {
    (-z as f32, x as f32)
}

/// The hunter's heading (radians, C2RS) as a shared yaw in degrees, 0 to 360.
pub fn hunter_yaw(alpha: f32) -> f64 {
    (f64::from(alpha).to_degrees() - 90.0).rem_euclid(360.0)
}

/// A shared yaw in degrees as the hunter's heading in radians (C2RS).
pub fn hunter_alpha(yaw: f64) -> f32 {
    (yaw + 90.0).to_radians() as f32
}

/// The wind's heading (radians, C2RS) as a shared yaw in degrees, 0 to 360:
/// the same turn as the hunter's.
pub fn wind_yaw(alpha: f32) -> f64 {
    hunter_yaw(alpha)
}

/// A shared wind yaw in degrees as the wind's heading in radians (C2RS).
pub fn wind_alpha(yaw: f64) -> f32 {
    hunter_alpha(yaw)
}

/// A creature's heading (radians, C2RS) as a shared yaw in degrees, 0 to
/// 360. A creature's 0 looks along C2RS +x, as shared yaw 0 does (it is
/// not turned, as the hunter's is).
pub fn creature_yaw(alpha: f32) -> f64 {
    f64::from(alpha).to_degrees().rem_euclid(360.0)
}

/// A shared yaw in degrees as a creature's heading in radians (C2RS).
pub fn creature_alpha(yaw: f64) -> f32 {
    yaw.to_radians() as f32
}

/// The hunter's pitch (`beta`, radians, C2RS: positive looks down) as a
/// shared pitch in degrees (positive looks up).
pub fn hunter_pitch(beta: f32) -> f64 {
    -f64::from(beta).to_degrees()
}

/// A shared pitch in degrees as the hunter's `beta` in radians (C2RS).
pub fn hunter_beta(pitch: f64) -> f32 {
    -(pitch.to_radians() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_near_the_pc_maps_x_edge_is_near_the_shared_frames_z_edge() {
        assert_eq!(
            shared([262_000.0, 5.0, 1_000.0]),
            [1_000.0, 5.0, -262_000.0]
        );
        assert_eq!(local(1_000.0, -262_000.0), (262_000.0, 1_000.0));
        // The axes: C2RS +x is shared -z, C2RS +z is shared +x.
        assert_eq!(shared([1.0, 0.0, 0.0]), [0.0, 0.0, -1.0]);
        assert_eq!(shared([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]);
        // Height passes through.
        assert_eq!(shared([0.0, 7.5, 0.0])[1], 7.5);
    }

    #[test]
    fn positions_round_trip() {
        for p in [
            [0.0, 0.0, 0.0],
            [12_345.5, 3.25, -9_876.0],
            [-1.0, 90.0, 262_143.0],
        ] {
            let s = shared(p);
            assert_eq!(local(s[0], s[2]), (p[0], p[2]));
        }
        // The frame is a rotation, so distances hold.
        let (a, b) = (shared([3.0, 0.0, 4.0]), shared([0.0, 0.0, 0.0]));
        assert!(((a[0] - b[0]).hypot(a[2] - b[2]) - 5.0).abs() < 1e-12);
    }

    #[test]
    fn the_hunters_heading_is_turned_a_quarter() {
        // Looking along C2RS -z (alpha 0) is looking along shared -x.
        assert!((hunter_yaw(0.0) - 270.0).abs() < 1e-6);
        assert!((f64::from(hunter_alpha(270.0)) - std::f64::consts::TAU).abs() < 1e-5);
        // A quarter turn (alpha pi/2, along C2RS +x) is shared yaw 0.
        assert!(hunter_yaw(std::f32::consts::FRAC_PI_2).abs() < 1e-4);
    }

    #[test]
    fn the_wind_turns_as_the_hunter_does() {
        for a in [0.0f32, 1.0, -2.0, 6.5] {
            assert_eq!(wind_yaw(a), hunter_yaw(a));
            assert_eq!(wind_alpha(f64::from(a)), hunter_alpha(f64::from(a)));
        }
        assert!((wind_yaw(0.0) - 270.0).abs() < 1e-6);
        assert!((0.0..360.0).contains(&wind_yaw(-100.0)));
    }

    #[test]
    fn a_creature_looks_along_plus_x_at_yaw_zero_and_is_not_turned() {
        assert_eq!(creature_yaw(0.0), 0.0);
        assert!((creature_yaw(std::f32::consts::FRAC_PI_2) - 90.0).abs() < 1e-4);
        assert!((creature_yaw(-std::f32::consts::FRAC_PI_2) - 270.0).abs() < 1e-4);
        assert!((0.0..360.0).contains(&creature_yaw(-0.001)));
        for yaw in [0.0, 45.0, 180.0, 359.0] {
            let back = creature_yaw(creature_alpha(yaw));
            assert!((back - yaw).abs() < 1e-3, "{yaw}: {back}");
        }
        // A creature and the hunter facing the same way differ by a quarter.
        let alpha = 0.7f32;
        let d = (creature_yaw(alpha) - hunter_yaw(alpha)).rem_euclid(360.0);
        assert!((d - 90.0).abs() < 1e-6);
    }

    #[test]
    fn the_pitch_is_flipped_so_up_is_positive() {
        // `beta` positive looks down: shared pitch is negative.
        assert!((hunter_pitch(0.5) + 0.5f64.to_degrees()).abs() < 1e-4);
        assert_eq!(hunter_pitch(0.0), 0.0);
        for pitch in [-60.0, -1.0, 0.0, 30.0, 85.0] {
            let back = hunter_pitch(hunter_beta(pitch));
            assert!((back - pitch).abs() < 1e-3, "{pitch}: {back}");
        }
        assert!(hunter_beta(10.0) < 0.0);
    }

    #[test]
    fn a_heading_round_trips_through_the_yaw() {
        for alpha in [0.0f32, 0.5, 1.0, 3.0, 6.0, -1.5, 7.0] {
            let back = hunter_alpha(hunter_yaw(alpha));
            let d = (back - alpha).rem_euclid(std::f32::consts::TAU);
            assert!(
                d < 1e-4 || std::f32::consts::TAU - d < 1e-4,
                "{alpha}: {back}"
            );
        }
        for yaw in [0.0, 90.0, 180.0, 359.0] {
            let back = hunter_yaw(hunter_alpha(yaw));
            assert!((back - yaw).abs() < 1e-3, "{yaw}: {back}");
        }
        assert!((0.0..360.0).contains(&hunter_yaw(-100.0)));
    }
}
