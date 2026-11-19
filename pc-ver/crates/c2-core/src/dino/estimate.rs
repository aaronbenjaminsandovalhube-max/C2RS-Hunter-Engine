//! Many placements of one hunt context, counted per character
//! (docs/SPECIES-VARIANTS.md D20): how often each character appears over
//! seeds 1..=n, the way a hunt places it (the main sequence and the skin
//! stream from each seed). Shared by `c2-parity spawns` and the launcher's
//! encounter estimates (`c2-pc mods estimate`). Empirical estimates, never
//! exact probabilities.
#[cfg(not(feature = "std"))]
use alloc::{vec, vec::Vec};

use c2_formats::mee::Tables;

use super::{Herd, Species};
use crate::area::Area;
use crate::rng::MsRand;

/// What `hunts` placements gave.
#[derive(Debug, Clone, PartialEq)]
pub struct Tally {
    /// Per character: in how many hunts it appeared.
    pub present: Vec<u32>,
    /// Per character: how many of it in all.
    pub total: Vec<u32>,
    /// FNV-1a over every placement, seed by seed: each character's type,
    /// position, heading and scale in placing order. Equal hashes mean the
    /// same initial placement for every seed (D12, R11).
    pub placement: u64,
}

/// Folds `bytes` into an FNV-1a hash.
fn fnv(mut h: u64, bytes: &[u8]) -> u64 {
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Where the hunter stands for placement: the area's first landing.
pub fn hunter_at(area: &Area) -> (f32, f32) {
    area.landings
        .first()
        .map_or((512.0 * 256.0, 512.0 * 256.0), |l| {
            (
                f32::from(l.0) * 256.0 + 128.0,
                f32::from(l.1) * 256.0 + 128.0,
            )
        })
}

/// `hunts` placements of `species` (resolved and tuned for the context,
/// with any registry groups applied) by `tables` on `area`, seeds
/// 1..=hunts. Deterministic for the same inputs.
pub fn tally(area: &Area, species: Vec<Species>, tables: &Tables, hunts: u32) -> Tally {
    let hunter = hunter_at(area);
    let n = species.len();
    let mut herd = Herd {
        species,
        ..Default::default()
    };
    let mut out = Tally {
        present: vec![0; n],
        total: vec![0; n],
        placement: 0xcbf2_9ce4_8422_2325,
    };
    for seed in 0..hunts {
        let mut rng = MsRand::new(seed + 1);
        herd.skin_rng = Some(rng.fork(super::variants::SKIN_STREAM));
        herd.place_mee(area, hunter, &mut rng, tables, 128);
        let mut seen = vec![false; n];
        out.placement = fnv(out.placement, &seed.to_le_bytes());
        for c in &herd.chars {
            out.total[c.ctype] += 1;
            seen[c.ctype] = true;
            out.placement = fnv(out.placement, &(c.ctype as u64).to_le_bytes());
            for v in [c.pos[0], c.pos[1], c.pos[2], c.alpha, c.scale] {
                out.placement = fnv(out.placement, &v.to_bits().to_le_bytes());
            }
        }
        for (p, s) in out.present.iter_mut().zip(seen) {
            *p += u32::from(s);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use c2_formats::car::{Animation, Car};
    use c2_formats::res_txt::ResTxt;
    use c2_formats::species_reg::{Group, GroupKind, Member, Registry};

    const RES: &str = "spawntable {\n spawngroup {\n  spawnmin = 2\n  spawnmax = 2\n }\n}\n\
characters {\n{\n name = 'Hunter'\n ai = 0\n}\n\
{\n name = 'Raptor'\n file = 'a.car'\n ai = 13\n callNo = 0\n spawninfo {\n  spawngroup = 0\n  spawnratio = 1\n }\n}\n\
{\n name = 'Raptor'\n file = 'b.car'\n ai = 13\n callNo = 0\n}\n}\n";

    fn species(res: &c2_formats::res_txt::ResData) -> Vec<Species> {
        let car = Car {
            name_raw: [0; 32],
            mesh: Default::default(),
            animations: vec![Animation {
                name_raw: [0; 32],
                kps: 10,
                frames: 2,
                data: Vec::new(),
            }],
            sounds: Vec::new(),
            anim_sounds: None,
            trailing: Vec::new(),
        };
        res.characters
            .iter()
            .map(|d| Species::new(super::super::DinoInfo::from_def(d), &car))
            .collect()
    }

    #[test]
    fn a_skin_group_shows_in_the_tally_by_its_weights() {
        let res = ResTxt::parse(RES).unwrap_or_else(|e| panic!("{e}"));
        let h = c2_formats::mee::Hunt {
            area: Some(1),
            time: 1,
            picked: c2_formats::bits::Bits::NONE,
        };
        let m = crate::mee::read_picked_anywhere(&res, &h, &[]);
        let mut sp = species(&m.res);
        crate::mee::tune(&mut sp, &m.tables);
        let member = |index| Member {
            index,
            token: index as u64,
            ..Default::default()
        };
        let reg = Registry {
            characters: Vec::new(),
            skin_sets: Vec::new(),
            groups: vec![Group {
                kind: GroupKind::Skins,
                owner: 1,
                label: "x".into(),
                animal: "Raptor".into(),
                members: vec![member(1), member(2)],
                weights: vec![(1, 1.0), (2, 1.0)],
                maps: Vec::new(),
            }],
        };
        let area = Area::flat(40);
        let plain = tally(&area, sp.clone(), &m.tables, 200);
        assert_eq!(plain.total[2], 0, "without the group the skin never spawns");
        super::super::registry::apply(&mut sp, &reg, Some(1));
        let t = tally(&area, sp, &m.tables, 200);
        let (a, b) = (t.total[1], t.total[2]);
        assert_eq!(a + b, plain.total[1], "the species' count is unchanged");
        assert!(a > 150 && b > 150, "about half each: {a} and {b}");
        assert_ne!(t.placement, plain.placement, "the skins differ");
    }
}
