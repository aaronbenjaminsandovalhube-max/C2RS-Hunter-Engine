//! The Advanced DHC OS UI's 3D previews, one per item of a carousel: an
//! area's low-resolution relief (`relief.rs`: its heights every 8 cells,
//! no objects) turning slowly, or a dinosaur's own model with its first
//! animation playing. Every item the carousel shows is drawn in 3D, the
//! neighbours too, however fast it is browsed; a preview is built on
//! first use, on a worker thread so browsing never waits for a file to be
//! read, and kept for the pack's session, so coming back to an item shows
//! it at once. The menu picture stands in only for an item that can't be
//! built; while one builds, its box is dark.
//!
//! Previews are built from the game's files alone: nothing here touches a
//! hunt, its state or its random numbers.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use c2_core::dhc::Tab;
use c2_formats::hands::Hands;

use super::viewer::{Subject, Viewer};
use crate::gpu::Gpu;

/// Reliefs kept (each a 129x129 grid and its texture, well under 1 MB).
/// More than the carousel and its look-ahead ask for at once.
const KEEP: usize = 12;

/// A preview's place: its list and its column item.
type Key = (Tab, usize);

/// What a preview is built from: a file, and for a weapon the hand
/// overrides that decide what is left of the model.
#[derive(Clone)]
pub(in crate::menu) enum Source {
    /// An area's map file.
    Area(PathBuf),
    /// An animal's model file.
    Animal(PathBuf),
    /// A weapon's model file, and the hands to hide.
    Weapon(PathBuf, Hands),
}

/// A preview being built: whose, and the worker's answer.
struct Build {
    key: Key,
    rx: Receiver<Option<Subject>>,
}

/// Where an area's preview stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::menu) enum State {
    /// Drawn in 3D.
    Ready,
    /// Not built yet (queued or building).
    Pending,
    /// Can't be built: its picture stands in.
    Failed,
}

#[derive(Default)]
pub(in crate::menu) struct Previews {
    /// Built previews, the latest used last.
    cache: Vec<(Key, Viewer)>,
    build: Option<Build>,
    /// Items whose preview can't be built (their picture stands in).
    failed: Vec<Key>,
    /// Build on the calling thread (a screenshot takes one frame).
    pub(in crate::menu) inline: bool,
    /// Previews built so far, dropped ones too (`menu-parity` checks the
    /// carousels really previewed).
    pub(in crate::menu) built: usize,
}

impl Previews {
    /// Keeps the previews of `want` (list, column item and file, most
    /// urgent first) coming: built ones are used, the rest are asked of
    /// the worker, one at a time. The carousel's visible items and the
    /// ones it is heading for are wanted; empty: nothing is previewed.
    /// Reliefs all turn; of the animals only `live` does, with its
    /// animation playing, and the others hold still.
    pub(in crate::menu) fn update(
        &mut self,
        gpu: &Gpu,
        dt: f32,
        want: &[(Tab, usize, Source)],
        live: Option<usize>,
    ) {
        self.poll(gpu);
        for (tab, item, _) in want.iter().rev() {
            self.touch((*tab, *item));
        }
        for (tab, item, source) in want {
            self.ask(gpu, (*tab, *item), source.clone());
        }
        for ((tab, item), w) in &mut self.cache {
            if matches!(tab, Tab::Area | Tab::Arms) {
                w.spin(dt);
            } else if live == Some(*item) {
                w.spin(dt);
                w.animate(gpu, dt);
            } else {
                w.animate(gpu, 0.0);
            }
        }
    }

    /// The preview of item `item` of list `tab`, if it is built.
    pub(in crate::menu) fn viewer(&mut self, tab: Tab, item: usize) -> Option<&mut Viewer> {
        self.cache
            .iter_mut()
            .find(|(k, _)| *k == (tab, item))
            .map(|(_, w)| w)
    }

    /// Where an item's preview stands.
    pub(in crate::menu) fn state(&self, tab: Tab, item: usize) -> State {
        let key = (tab, item);
        if self.cache.iter().any(|(k, _)| *k == key) {
            State::Ready
        } else if self.failed.contains(&key) {
            State::Failed
        } else {
            State::Pending
        }
    }

    /// Whether an item's preview is still being built.
    pub(in crate::menu) fn building(&self, tab: Tab, item: usize) -> bool {
        self.build.as_ref().is_some_and(|b| b.key == (tab, item))
    }

    /// Marks `key` as used now, so it is the last to be dropped.
    fn touch(&mut self, key: Key) {
        if let Some(k) = self.cache.iter().position(|(i, _)| *i == key) {
            let entry = self.cache.remove(k);
            self.cache.push(entry);
        }
    }

    /// Starts building `key`'s preview from `path`, unless it is built,
    /// failed, or another build runs (one at a time).
    fn ask(&mut self, gpu: &Gpu, key: Key, source: Source) {
        let known = self.state(key.0, key.1) != State::Pending;
        if known || self.build.is_some() {
            return;
        }
        if self.inline {
            match subject(&source) {
                Some(s) => self.keep(gpu, key, s),
                None => self.failed.push(key),
            }
            return;
        }
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("dhc-preview".into())
            .spawn(move || {
                let _ = tx.send(subject(&source));
            });
        match spawned {
            Ok(_) => self.build = Some(Build { key, rx }),
            Err(e) => {
                tracing::warn!("preview worker: {e}");
                self.failed.push(key);
            }
        }
    }

    /// Takes in a finished build.
    fn poll(&mut self, gpu: &Gpu) {
        let Some(b) = &self.build else { return };
        let got = match b.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => None,
        };
        let key = b.key;
        self.build = None;
        match got {
            Some(s) => self.keep(gpu, key, s),
            None => self.failed.push(key),
        }
    }

    /// Keeps a built preview, dropping the least recently used past KEEP.
    fn keep(&mut self, gpu: &Gpu, key: Key, subject: Subject) {
        self.built += 1;
        let mut viewer = Viewer::new(gpu, subject);
        // The whole island, or the whole animal, in the carousel's box.
        viewer.back_off(if key.0 == Tab::Area { 1.45 } else { 1.25 });
        if self.cache.len() >= KEEP {
            self.cache.remove(0);
        }
        self.cache.push((key, viewer));
    }
}

/// What a preview shows, read from its source.
fn subject(source: &Source) -> Option<Subject> {
    use crate::menu::specimens;
    match source {
        Source::Area(p) => specimens::relief(p).map(Subject::Terrain),
        Source::Animal(p) => specimens::read_car_file(p).map(Subject::Animal),
        Source::Weapon(p, hands) => specimens::arm_car(p, hands).map(Subject::Weapon),
    }
}
