//! RT MODE's gate (docs/DECISIONS.md "RT MODE"): the setting
//! (`PcSettings::rt_mode`, set in the launcher's Advanced settings) takes
//! effect on the PC's Vulkan, Metal and DirectX backends. It does nothing on
//! Android, and on the GL backend unless forced with `C2_RT_FORCE=1`.

use crate::settings::PcSettings;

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
            "RT MODE is not run on the {backend:?} backend (set {FORCE_ENV}=1 to force it)"
        );
    }
    ok
}

/// Whether the hunt runs with RT MODE: the setting, on a backend that
/// allows it (`backend_ok`).
pub fn active(pc: &PcSettings, backend_ok: bool) -> bool {
    pc.rt_mode != 0 && backend_ok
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
        let on = PcSettings::parse("rt_mode = 1\n");
        assert!(active(&on, true) && !active(&on, false));
        assert_eq!(hides_covered_rows(&on), !cfg!(target_os = "android"));
    }
}
