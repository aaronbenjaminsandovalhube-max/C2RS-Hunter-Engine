//! What a multiplayer hunt adds to the field: the kill feed, the scoreboard
//! (F2), the extraction rule and the results the hunter waits for after
//! leaving (`multiplayer` feature).

use c2_core::game::{Hunt, Outcome};
use c2_multiplayer::extraction::ExtractionPoints;
use c2_multiplayer::feed::{FeedKind, HuntResults, KillFeed, Names, ScoreRow, SessionEvent};
use winit::keyboard::KeyCode;

use super::*;

/// The session screens' state.
#[derive(Default)]
pub(super) struct SessionHud {
    feed: KillFeed,
    board: bool,
    results: Option<HuntResults>,
    /// The hunter asked to leave the results.
    leave: bool,
    /// The evacuation that is counting was already judged.
    evac_judged: bool,
    /// Whom the dead hunter watches, and that hunter's name.
    pub(super) spectate: c2_multiplayer::spectate::Spectate,
    pub(super) watching: Option<String>,
    /// The host's player panel.
    pub(super) admin: c2_multiplayer::moderation::Moderation,
}

/// What a session hunter's death comes to this frame.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum DeathStep {
    /// Not a session death (or the results are in): the hunt's own end runs.
    Flow,
    /// Dead, the host's respawn still to come.
    Wait,
    /// The host has let the hunter back in.
    Revive,
}

/// A dead session hunter waits and revives rather than ending the hunt.
pub(super) fn death_step(death_pending: bool, results_in: bool, held: bool) -> DeathStep {
    match (death_pending && !results_in, held) {
        (false, _) => DeathStep::Flow,
        (true, true) => DeathStep::Wait,
        (true, false) => DeathStep::Revive,
    }
}

/// Whether a hunter who has left alive waits for the others' results. An
/// observer has none of its own and its session never receives any.
pub(super) fn holds_for_results(hunt: &Hunt, results_in: bool, leave: bool) -> bool {
    !hunt.opts.observer && hunt.outcome() == Some(Outcome::Exited) && !results_in && !leave
}

/// Whether an evacuation starting where the hunter stands is called off:
/// too far from the map's extraction points. An observer leaves from anywhere.
pub(super) fn refuses_extraction(hunt: &Hunt, points: &ExtractionPoints) -> bool {
    let p = &hunt.player;
    !hunt.opts.observer && !points.allows([p.x, p.y, p.z])
}

pub(super) const WHITE: [f32; 4] = [0.92, 0.95, 0.9, 1.0];
pub(super) const GOLD_TEXT: [f32; 4] = [1.0, 0.9, 0.45, 1.0];

fn feed_color(kind: FeedKind) -> [f32; 4] {
    match kind {
        FeedKind::Kill => [0.9, 0.95, 0.75, 1.0],
        FeedKind::Death => [1.0, 0.55, 0.45, 1.0],
        FeedKind::Extract => [0.55, 0.85, 1.0, 1.0],
        FeedKind::Call => [1.0, 0.85, 0.5, 1.0],
        FeedKind::Roster => [0.75, 0.75, 0.75, 1.0],
    }
}

impl HuntView {
    /// A hosted hunt's lightning (shared-frame strikes) goes on to the clients.
    pub(super) fn share_strikes(&mut self, strikes: &[[f64; 2]]) {
        if let Some(obs) = self.observer.as_mut() {
            for s in strikes {
                obs.share_lightning(s[0], s[1]);
            }
        }
    }

    /// Turns what the session reported into feed lines and the results.
    pub(super) fn pump_session_events(&mut self, dt: f32) {
        self.mp_hud.feed.tick(dt);
        let Some(obs) = self.observer.as_mut() else {
            return;
        };
        // A supply bag waits where it fell: standing at it takes it.
        let p = &self.hunt.player;
        if self.hunt.death.is_none() && obs.pick_up_bag([p.x, p.y, p.z]) {
            self.hunt.weapons.resupply();
            self.message = Some(("Supply bag collected: ammunition restocked".to_owned(), 4.0));
        }
        let events = obs.drain_session_events();
        if events.is_empty() {
            return;
        }
        let local = obs.local_player();
        let obs = &*obs;
        let herd = &self.hunt.herd;
        let player = |p: u8| obs.player_label(p);
        let species = |r| {
            obs.species_ctype(r)
                .and_then(|c| herd.species.get(c))
                .map_or_else(|| "a creature".to_owned(), |s| s.info.name.clone())
        };
        let names = Names {
            local,
            player: &player,
            species: &species,
        };
        let mut results = None;
        for ev in &events {
            if let SessionEvent::HuntEnd(end) = ev {
                results = Some(HuntResults::from_end(end, local, &player));
            }
            self.mp_hud.feed.ingest(ev, &names);
        }
        if results.is_some() {
            self.mp_hud.results = results;
        }
    }

    /// F2 shows the scoreboard; Enter leaves the results.
    pub(super) fn session_keys(&mut self, input: &Input) {
        if self.observer.is_none() {
            return;
        }
        if input.pressed(KeyCode::F2) {
            self.mp_hud.board = !self.mp_hud.board;
        }
        if input.pressed(KeyCode::F4) && self.hunt.death.is_none() && !self.session_waits() {
            self.call_supply();
        }
        self.spectate_keys(input);
        self.admin_keys(input);
        if self.session_waits() && input.pressed(KeyCode::Enter) {
            self.leave_session();
        }
    }

    /// F4: a supply bag lands a step or two ahead of the hunter.
    fn call_supply(&mut self) {
        let p = &self.hunt.player;
        // The host takes a bag within 512 units of the hunter.
        let reach = 1.5 * c2_core::CELL;
        let at = [
            p.x + p.alpha.sin() * reach,
            p.y,
            p.z - p.alpha.cos() * reach,
        ];
        let Some(obs) = self.observer.as_mut() else {
            return;
        };
        let text = match obs.request_supply(at) {
            Ok(()) => "Supply drop called: walk to the bag".to_owned(),
            Err(e) => format!("No supply drop: {e}"),
        };
        self.message = Some((text, 4.0));
    }

    /// The hunter has left, or the hunt has ended: the results screen is up.
    pub(super) fn session_waits(&self) -> bool {
        self.mp_hud.results.is_some() || self.left_alive()
    }

    fn left_alive(&self) -> bool {
        self.hunt.outcome() == Some(Outcome::Exited)
    }

    /// Leaves for the menu; the host's leaving ends the hunt for everyone.
    pub(super) fn leave_session(&mut self) {
        if let Some(obs) = self.observer.as_mut() {
            if obs.is_host() && self.mp_hud.results.is_none() {
                if let Err(e) = obs.end_hunt_for_all() {
                    tracing::warn!("ending the hunt failed: {e:#}");
                }
            }
        }
        self.mp_hud.leave = true;
        if self.hunt.outcome().is_none() && self.hunt.death.is_none() {
            self.hunt.leave_now();
        }
    }

    /// A session hunter's death does not run through the single-player end of
    /// a hunt: it waits for the host's respawn and then comes back into the
    /// same hunt (herd, clock and score kept). Only a confirmed exit or the
    /// results end it. `true`: the death is the session's, `Flow` stays out.
    #[cfg(feature = "multiplayer")]
    pub(super) fn session_death(&mut self) -> bool {
        let Some(obs) = self.observer.as_ref() else {
            return false;
        };
        let watching = self.hunt.opts.observer;
        let step = death_step(
            !watching && self.hunt.death_pending(),
            self.mp_hud.results.is_some(),
            obs.respawn_held(),
        );
        if step == DeathStep::Revive {
            self.revive_in_session(obs.drop_point());
        }
        step != DeathStep::Flow
    }

    /// Whether `check_outcome` holds the end of the hunt back for the results.
    pub(super) fn holds_end_for_results(&self) -> bool {
        self.observer.is_some()
            && holds_for_results(&self.hunt, self.mp_hud.results.is_some(), self.mp_hud.leave)
    }

    /// An evacuation that starts away from the map's extraction points is
    /// called off, once, at its start.
    pub(super) fn gate_extraction(&mut self) {
        let Some(obs) = self.observer.as_ref() else {
            return;
        };
        if self.hunt.evacuation_seconds().is_none() {
            self.mp_hud.evac_judged = false;
            return;
        }
        if std::mem::replace(&mut self.mp_hud.evac_judged, true) {
            return;
        }
        if !refuses_extraction(&self.hunt, obs.extraction()) {
            return;
        }
        let p = &self.hunt.player;
        let here = [p.x, p.y, p.z];
        let cells = obs
            .extraction()
            .nearest(here)
            .map_or(0, |d| (d / f64::from(c2_core::CELL)).round() as i32);
        self.hunt.cancel_exit();
        self.mp_hud.evac_judged = false;
        self.message = Some((
            format!("Evacuation only at an extraction point ({cells} cells away)"),
            4.0,
        ));
    }

    /// Feed, scoreboard and results.
    pub(super) fn draw_session_hud(&self, screen: (u32, u32), scale: f32, out: &mut Vec<Sprite>) {
        let Some(obs) = self.observer.as_ref() else {
            return;
        };
        let hud = &self.mp_hud;
        // The feed, top right.
        let right = screen.0 as f32 - 12.0 * scale;
        for (i, line) in hud.feed.lines().iter().enumerate() {
            let w = self.hud.label_width(9.0 * scale, &line.text);
            let alpha = (line.ttl / 1.5).min(1.0);
            let mut c = feed_color(line.kind);
            c[3] = alpha;
            out.extend(self.hud.label(
                right - w,
                44.0 * scale + i as f32 * 13.0 * scale,
                9.0 * scale,
                c,
                &line.text,
            ));
        }
        if let Some(bag) = obs.own_bag() {
            let p = &self.hunt.player;
            let cells = (bag[0] - p.x).hypot(bag[2] - p.z) / c2_core::CELL;
            let text = format!("Supply bag: {:.0} cells", cells);
            let w = self.hud.label_width(9.0 * scale, &text);
            out.extend(self.hud.label(
                right - w,
                44.0 * scale + 7.0 * 13.0 * scale,
                9.0 * scale,
                GOLD_TEXT,
                &text,
            ));
        }
        self.draw_spectating(screen, scale, out);
        self.draw_admin(screen, scale, out);
        if let Some(r) = &hud.results {
            self.draw_results(screen, scale, r, out);
        } else if self.left_alive() {
            let rows = obs.scoreboard();
            self.draw_table(
                screen,
                scale,
                "EVACUATED - waiting for the others (Enter: leave)",
                &rows,
                out,
            );
        } else if hud.board {
            self.draw_table(
                screen,
                scale,
                "SCOREBOARD (F2: close)",
                &obs.scoreboard(),
                out,
            );
        }
    }

    fn draw_results(&self, screen: (u32, u32), scale: f32, r: &HuntResults, out: &mut Vec<Sprite>) {
        let title = format!(
            "HUNT OVER - {} ({}) - Enter: leave",
            r.reason_text(),
            r.time_text()
        );
        self.draw_table(screen, scale, &title, &r.rows, out);
        if let Some(w) = r
            .winner()
            .and_then(|p| r.rows.iter().find(|x| x.player == p))
        {
            let text = format!("Winner: {}", w.name);
            let tw = self.hud.label_width(12.0 * scale, &text);
            out.extend(self.hud.label(
                (screen.0 as f32 - tw) * 0.5,
                screen.1 as f32 * 0.2 + 4.0 * scale,
                12.0 * scale,
                GOLD_TEXT,
                &text,
            ));
        }
    }

    fn draw_table(
        &self,
        screen: (u32, u32),
        scale: f32,
        title: &str,
        rows: &[ScoreRow],
        out: &mut Vec<Sprite>,
    ) {
        let line_h = 14.0 * scale;
        let w = (420.0 * scale).min(screen.0 as f32 - 24.0 * scale);
        let h = (rows.len() as f32 + 3.0) * line_h;
        let x = (screen.0 as f32 - w) * 0.5;
        let y = screen.1 as f32 * 0.2 + 22.0 * scale;
        out.extend(self.hud.rect(x, y, w, h, [0.0, 0.0, 0.0, 0.7]));
        out.extend(self.hud.label(
            x + 8.0 * scale,
            y + 4.0 * scale,
            10.0 * scale,
            GOLD_TEXT,
            title,
        ));
        let px = 9.0 * scale;
        let top = y + 2.0 * line_h;
        out.extend(
            self.hud
                .label(x + 8.0 * scale, top - 2.0, px, [0.7; 4], "PLAYER"),
        );
        for (col, head) in [(0.62, "SCORE"), (0.8, "TROPHIES"), (0.93, "PING")] {
            out.extend(self.hud.label(x + w * col, top - 2.0, px, [0.7; 4], head));
        }
        for (i, row) in rows.iter().enumerate() {
            let ry = top + (i as f32 + 1.0) * line_h - 2.0;
            let c = if row.local { GOLD_TEXT } else { WHITE };
            out.extend(self.hud.label(x + 8.0 * scale, ry, px, c, &row.name));
            out.extend(
                self.hud
                    .label(x + w * 0.62, ry, px, c, &row.score.to_string()),
            );
            out.extend(
                self.hud
                    .label(x + w * 0.8, ry, px, c, &row.trophies.to_string()),
            );
            if row.ping > 0 {
                out.extend(
                    self.hud
                        .label(x + w * 0.93, ry, px, c, &row.ping.to_string()),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use c2_core::game::HuntInput;
    use c2_multiplayer::extraction::ExtractionPoints;
    use c2_multiplayer::hnet_proto::types::Pos;

    use super::{death_step, holds_for_results, refuses_extraction, DeathStep};
    use crate::hunt_view::flow::tests::hunt;

    #[test]
    fn a_session_death_waits_then_revives_and_never_ends_the_hunt() {
        assert_eq!(death_step(true, false, true), DeathStep::Wait);
        assert_eq!(death_step(true, false, false), DeathStep::Revive);
        assert_eq!(death_step(false, false, false), DeathStep::Flow);
        assert_eq!(death_step(true, true, false), DeathStep::Flow);
    }

    #[test]
    fn a_hunter_who_left_waits_for_the_results_and_an_observer_does_not() {
        for observer in [false, true] {
            let (area, mut hunt) = hunt();
            hunt.opts.session = true;
            hunt.opts.observer = observer;
            assert!(!holds_for_results(&hunt, false, false), "still hunting");
            hunt.leave_now();
            for _ in 0..410 {
                hunt.tick(&area, &[], &HuntInput::default(), 10, &mut Vec::new());
            }
            assert!(hunt.outcome().is_some());
            assert_eq!(holds_for_results(&hunt, false, false), !observer);
            assert!(!holds_for_results(&hunt, true, false), "the results are in");
            assert!(!holds_for_results(&hunt, false, true), "asked to leave");
        }
    }

    #[test]
    fn only_a_hunter_is_kept_from_leaving_away_from_the_extraction_points() {
        let (_, mut hunt) = hunt();
        hunt.opts.session = true;
        let p = &hunt.player;
        let at = |cells: f32| {
            let s = c2_core::frame::shared([p.x + cells * c2_core::CELL, p.y, p.z]);
            ExtractionPoints {
                points: vec![Pos::from_units(s[0], s[1], s[2])],
                fixed_exit: true,
            }
        };
        let (near, far) = (at(2.0), at(20.0));
        assert!(!refuses_extraction(&hunt, &near));
        assert!(refuses_extraction(&hunt, &far));
        hunt.opts.observer = true;
        assert!(!refuses_extraction(&hunt, &far));
    }
}
