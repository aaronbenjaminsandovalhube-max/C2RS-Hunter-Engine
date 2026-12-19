//! Missions on PC and Android: what the terminal is offered, starting a
//! mission hunt with its locked loadout, and paying for an unlock. The
//! rules are `c2_core::dhc::missions` and `c2_core::game::mission`; this
//! reads the pack's `_WORLD.TXT` and writes the hunter's files.

use c2_core::dhc::missions::Missions;
use c2_core::dhc::terminal::{Action, MainItem};
use c2_core::game::{HuntRecord, MissionUnlock};

use super::*;

impl Menu {
    /// The pack's missions this build can play, read once: those whose
    /// map, animals and weapons the menu's lists have.
    pub(in crate::menu) fn missions(&self) -> &Missions {
        self.missions_cache.get_or_init(|| {
            let bytes = find_file(
                &self.huntdat,
                c2_formats::world::PATH.trim_start_matches("HUNTDAT/"),
            )
            .and_then(|p| std::fs::read(p).ok());
            let mut m = bytes
                .map(|b| Missions::from_world(&c2_formats::world::World::parse(&b)))
                .unwrap_or_default();
            let (cat, _) = catalog::catalog(&self.columns, &self.areas);
            m.retain_playable(&cat);
            m
        })
    }

    /// Whether the pack has a mission to offer.
    pub(in crate::menu) fn has_missions(&self) -> bool {
        !self.missions().is_empty() && self.me().is_some()
    }

    /// Gives the open terminal the missions and the signed-in hunter's
    /// records (read again: a hunt may have just changed them).
    pub(super) fn refresh_missions(&mut self) {
        let Some(reg) = self.me().map(|p| p.reg_number) else {
            return;
        };
        self.record = save::load_record(reg);
        let missions = self.missions().clone();
        let state = self.record.missions.clone();
        let score = self.me().map_or(0, |s| s.score);
        if let Some(v) = &mut self.term {
            v.term.score = score;
            v.term.offer_missions(missions, state);
        }
    }

    /// The original menu's MISSIONS: opens the terminal's Missions screen.
    pub(in crate::menu) fn open_missions_screen(&mut self) {
        if self.term.is_none() {
            self.term = Some(self.build_terminal(false));
        }
        self.refresh_missions();
        let Some(v) = &mut self.term else { return };
        let t = &mut v.term;
        if t.screen != c2_core::dhc::terminal::Screen::Main {
            t.act(Action::Back);
        }
        if let Some(i) = t.main_items().iter().position(|&m| m == MainItem::Missions) {
            t.act(Action::Pick(i));
            self.missions_from_classic = true;
            self.screen = Screen::Terminal;
        }
    }

    /// Starts mission `index` of the terminal's list: the hunt with its
    /// locked loadout, its entry and its rules.
    pub(super) fn start_mission(&mut self, index: usize) {
        let Some(v) = &self.term else { return };
        let (Some(m), Some(l)) = (v.term.missions(), v.term.mission_loadout(index)) else {
            return;
        };
        let Some(plan) = m.plan(index) else { return };
        self.missions_from_classic = false;
        self.deploy(&l);
        if let Some(setup) = &mut self.launch {
            setup.mission = Some(plan);
        }
    }

    /// Pays for the unlock of mission `index`, once and for good: the
    /// record line and the debited account go through the save queue
    /// together, so a failure keeps both and retries.
    pub(super) fn unlock_mission(&mut self, index: usize, cost: i32, hide: bool) {
        let Some(id) = self
            .term
            .as_ref()
            .and_then(|v| v.term.missions())
            .and_then(|m| m.list.get(index))
            .map(|e| e.mission.id.clone())
        else {
            return;
        };
        let Some(me) = self.me_mut() else { return };
        me.score = me.score.saturating_sub(cost);
        let room = me.clone();
        let sav = save::slot_path(room.reg_number);
        let rec = sav.with_extension("rec");
        let lines = HuntRecord {
            unlock: Some(MissionUnlock {
                id,
                hide_warning: hide,
            }),
            ..HuntRecord::default()
        };
        {
            use crate::save::pending::{lock, queue};
            let mut q = lock(queue());
            q.push((&sav, &rec), Some(room), Some(lines), false);
            let _ = q.flush(false);
        }
        if let Some(v) = &mut self.term {
            v.term.apply_unlock(index, cost, hide);
        }
    }
}
