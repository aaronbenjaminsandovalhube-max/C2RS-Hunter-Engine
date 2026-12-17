//! Puppets: characters another machine's simulation drives
//! ([`Character::puppet`]).

use super::tests::herd_with;
use super::*;
use crate::area::Area;
use crate::rng::MsRand;

fn flat() -> Area {
    Area::flat(10)
}

/// Steps `herd` for `ms` with an RNG of seed 3; the next draw after it.
fn step(herd: &mut Herd, area: &Area, ms: i32) -> i32 {
    let mut rng = MsRand::new(3);
    let mut events = Vec::new();
    let hunter = HunterView {
        x: 300_000.0,
        z: 300_000.0,
        alive: true,
        ..Default::default()
    };
    for t in 0..ms / 10 {
        let mut ctx = Ctx {
            area,
            rng: &mut rng,
            dt: 10,
            real_time: t * 10,
            hunter,
            others: &[],
            target: Default::default(),
            struck: None,
            opt_agres: 128,
            tranq: false,
            view_r: 74,
            render_r: 74,
            run_k: 1.0,
            flee: None,
            eco: None,
            events: &mut events,
        };
        herd.step(&mut ctx);
    }
    rng.r_rand(30_000)
}

#[test]
fn a_puppet_is_never_stepped_and_draws_nothing() {
    let area = flat();
    let pos = [262_144.0, 0.0, 262_144.0];
    // A calm animal retargets every 30 s of its own time (a draw).
    let mut own = herd_with(&area, 10, 24, pos);
    let mut puppet = herd_with(&area, 10, 24, pos);
    puppet.chars[0].puppet = true;
    let before = puppet.chars[0].clone();
    let fresh = step(&mut herd_with(&area, 10, 24, pos), &area, 0);
    let after_own = step(&mut own, &area, 40_000);
    let after_puppet = step(&mut puppet, &area, 40_000);
    assert_ne!(after_own, fresh, "the AI's character draws");
    assert_eq!(after_puppet, fresh, "a puppet draws nothing");
    let c = &puppet.chars[0];
    assert_eq!(
        (c.pos, c.phase, c.ftime, c.tgtime, c.alpha, c.pending_ai_ms),
        (
            before.pos,
            before.phase,
            before.ftime,
            before.tgtime,
            before.alpha,
            before.pending_ai_ms
        )
    );
    assert_ne!(own.chars[0].ftime, before.ftime);
}

#[test]
fn a_puppet_beside_an_ai_animal_leaves_it_as_if_alone() {
    let area = flat();
    let pos = [262_144.0, 0.0, 262_144.0];
    let mut alone = herd_with(&area, 10, 24, pos);
    let mut pair = herd_with(&area, 10, 24, pos);
    let mut other = pair.chars[0].clone();
    other.puppet = true;
    other.pos = [pos[0] + 4096.0, pos[1], pos[2]];
    pair.chars.push(other);
    let a = step(&mut alone, &area, 40_000);
    let b = step(&mut pair, &area, 40_000);
    assert_eq!(a, b);
    assert_eq!(alone.chars[0].pos, pair.chars[0].pos);
    assert_eq!(alone.chars[0].ftime, pair.chars[0].ftime);
}

#[test]
fn a_cap_keeps_the_puppets() {
    let area = flat();
    let pos = [262_144.0, 0.0, 262_144.0];
    for population in [true, false] {
        let mut herd = herd_with(&area, 10, 24, pos);
        let proto = herd.chars[0].clone();
        herd.chars.extend([proto.clone(), proto.clone(), proto]);
        herd.chars[1].puppet = true;
        herd.chars[3].puppet = true;
        if population {
            herd.cap_population(1, |_| true);
        } else {
            herd.cap_placed(1, |_| true);
        }
        let flags: Vec<bool> = herd.chars.iter().map(|c| c.puppet).collect();
        assert_eq!(flags.len(), 3, "{flags:?}");
        assert_eq!(flags.iter().filter(|&&p| p).count(), 2, "{flags:?}");
    }
}
