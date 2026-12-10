//! The water a Modder's Edition fish or Mosasaurus throws up during an
//! animation (`Characters.cpp: AnimateFish`, "jump & idle particles"; the
//! `jumpPart*` and `idlePart*` keys, `Resources.cpp: ReadCharacterLine`).
//! The AI asks for it ([`DinoEvent::WaterSpray`]);
//! [`Effects::water_spray`](crate::effects::Effects::water_spray) throws it.

use super::mee::MeeInfo;
use super::{Character, Ctx, DinoEvent, Species};

/// One animation's spray (`TDinoInfo::part*[phase]`; all zero by default).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WaterSpray {
    /// It sprays between these animation frames (`PartFrame1`, `PartFrame2`).
    pub frames: [i32; 2],
    /// How far each splash scatters, times the animal's size (`PartDist`).
    pub dist: i32,
    /// `sqrt(count * (scale * 3 - 2))` splashes a step; none at 0 (`PartCnt`).
    pub count: i32,
    /// How hard the drops are thrown (`PartMag`).
    pub mag: i32,
    /// How far ahead of the animal's origin, along its heading (`PartOffset`).
    pub offset: i32,
    /// Thrown forward, not only up (`PartAngled`).
    pub angled: bool,
    /// A water ring under each splash (`PartCircle`).
    pub circle: bool,
}

impl MeeInfo {
    /// The spray of logical phase `phase`.
    pub fn spray(&self, phase: usize) -> Option<&WaterSpray> {
        self.sprays.iter().find(|s| s.0 == phase).map(|s| &s.1)
    }
}

/// Reading the keys, in the builds that read scripts ([`crate::mee`]).
#[cfg(any(
    feature = "std",
    feature = "portable-load",
    all(test, feature = "portable-hunt")
))]
mod read {
    use c2_formats::res_txt::c_atoi;

    use super::{MeeInfo, WaterSpray};

    impl MeeInfo {
        /// One `jumpPart*` or `idlePart*` line, `key` in lower case.
        /// `jump` lines belong to the `jumpAnim` read so far (phase 0
        /// before it, as in the engine), `idle` lines to the latest
        /// `lookAnim` / `fishIdleAnim`; one before any is dropped (the
        /// engine writes out of bounds).
        pub(crate) fn read_spray(&mut self, key: &str, v: &str) {
            let (phase, field) = if let Some(f) = key.strip_prefix("jumppart") {
                (Some(self.jump), f)
            } else if let Some(f) = key.strip_prefix("idlepart") {
                (self.looks.last().copied(), f)
            } else {
                return;
            };
            let Some(phase) = phase else { return };
            let i = match self.sprays.iter().position(|s| s.0 == phase) {
                Some(i) => i,
                None => {
                    self.sprays.push((phase, WaterSpray::default()));
                    self.sprays.len() - 1
                }
            };
            set(&mut self.sprays[i].1, field, v);
        }
    }

    /// Sets the field a key ends in (after `jumppart` or `idlepart`).
    fn set(s: &mut WaterSpray, field: &str, v: &str) {
        // `readBool`: anything but TRUE or FALSE leaves it as it was.
        let on = |old: bool| !v.contains("FALSE") && (v.contains("TRUE") || old);
        match field {
            "frame1" => s.frames[0] = c_atoi(v),
            "frame2" => s.frames[1] = c_atoi(v),
            "dist" => s.dist = c_atoi(v),
            "cnt" => s.count = c_atoi(v),
            "mag" => s.mag = c_atoi(v),
            "offset" => s.offset = c_atoi(v),
            "angled" => s.angled = on(s.angled),
            "circle" => s.circle = on(s.circle),
            _ => {}
        }
    }
}

/// A live fish's spray for this step: within view of the player (`pdist`),
/// strictly inside its animation's frame window.
pub(super) fn emit(c: &Character, sp: &Species, m: &MeeInfo, pdist: f32, ctx: &mut Ctx<'_>) {
    if pdist >= ((ctx.render_r + 20) * 256) as f32 {
        return;
    }
    let Some(&spray) = m.spray(c.phase).filter(|s| s.count != 0) else {
        return;
    };
    let kps = sp.kps(c.phase);
    if kps <= 0 {
        return;
    }
    // `partFrame * 1000 / aniKPS`, in whole ms.
    let [from, to] = spray.frames.map(|f| f.saturating_mul(1000) / kps);
    if c.ftime > from && c.ftime < to {
        ctx.events.push(DinoEvent::WaterSpray {
            pos: c.pos,
            alpha: c.alpha,
            scale: c.scale,
            spray,
        });
    }
}

#[cfg(all(test, any(feature = "std", feature = "portable-hunt")))]
mod tests {
    use super::*;
    use crate::dino::mee::{mee_ai, MeeInfo};
    #[cfg(not(feature = "std"))]
    use alloc::format;
    use c2_formats::res_txt::ResTxt;

    fn read(lines: &[&str]) -> MeeInfo {
        let text = format!("characters {{\n{{\n{}\n}}\n}}\n.\n", lines.join("\n"));
        let res = ResTxt::parse(&text).unwrap_or_else(|e| panic!("{e}"));
        let b = &res
            .section("characters")
            .unwrap_or_else(|| panic!("characters"))
            .blocks[0];
        crate::mee::info(b, mee_ai::MOSA)
    }

    #[test]
    fn spray_keys_attach_to_the_leap_and_to_the_latest_idle_animation() {
        let m = read(&[
            "walkAnim = 0",
            "idlePartCnt = 9",
            "jumpAnim = 3",
            "jumpPartFrame1 = 1",
            "jumpPartFrame2 = 11",
            "jumpPartDist = 240",
            "jumpPartCnt = 500",
            "jumpPartMag = 40",
            "jumpPartAngled = TRUE",
            "jumpPartCircle = TRUE",
            "fishIdleAnim = 4",
            "idlePartFrame1 = 12",
            "idlePartFrame2 = 13",
            "idlePartDist = 22",
            "idlePartCnt = 3",
            "idlePartMag = 20",
            "idlePartOffset = 320",
            "idlePartAngled = FALSE",
            "idlePartCircle = FALSE",
            "lookAnim = 5",
            "idlePartCnt = 7",
            "jumpPartOffset = 64",
        ]);
        assert_eq!(
            m.spray(m.jump),
            Some(&WaterSpray {
                frames: [1, 11],
                dist: 240,
                count: 500,
                mag: 40,
                offset: 64,
                angled: true,
                circle: true,
            })
        );
        assert_eq!(
            m.spray(m.looks[0]),
            Some(&WaterSpray {
                frames: [12, 13],
                dist: 22,
                count: 3,
                mag: 20,
                offset: 320,
                angled: false,
                circle: false,
            })
        );
        assert_eq!(
            m.spray(m.looks[1]),
            Some(&WaterSpray {
                count: 7,
                ..Default::default()
            })
        );
        // The idle count before any idle animation goes nowhere.
        assert_eq!(m.spray(m.walk), None);
        assert_eq!(m.sprays.len(), 3);
    }

    #[test]
    fn an_animal_without_the_keys_has_no_spray() {
        let m = read(&["walkAnim = 0", "jumpAnim = 3", "fishIdleAnim = 4"]);
        assert!(m.sprays.is_empty());
    }
}
