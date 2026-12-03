//! The Advanced DHC OS UI's hunt preparation (PC and Android; spec
//! `ADVANCEDDHCOS.md`): its stages and each stage's carousel, over the
//! terminal's own setup state. The picks, the committed map, the rules and
//! the refusals stay the [`Terminal`]'s: every pick goes through its
//! actions, so the advanced UI starts exactly the hunts the terminal does.
//! This adds only what the presentation needs: which stage shows, and
//! where each carousel has scrolled to. A stage's highlighted item is the
//! terminal's focused row of that list ([`Terminal::rows`]), so going back
//! to a stage finds its highlight and scroll where they were.
//!
//! No rendering, no I/O, no randomness: previewing never touches the hunt.

use alloc::vec::Vec;

use super::beep::Beep;
use super::terminal::{Action, Screen, Terminal};
use super::{Group, Tab};

/// How fast a carousel catches up with its highlight (per second): about
/// a quarter of a second to settle.
const EASE: f32 = 14.0;
/// Closer than this (in items), a carousel snaps onto its highlight.
const SNAP: f32 = 0.002;
/// How fast the stages slide into one another (per second): about half a
/// second to settle.
const SLIDE_EASE: f32 = 9.0;

/// The preparation's stages, in order. The World stage (map groups,
/// spec §14) shows only when the instance defines Worlds; without them
/// the preparation opens on the map stage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    World,
    Map,
    Dinos,
    Guns,
    Gear,
}

impl Stage {
    pub const ALL: [Stage; 5] = [
        Stage::World,
        Stage::Map,
        Stage::Dinos,
        Stage::Guns,
        Stage::Gear,
    ];

    /// The terminal list the stage picks from. The World stage picks no
    /// item: it narrows the areas, so its list is theirs.
    pub fn tab(self) -> Tab {
        match self {
            Stage::World | Stage::Map => Tab::Area,
            Stage::Dinos => Tab::Targets,
            Stage::Guns => Tab::Arms,
            Stage::Gear => Tab::Gear,
        }
    }

    /// The stage that picks from list `tab`.
    pub fn of(tab: Tab) -> Stage {
        match tab {
            Tab::Area => Stage::Map,
            Tab::Targets => Stage::Dinos,
            Tab::Arms => Stage::Guns,
            Tab::Gear => Stage::Gear,
        }
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn next(self) -> Option<Stage> {
        Stage::ALL.get(self.index() + 1).copied()
    }

    pub fn prev(self) -> Option<Stage> {
        self.index().checked_sub(1).map(|i| Stage::ALL[i])
    }
}

/// What the player asks of the preparation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrepAction {
    /// The carousel's previous / next item (it wraps round).
    Prev,
    Next,
    /// Highlight item `i` (a click on a neighbour): a catalog index of the
    /// stage's list, or on the World stage a World's (`Rules::groups`).
    Highlight(usize),
    /// Enter, the pad's R, a click on the centre or the action button: on
    /// the World stage, choose the highlighted World; on the map stage,
    /// use the highlighted map; on the equipment stage,
    /// pick the row; on the others, go on to the next stage.
    Commit,
    /// Space, the pad's A: add the highlighted item to the hunt, or take
    /// it out again. On the World and map stages it commits.
    Add,
    /// Take item `i` of list `tab` out of the hunt (the loadout record).
    Remove(Tab, usize),
    /// The previous stage; from the first, the terminal's main menu.
    Back,
    /// A click on a stage's name at the top: go to that stage (any, in
    /// either direction).
    GoTo(Stage),
    /// A click on the corporation's name: the terminal's main menu, from
    /// any stage.
    Home,
}

/// The preparation's own state: the stage shown, each carousel's
/// scroll, in places round its ring (fractional while it moves), and the
/// World chosen.
#[derive(Debug, Clone, PartialEq)]
pub struct Prep {
    pub stage: Stage,
    scroll: [f32; 5],
    /// Where the stages' slide has got to, in stages (fractional while
    /// one moves out and the next comes in).
    slide: f32,
    /// The World highlighted on the World stage (`Rules::groups` index).
    world_row: usize,
    /// The World chosen; the map carousel shows only its maps. None: not
    /// chosen yet, or the instance has no Worlds.
    pub world: Option<usize>,
}

impl Default for Prep {
    fn default() -> Self {
        Prep {
            stage: Stage::Map,
            scroll: [0.0; 5],
            slide: Stage::Map.index() as f32,
            world_row: 0,
            world: None,
        }
    }
}

/// The way from `from` to `to` round a ring of `n` items, the short way
/// (ties go forwards): in `(-n/2, n/2]`.
pub fn ring_delta(from: f32, to: f32, n: usize) -> f32 {
    if n == 0 {
        return 0.0;
    }
    let n = n as f32;
    let mut d = libm::fmodf(to - from, n);
    if d > n / 2.0 {
        d -= n;
    } else if d <= -n / 2.0 {
        d += n;
    }
    d
}

/// The share of the starting balance `score` still left with `remaining`
/// points, 0..=1: what colours the points remaining (spec §8), so spending
/// 18,000 of 20,000 warns harder than spending 20 of 100. An account of
/// nothing counts as whole until it goes below zero.
pub fn points_left(score: i32, remaining: i32) -> f32 {
    if score > 0 {
        (remaining as f32 / score as f32).clamp(0.0, 1.0)
    } else if remaining >= 0 {
        1.0
    } else {
        0.0
    }
}

/// Deploys as a hunt (`observer` false) or as an observer, the two launch
/// buttons of the equipment stage; the terminal's checks decide, and a
/// refusal leaves its observer setting as it was. The beep it makes.
pub fn launch(term: &mut Terminal, observer: bool) -> Option<Beep> {
    let was = term.observer;
    if was != observer {
        term.act(Action::ToggleObserver);
    }
    let beep = term.act_beep(Action::Deploy);
    if term.screen == Screen::Setup && was != observer {
        term.act(Action::ToggleObserver);
    }
    beep
}

impl Prep {
    /// The preparation opening on `term`'s setup: the World stage when the
    /// instance has Worlds (the committed map's highlighted), else the map
    /// stage; every carousel at rest on its highlight.
    pub fn enter(&mut self, term: &mut Terminal) {
        let groups = self.groups(term);
        self.world = None;
        self.world_row = groups
            .iter()
            .position(|g| g.areas.contains(&term.area))
            .unwrap_or(0);
        self.stage = if groups.is_empty() {
            Stage::Map
        } else {
            Stage::World
        };
        self.slide = self.stage.index() as f32;
        term.rows[Tab::Area.index()] = term.area;
        if term.screen == Screen::Setup {
            term.act(Action::Tab(Tab::Area));
        }
        for s in Stage::ALL {
            self.keep_highlight(term, s);
            self.scroll[s.index()] = self.place(term, s).unwrap_or(0) as f32;
        }
    }

    /// The Worlds of `term`'s rules, then "Other maps" (empty: none).
    pub fn groups(&self, term: &Terminal) -> Vec<Group> {
        term.rules.groups(&term.cat)
    }

    /// The items `stage`'s carousel shows, in order: catalog indices of its
    /// list (on the World stage, Worlds). The map stage shows the chosen
    /// World's maps; the dinosaur and gun stages leave out what the
    /// committed map hides (another World's exclusives) or does not issue
    /// (its island's animal and weapon lists).
    pub fn ring(&self, term: &Terminal, stage: Stage) -> Vec<usize> {
        let (cat, tab) = (&term.cat, stage.tab());
        let all = 0..cat.list(tab).len();
        match stage {
            Stage::World => (0..self.groups(term).len()).collect(),
            Stage::Map => match self
                .world
                .and_then(|w| self.groups(term).into_iter().nth(w))
            {
                Some(g) => g.areas,
                None => all.collect(),
            },
            Stage::Dinos | Stage::Guns => all
                .filter(|&i| term.rules.offers(cat, term.area, tab, i))
                .collect(),
            Stage::Gear => all.collect(),
        }
    }

    /// The highlighted item of `stage` (on the World stage, a World).
    pub fn highlight(&self, term: &Terminal, stage: Stage) -> usize {
        match stage {
            Stage::World => self.world_row,
            _ => term.rows[stage.tab().index()],
        }
    }

    fn set_highlight(&mut self, term: &mut Terminal, stage: Stage, i: usize) {
        match stage {
            Stage::World => self.world_row = i,
            _ => term.rows[stage.tab().index()] = i,
        }
    }

    /// The highlight's place round `stage`'s ring (none: not on it).
    pub fn place(&self, term: &Terminal, stage: Stage) -> Option<usize> {
        let h = self.highlight(term, stage);
        self.ring(term, stage).iter().position(|&i| i == h)
    }

    /// Moves `stage`'s highlight onto its ring when it is off it (a World
    /// chosen without it, a map that hides it): to the committed map on
    /// the map stage when it is there, else the ring's first item.
    fn keep_highlight(&mut self, term: &mut Terminal, stage: Stage) {
        let ring = self.ring(term, stage);
        let h = self.highlight(term, stage);
        if ring.is_empty() || ring.contains(&h) {
            return;
        }
        let to = if stage == Stage::Map && ring.contains(&term.area) {
            term.area
        } else {
            ring[0]
        };
        self.set_highlight(term, stage, to);
        self.scroll[stage.index()] = self.place(term, stage).unwrap_or(0) as f32;
    }

    /// Each item `stage`'s carousel shows, with how far it sits from the
    /// centre, in places (negative: to the left).
    pub fn placed(&self, term: &Terminal, stage: Stage) -> Vec<(usize, f32)> {
        let ring = self.ring(term, stage);
        let n = ring.len();
        let at = self.scroll(stage);
        ring.into_iter()
            .enumerate()
            .map(|(k, i)| (i, ring_delta(at, k as f32, n)))
            .collect()
    }

    /// How far item `i` of `stage` sits from the carousel's centre (none:
    /// not on its ring).
    pub fn offset(&self, term: &Terminal, stage: Stage, i: usize) -> Option<f32> {
        self.placed(term, stage)
            .into_iter()
            .find(|(x, _)| *x == i)
            .map(|(_, o)| o)
    }

    /// Where `stage`'s carousel has scrolled to, in items.
    pub fn scroll(&self, stage: Stage) -> f32 {
        self.scroll[stage.index()]
    }

    /// How far `stage` sits from the middle of the screen while the
    /// stages slide, in screens: 0 when it is the one shown, negative
    /// for one that has gone off to the left, positive for one still to
    /// come in from the right.
    pub fn stage_offset(&self, stage: Stage) -> f32 {
        stage.index() as f32 - self.slide
    }

    /// The stages on screen while they slide, each with its
    /// `stage_offset`: the one shown, and the one going out or coming in.
    pub fn shown(&self) -> impl Iterator<Item = (Stage, f32)> + '_ {
        Stage::ALL
            .into_iter()
            .map(|s| (s, self.stage_offset(s)))
            .filter(|(_, d)| d.abs() < 1.0)
    }

    /// How lit `stage`'s models are while it slides at `d` screens
    /// (`stage_offset`): the equipment list rises over the armoury, so
    /// the models, drawn over the list, go dark before it is there.
    pub fn dim(&self, stage: Stage, d: f32) -> f32 {
        if stage == Stage::Gear || self.stage_offset(Stage::Gear).abs() >= 1.0 {
            1.0
        } else {
            (1.0 - 2.0 * d.abs()).clamp(0.0, 1.0)
        }
    }

    /// Whether the stages are still sliding.
    pub fn sliding(&self) -> bool {
        (self.stage.index() as f32 - self.slide).abs() >= SNAP
    }

    /// Whether `stage`'s carousel is at rest on its highlight.
    pub fn settled(&self, term: &Terminal, stage: Stage) -> bool {
        let n = self.ring(term, stage).len();
        let h = self.place(term, stage).unwrap_or(0) as f32;
        ring_delta(self.scroll(stage), h, n).abs() < SNAP
    }

    /// Moves the carousels on by `dt` seconds towards their highlights.
    pub fn step(&mut self, term: &Terminal, dt: f32) {
        let k = 1.0 - libm::expf(-EASE * dt.max(0.0));
        let to = self.stage.index() as f32;
        let d = to - self.slide;
        self.slide = if d.abs() < SNAP {
            to
        } else {
            self.slide + d * (1.0 - libm::expf(-SLIDE_EASE * dt.max(0.0)))
        };
        for s in Stage::ALL {
            let n = self.ring(term, s).len();
            let h = self.place(term, s).unwrap_or(0) as f32;
            let pos = &mut self.scroll[s.index()];
            let d = ring_delta(*pos, h, n);
            *pos = if d.abs() < SNAP {
                *pos + d
            } else {
                *pos + d * k
            };
            if n > 0 {
                let r = libm::fmodf(*pos, n as f32);
                *pos = if r < 0.0 { r + n as f32 } else { r };
            }
        }
    }

    /// Follows the terminal's list when something else changed it (the
    /// terminal's own setup screen, standing in for a stage not built yet).
    pub fn follow(&mut self, term: &Terminal) {
        self.stage = Stage::of(term.tab);
    }

    /// Does `a`; the beep it makes, as the terminal's (none: nothing
    /// changed).
    pub fn act(&mut self, term: &mut Terminal, a: PrepAction) -> Option<Beep> {
        if term.screen != Screen::Setup {
            return None;
        }
        let stage = self.stage;
        let tab = stage.tab();
        let ring = self.ring(term, stage);
        let n = ring.len();
        let h = self.highlight(term, stage);
        let at = ring.iter().position(|&i| i == h).unwrap_or(0);
        match a {
            PrepAction::Prev | PrepAction::Next if n > 1 => {
                let to = if a == PrepAction::Next {
                    (at + 1) % n
                } else {
                    (at + n - 1) % n
                };
                self.set_highlight(term, stage, ring[to]);
                Some(Beep::Tick)
            }
            PrepAction::Highlight(i) if ring.contains(&i) && i != h => {
                self.set_highlight(term, stage, i);
                Some(Beep::Tick)
            }
            PrepAction::Commit | PrepAction::Add if stage == Stage::World => {
                if n == 0 {
                    return None;
                }
                self.world = Some(h);
                self.go(term, Stage::Map);
                Some(Beep::Select)
            }
            PrepAction::Commit | PrepAction::Add if stage == Stage::Map => {
                if n == 0 {
                    return None;
                }
                self.pick(term, tab, h).or_else(|| {
                    (term.area == h).then(|| {
                        self.go(term, Stage::Dinos);
                        Beep::Select
                    })
                })
            }
            // The equipment stage is a list with no stage after it: Enter
            // picks the highlighted row, as Space does.
            PrepAction::Commit if stage == Stage::Gear => self.act(term, PrepAction::Add),
            PrepAction::Commit => {
                let next = stage.next()?;
                self.go(term, next);
                Some(Beep::Select)
            }
            PrepAction::Add if n > 0 => self.pick(term, tab, h).or(Some(Beep::Select)),
            PrepAction::Remove(t, i) if t != Tab::Area && term.picked(t, i) => {
                self.pick(term, t, i).or(Some(Beep::Back))
            }
            PrepAction::GoTo(s)
                if s != stage && (s != Stage::World || !self.groups(term).is_empty()) =>
            {
                self.go(term, s);
                Some(Beep::Select)
            }
            PrepAction::Home => term.act_beep(Action::Back),
            PrepAction::Back => match stage.prev() {
                Some(Stage::World) if self.groups(term).is_empty() => term.act_beep(Action::Back),
                Some(s) => {
                    self.go(term, s);
                    Some(Beep::Back)
                }
                None => term.act_beep(Action::Back),
            },
            _ => None,
        }
    }

    /// Picks (or drops) item `i` of `tab` through the terminal, keeping the
    /// terminal on the stage's list. The refusal beep, if refused.
    fn pick(&mut self, term: &mut Terminal, tab: Tab, i: usize) -> Option<Beep> {
        let (row, list) = (term.rows[tab.index()], term.tab);
        term.act(Action::Tab(tab));
        let beep = term.act_beep(Action::Pick(i));
        term.rows[tab.index()] = row;
        term.act(Action::Tab(list));
        beep.filter(|b| *b == Beep::Refuse)
    }

    fn go(&mut self, term: &mut Terminal, s: Stage) {
        self.stage = s;
        term.act(Action::Tab(s.tab()));
        self.keep_highlight(term, s);
    }
}
