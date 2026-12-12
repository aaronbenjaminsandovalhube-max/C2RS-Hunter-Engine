use super::support::{setup, weapon_ticks};
use crate::area::Area;
use crate::game::{GameEvent, Hook, Hooks, Hunt, HuntInput, WeaponState};
use alloc::{boxed::Box, rc::Rc, vec::Vec};
use c2_formats::car::Car;
use core::cell::RefCell;

/// A frontend's hooks for the tests: it hears every hook, lets `edit`
/// change it, and cancels those named in `cancel`.
struct Script {
    heard: Rc<RefCell<Vec<Hook>>>,
    cancel: &'static [&'static str],
    edit: fn(&mut Hook),
}

impl Hooks for Script {
    fn wants(&self, _: &str) -> bool {
        true
    }

    fn run(&mut self, _: &mut Hunt, _: &Area, hook: &mut Hook) -> bool {
        (self.edit)(hook);
        self.heard.borrow_mut().push(*hook);
        self.cancel.contains(&hook.name())
    }
}

fn hook(
    h: &mut Hunt,
    cancel: &'static [&'static str],
    edit: fn(&mut Hook),
) -> Rc<RefCell<Vec<Hook>>> {
    let heard = Rc::new(RefCell::new(Vec::new()));
    h.hooks = Some(Box::new(Script {
        heard: Rc::clone(&heard),
        cancel,
        edit,
    }));
    heard
}

/// Draws the rifle and fires once at the animal ahead.
fn draw_and_fire(h: &mut Hunt, area: &Area, car: &Car, out: &mut Vec<GameEvent>) {
    let cars = [Some(car), Some(car)];
    let draw = HuntInput {
        toggle_weapon: true,
        ..Default::default()
    };
    weapon_ticks(h, area, &cars, draw, 1, out);
    weapon_ticks(h, area, &cars, HuntInput::default(), 12, out);
    let fire = HuntInput {
        fire: true,
        ..Default::default()
    };
    weapon_ticks(h, area, &cars, fire, 1, out);
}

fn names(heard: &Rc<RefCell<Vec<Hook>>>) -> Vec<&'static str> {
    heard.borrow().iter().map(Hook::name).collect()
}

#[test]
fn hooks_hear_the_draw_the_shot_its_hit_and_the_noise_in_order() {
    let (area, mut h, car) = setup(false);
    let health = h.herd.chars[0].health;
    let heard = hook(&mut h, &[], |_| {});
    draw_and_fire(&mut h, &area, &car, &mut Vec::new());
    assert_eq!(names(&heard), ["weapon_change", "shot", "hit", "noise"]);
    let heard = heard.borrow();
    assert_eq!(heard[0], Hook::WeaponChange { from: None, to: 0 });
    assert!(matches!(
        heard[2],
        Hook::Hit {
            index: 0,
            weapon: 0,
            mortal: false,
            ..
        }
    ));
    // The rifle's power 4, as without hooks.
    assert_eq!(h.herd.chars[0].health, health - 4);
}

#[test]
fn a_cancelled_hit_leaves_the_animal_unhurt() {
    let (area, mut h, car) = setup(true);
    let health = h.herd.chars[0].health;
    hook(&mut h, &["hit"], |_| {});
    let mut ev = Vec::new();
    draw_and_fire(&mut h, &area, &car, &mut ev);
    assert_eq!(h.herd.chars[0].health, health);
    assert!(!h.herd.chars[0].damaged);
    assert!(!ev.iter().any(|e| matches!(e, GameEvent::Killed { .. })));
    // The round still hit it (the record counts it).
    let shots: Vec<_> = h.tally.shots().collect();
    assert_eq!(shots, [(0, 1, 1)]);
}

#[test]
fn a_hook_sets_the_damage_of_a_deadly_hit() {
    let (area, mut h, car) = setup(true);
    let health = h.herd.chars[0].health;
    let heard = hook(&mut h, &[], |hook| {
        if let Hook::Hit { damage, .. } = hook {
            *damage = 1.0;
        }
    });
    draw_and_fire(&mut h, &area, &car, &mut Vec::new());
    // It heard all its health; one point was taken and it lives.
    assert!(heard.borrow().iter().any(|k| matches!(
        k,
        Hook::Hit { mortal: true, damage, .. } if *damage == 1.0
    )));
    assert_eq!(h.herd.chars[0].health, health - 1);
    assert_eq!(h.successes, 0);
}

#[test]
fn a_kills_points_are_what_the_trophy_hook_says() {
    let (area, mut h, car) = setup(true);
    let heard = hook(&mut h, &[], |hook| {
        if let Hook::Trophy { points, .. } = hook {
            *points = 1234;
        }
    });
    draw_and_fire(&mut h, &area, &car, &mut Vec::new());
    assert!(names(&heard).contains(&"trophy"));
    assert_eq!(h.room.score, 1234);
    assert_eq!(h.kills[0].score, 1234);
}

#[test]
fn a_cancelled_weapon_change_keeps_the_weapon_away() {
    let (area, mut h, car) = setup(false);
    hook(&mut h, &["weapon_change"], |_| {});
    let mut ev = Vec::new();
    draw_and_fire(&mut h, &area, &car, &mut ev);
    assert_eq!(h.weapons.state, WeaponState::Hidden);
    assert_eq!(h.shots_made, 0);
}

#[test]
fn a_spared_hunter_lives_on() {
    let (area, mut h, _) = setup(false);
    let heard = hook(&mut h, &["player_death"], |_| {});
    // As drowning leaves him.
    h.health = -20;
    h.kill_hunter(&area, None, 0, true, &mut Vec::new());
    assert_eq!(heard.borrow()[0], Hook::PlayerDeath { killer: None });
    assert!(h.death.is_none());
    assert_eq!(h.health, 1);
}

#[test]
fn without_hooks_nothing_is_asked() {
    let (area, mut h, car) = setup(false);
    assert!(h.hooks.is_none());
    let health = h.herd.chars[0].health;
    draw_and_fire(&mut h, &area, &car, &mut Vec::new());
    assert_eq!(h.herd.chars[0].health, health - 4);
}
