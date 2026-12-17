//! Survival state, hunt setup and wave progression.

#[cfg(not(feature = "std"))]
use alloc::{format, vec::Vec};

use super::options::{SurvivalOptions, WaveList};
use super::{tuning, Arena};
use crate::area::Area;
use crate::game::{GameEvent, Hunt, WeaponState};

#[derive(Debug, Clone, Default)]
pub struct Survival {
    pub opts: SurvivalOptions,
    /// The wave under way (0: the first is coming).
    pub wave: u32,
    /// Until the next wave comes (ms).
    pub rest_ms: i32,
}

impl Survival {
    pub fn new(opts: SurvivalOptions) -> Self {
        let rest_ms = opts.arena.first_ms;
        Self {
            opts,
            wave: 0,
            rest_ms,
        }
    }
}

impl Hunt {
    /// Turns this hunt into a survival: all ordinary map wildlife goes;
    /// only survival waves may populate the map. The hunter goes to the
    /// arena's spot; the waves come from their box.
    /// The arena is fitted to the map first ([`super::Arena::fitted`]): a
    /// standalone game's map gets one of its own. Waves come straight for
    /// the hunter (nothing holds them up); Classic's hunter stands on the
    /// ravine's spot with its view, the weapon in hand.
    ///
    /// Refused (nothing changes) in session mode or while puppets exist: the
    /// wildlife purge would remove another machine's animals.
    pub fn start_survival(&mut self, area: &Area, mut opts: SurvivalOptions) {
        if self.opts.session || self.herd.has_puppets() {
            return;
        }
        opts.arena = opts.arena.fitted(area);
        // No tranquilizer darts in a survival (multi ammo).
        if self.weapons.multi_ammo() {
            self.weapons.unsplit();
            self.weapons.resupply();
        }
        while let Some(i) = self.herd.chars.iter().position(|c| c.wave == 0) {
            self.remove_character(i);
        }
        let m = opts.arena;
        let cell = |v: f32| (v / 256.0).clamp(1.0, 1022.0) as u16;
        let at = (cell(m.hunter[0]), cell(m.hunter[1]));
        self.player = crate::player::Player::new(area, at);
        self.player.alpha = m.hunter_alpha;
        if opts.classic_hunter {
            self.classic_hunter_start(area, m);
        }
        self.survival = Some(Survival::new(opts));
    }

    /// Classic's hunter: on the ravine's spot with its view, the weapon
    /// already in hand.
    fn classic_hunter_start(&mut self, area: &Area, m: Arena) {
        if m == Arena::ravine() {
            let p = &mut self.player;
            (p.x, p.z) = (m.hunter[0], m.hunter[1]);
            p.y = area.land_qh(p.x, p.z, f32::MAX);
            p.alpha = tuning::HUNTER_ALPHA;
            p.beta = tuning::HUNTER_BETA;
        }
        let w = &mut self.weapons;
        if let Some(i) = (0..w.info.len()).find(|&i| w.rounds(i) > 0) {
            (w.current, w.target) = (i, i);
            w.optic_mode = w.info[i].optic;
            w.state = WeaponState::Ready;
            w.ftime = 0;
            w.shakel = tuning::SWAY;
        }
    }

    /// The wave under way (0: none yet, or not a survival).
    pub fn wave(&self) -> u32 {
        self.survival.as_ref().map_or(0, |s| s.wave)
    }

    /// A survival with Classic's hunter and shotgun.
    pub fn classic_hunter(&self) -> bool {
        self.survival
            .as_ref()
            .is_some_and(|s| s.opts.classic_hunter)
    }

    /// The field of view's magnification ([`Hunt::zoom`]), with Classic
    /// survival's narrower view: its angle [`tuning::FOV_K`] of the usual
    /// (a vertical half-angle tangent of 0.6 at a zoom of 1).
    pub fn view_zoom(&self) -> f32 {
        let zoom = self.zoom();
        if self.classic_hunter() {
            zoom * 0.6 / libm::tanf(tuning::FOV_K * libm::atanf(0.6))
        } else {
            zoom
        }
    }

    /// One survival step: keeps the wave after the hunter, counts it down,
    /// sends the next one.
    pub(in crate::game) fn survival_step(
        &mut self,
        area: &Area,
        dt: i32,
        out: &mut Vec<GameEvent>,
    ) {
        let Some(s) = self.survival.as_mut() else {
            return;
        };
        if self.death.is_some() {
            return;
        }
        if s.opts.unlimited {
            self.weapons.resupply();
        }
        if self.wave_step() {
            self.next_wave(area, dt, out);
        }
    }

    /// The waves, one step: they hunt the hunter and keep him as their
    /// target; bodies sunk away go. Whether the wave is down.
    fn wave_step(&mut self) -> bool {
        let (hx, hz) = (self.player.x, self.player.z);
        let mut alive = 0;
        for c in self
            .herd
            .chars
            .iter_mut()
            .filter(|c| c.wave > 0 && c.health > 0)
        {
            alive += 1;
            if c.state == 0 {
                c.state = 2;
                c.afraid_time = tuning::ALERT_MS;
                c.aware_hunter = true;
            }
            (c.tgx, c.tgz) = (hx, hz);
        }
        while let Some(i) = self
            .herd
            .chars
            .iter()
            .position(|c| c.wave > 0 && c.health == 0 && c.dead_ms >= crate::dino::SUNK_MS)
        {
            self.remove_character(i);
        }
        alive == 0
    }

    /// The wave is down: counts the rest down, then sends the next one.
    fn next_wave(&mut self, area: &Area, dt: i32, out: &mut Vec<GameEvent>) {
        let Some(s) = self.survival.as_mut() else {
            return;
        };
        if s.rest_ms > 0 {
            s.rest_ms -= dt;
            return;
        }
        s.wave += 1;
        s.rest_ms = s.opts.arena.rest_ms;
        let n = s.wave;
        // The fallen of the last wave sink away in their own time
        // ([`Hunt::wave_step`] removes them).
        // Who comes: what the wave's points buy, or the script's.
        let s = self.survival.clone().unwrap_or_default();
        let kinds = match s.opts.waves {
            WaveList::Budget => super::budget::buy_wave(
                &s.opts.roster,
                s.opts.wave_budget(n),
                s.opts.max_wave,
                &mut self.rng,
            ),
            WaveList::Scripted => super::script::wave(n, &s.opts.script, s.opts.max_wave),
        };
        if kinds.is_empty() {
            if let Some(s) = self.survival.as_mut() {
                s.wave -= 1;
            }
            out.push(GameEvent::Message(
                match s.opts.waves {
                    WaveList::Budget => "No eligible animal fits this wave budget",
                    WaveList::Scripted => "No scripted wave has an animal in this game",
                }
                .into(),
            ));
            return;
        }
        for ctype in kinds {
            self.spawn_in_box(area, ctype, n, s.opts.arena.spawn);
        }
        if !self.herd.chars.iter().any(|c| c.wave == n) {
            if let Some(s) = self.survival.as_mut() {
                s.wave -= 1;
            }
            out.push(GameEvent::Message(
                "Survival spawn blocked; retrying".into(),
            ));
            return;
        }
        self.health = self.rules.max_health;
        self.weapons.resupply();
        out.push(GameEvent::Message(match s.opts.waves {
            WaveList::Budget => format!("Wave {n} ({} points)", s.opts.wave_budget(n)),
            WaveList::Scripted => format!("Wave {n}"),
        }));
    }
}
