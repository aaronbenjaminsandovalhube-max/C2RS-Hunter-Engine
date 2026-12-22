//! RT MODE's gate (docs/DECISIONS.md "Overhauled graphics"): the setting
//! (`PcSettings::rt_mode`, set in the launcher's Advanced settings) takes
//! effect on the PC's Vulkan, Metal and DirectX backends. It does nothing on
//! Android, and on the GL backend unless forced with `C2_RT_FORCE=1`.

use crate::settings::PcSettings;

/// How much of RT MODE's phase 7 lighting runs (`PcSettings::rt_tier`, set in
/// the launcher's Advanced settings next to `rt_mode`). Docs/DECISIONS.md,
/// "Overhauled graphics phase 7", has the table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tier {
    /// Phase 6's lighting: four-tap shadows, the phase 2 fog, the phase 5 rays.
    Low,
    /// Soft shadows, contact shadows, rays through the fog, height fog.
    #[default]
    Standard,
    /// More taps and steps, and the fog marched through noise.
    High,
}

/// The tier a saved `rt_tier` value (0 low, 1 standard, 2 high) names.
pub const DEFAULT_TIER: i32 = 1;

/// The shadow-map filter of a tier: taps of the blocker search and of the
/// filter, and the widest penumbra in shadow-map texels. No taps: the
/// four-tap filter of phase 6.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pcss {
    pub blocker_taps: u32,
    pub filter_taps: u32,
    pub max_texels: f32,
}

impl Tier {
    pub fn from_setting(v: i32) -> Self {
        match v {
            0 => Self::Low,
            2 => Self::High,
            _ => Self::Standard,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Standard => "Standard",
            Self::High => "High",
        }
    }

    /// Percentage-closer soft shadows: none at Low.
    pub fn pcss(self) -> Pcss {
        match self {
            Self::Low => Pcss::default(),
            Self::Standard => Pcss {
                blocker_taps: 6,
                filter_taps: 8,
                max_texels: 5.0,
            },
            Self::High => Pcss {
                blocker_taps: 12,
                filter_taps: 16,
                max_texels: 8.0,
            },
        }
    }

    /// Steps of the screen-space contact shadow march: none at Low.
    pub fn contact_steps(self) -> u32 {
        match self {
            Self::Low => 0,
            Self::Standard => 8,
            Self::High => 16,
        }
    }

    /// Sample directions for screen-space ambient occlusion: none at Low.
    pub fn ao_samples(self) -> u32 {
        match self {
            Self::Low => 0,
            Self::Standard => 8,
            Self::High => 16,
        }
    }

    /// Whether the god rays grow with the fog's density.
    pub fn shafts_in_fog(self) -> bool {
        self != Self::Low
    }

    /// The composite's filmic tone map and output dither: Standard and High.
    /// Low keeps the frame's own colours.
    pub fn tone_map(self) -> bool {
        self != Self::Low
    }

    /// The fog's integration: 0 the phase 2 look, 1 height fog in closed
    /// form, otherwise the steps marched through the noise.
    pub fn fog_steps(self) -> u32 {
        match self {
            Self::Low => 0,
            Self::Standard => 1,
            Self::High => 12,
        }
    }
}

/// Environment switch that lets RT MODE run on the GL backend.
pub const FORCE_ENV: &str = "C2_RT_FORCE";

/// Whether RT MODE may run on `backend`. `forced`: the GL refusal lifted.
pub fn allowed(android: bool, backend: wgpu::Backend, forced: bool) -> bool {
    !android && (backend != wgpu::Backend::Gl || forced)
}

/// Whether this platform and `backend` allow RT MODE, with the GL refusal
/// lifted by [`FORCE_ENV`].
pub fn backend_ok(backend: wgpu::Backend) -> bool {
    let forced = std::env::var(FORCE_ENV).as_deref() == Ok("1");
    let ok = allowed(cfg!(target_os = "android"), backend, forced);
    if !ok {
        tracing::warn!(
            "Overhauled graphics is not run on the {backend:?} backend (set {FORCE_ENV}=1 to force it)"
        );
    }
    ok
}

/// Whether the hunt runs with RT MODE: the setting, on a backend that
/// allows it (`backend_ok`).
pub fn active(pc: &PcSettings, backend_ok: bool) -> bool {
    pc.rt_mode != 0 && backend_ok
}

/// The parts of Overhauled graphics' look that the world shaders draw
/// (`common.wgsl`: `overhauled`, `pretty_water`). The default is the plain
/// picture. The one place that decides what a part needs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// Surface detail, the fog zones' uneven tops, the softer sky glow and
    /// the shading of other hunters.
    pub on: bool,
    /// The water's depth colour, foam and soft shoreline: needs Pretty
    /// water (`PcSettings::modern_reflections`) as well.
    pub water: bool,
}

impl Look {
    /// `active`: Overhauled graphics runs ([`active`]); `day_cycle`: the
    /// hunt has a day cycle, which its shadows and composite need as well;
    /// `pretty_water`: the Pretty water setting.
    pub fn new(active: bool, day_cycle: bool, pretty_water: bool) -> Self {
        let on = active && day_cycle;
        Self {
            on,
            water: on && pretty_water,
        }
    }
}

/// Whether the figures take Overhauled graphics' shading and placement: the
/// other hunters of a session and their mirror, and the local legs. A session
/// has no day cycle, so there they follow the setting (`active`) alone. In
/// single player the figures are the local legs, which need the day cycle as
/// the look does.
#[cfg(feature = "multiplayer")]
pub fn figures_look(multiplayer: bool, active: bool, look: Look) -> bool {
    if multiplayer {
        active
    } else {
        look.on
    }
}

/// Whether the menus hide the rows RT MODE covers (3D shadows, Sun and moon glow, Sun
/// through fog): the setting is on and the platform runs it. The backend is
/// not known to a menu, so on GL the rows are hidden although RT MODE is
/// refused; their saved values are kept either way.
pub fn hides_covered_rows(pc: &PcSettings) -> bool {
    pc.rt_mode != 0 && !cfg!(target_os = "android")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_needs_the_setting_and_a_day_cycle() {
        for pretty_water in [false, true] {
            for (active, day_cycle) in [(false, false), (false, true), (true, false)] {
                let look = Look::new(active, day_cycle, pretty_water);
                assert_eq!(look, Look::default(), "{active} {day_cycle}");
            }
            let look = Look::new(true, true, pretty_water);
            assert!(look.on);
            assert_eq!(look.water, pretty_water);
        }
    }

    #[cfg(feature = "multiplayer")]
    #[test]
    fn the_figures_follow_the_setting_in_multiplayer_and_the_look_in_single_player() {
        let look = Look::new(true, true, false);
        let still = Look::new(true, false, false);
        assert!(figures_look(true, true, still));
        assert!(!figures_look(true, false, look));
        assert!(figures_look(false, true, look));
        assert!(!figures_look(false, true, still));
        assert!(!figures_look(false, false, Look::new(false, true, true)));
    }

    #[test]
    fn tiers_grow_in_cost_and_the_setting_round_trips() {
        for v in 0..3 {
            assert_eq!(Tier::from_setting(v) as i32, v);
        }
        assert_eq!(Tier::from_setting(DEFAULT_TIER), Tier::default());
        assert_eq!(Tier::from_setting(9), Tier::Standard);
        assert_eq!(Tier::Low.pcss(), Pcss::default());
        assert_eq!(Tier::Low.contact_steps(), 0);
        assert_eq!(Tier::Low.ao_samples(), 0);
        assert!(!Tier::Low.shafts_in_fog() && Tier::Standard.shafts_in_fog());
        assert!(!Tier::Low.tone_map() && Tier::Standard.tone_map() && Tier::High.tone_map());
        assert!(Tier::High.pcss().filter_taps > Tier::Standard.pcss().filter_taps);
        assert!(Tier::High.contact_steps() > Tier::Standard.contact_steps());
        assert!(Tier::High.ao_samples() > Tier::Standard.ao_samples());
        assert!(Tier::High.fog_steps() > Tier::Standard.fog_steps());
    }

    #[test]
    fn android_never_runs_it_and_gl_only_when_forced() {
        use wgpu::Backend::{Gl, Vulkan};
        assert!(allowed(false, Vulkan, false));
        assert!(!allowed(false, Gl, false));
        assert!(allowed(false, Gl, true));
        assert!(!allowed(true, Vulkan, true));
        assert!(!allowed(true, Gl, true));
    }

    #[test]
    fn off_by_default_and_the_menus_hide_nothing_then() {
        let pc = PcSettings::default();
        assert!(!active(&pc, true));
        assert!(!hides_covered_rows(&pc));
        let on = PcSettings::parse("overhauled_graphics = 1\n");
        assert!(active(&on, true) && !active(&on, false));
        assert_eq!(hides_covered_rows(&on), !cfg!(target_os = "android"));
    }
}
