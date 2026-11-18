//! The Advanced DHC OS UI's map previews: an area's low-resolution relief
//! (`relief.rs`: its heights every 8 cells, no objects) turning slowly in
//! the carousel. Every area the carousel shows is drawn in 3D, the
//! neighbours too, however fast it is browsed; a relief is built on first
//! use, on a worker thread so browsing never waits for a map to be read,
//! and kept for the pack's session, so coming back to a map shows it at
//! once. The menu picture stands in only for a map that can't be built;
//! while one builds, its box is dark.
//!
//! Previews are built from the map files alone: nothing here touches a
//! hunt, its state or its random numbers.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use c2_core::model::PreparedModel;

use super::viewer::{Subject, Viewer};
use crate::gpu::Gpu;

/// Reliefs kept (each a 129x129 grid and its texture, well under 1 MB).
/// More than the carousel and its look-ahead ask for at once.
const KEEP: usize = 12;

/// A relief being built: the area (its column item) and the worker's answer.
struct Build {
    item: usize,
    rx: Receiver<Option<PreparedModel>>,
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
    /// Built reliefs by column item, the latest used last.
    cache: Vec<(usize, Viewer)>,
    build: Option<Build>,
    /// Areas whose relief can't be built (their picture stands in).
    failed: Vec<usize>,
    /// Build on the calling thread (a screenshot takes one frame).
    pub(in crate::menu) inline: bool,
}

impl Previews {
    /// Keeps the previews of `want` (column items with their map files,
    /// most urgent first) coming: built ones are used, the rest are asked
    /// of the worker, one at a time. The carousel's visible areas and the
    /// ones it is heading for are wanted; empty: nothing is previewed.
    pub(in crate::menu) fn update(&mut self, gpu: &Gpu, dt: f32, want: &[(usize, PathBuf)]) {
        self.poll(gpu);
        for (item, _) in want.iter().rev() {
            self.touch(*item);
        }
        for (item, map) in want {
            self.ask(gpu, *item, map.clone());
        }
        for (_, w) in &mut self.cache {
            w.spin(dt);
        }
    }

    /// The relief of area `item`, if it is built.
    pub(in crate::menu) fn viewer(&mut self, item: usize) -> Option<&mut Viewer> {
        self.cache
            .iter_mut()
            .find(|(i, _)| *i == item)
            .map(|(_, w)| w)
    }

    /// Where area `item`'s preview stands.
    pub(in crate::menu) fn state(&self, item: usize) -> State {
        if self.cache.iter().any(|(i, _)| *i == item) {
            State::Ready
        } else if self.failed.contains(&item) {
            State::Failed
        } else {
            State::Pending
        }
    }

    /// Whether area `item`'s preview is still being built.
    pub(in crate::menu) fn building(&self, item: usize) -> bool {
        self.build.as_ref().is_some_and(|b| b.item == item)
    }

    /// Marks `item` as used now, so it is the last to be dropped.
    fn touch(&mut self, item: usize) {
        if let Some(k) = self.cache.iter().position(|(i, _)| *i == item) {
            let entry = self.cache.remove(k);
            self.cache.push(entry);
        }
    }

    /// Starts building area `item`'s relief, unless it is built, failed,
    /// or another build runs (one at a time).
    fn ask(&mut self, gpu: &Gpu, item: usize, map: PathBuf) {
        let known = self.state(item) != State::Pending;
        if known || self.build.is_some() {
            return;
        }
        if self.inline {
            match crate::menu::specimens::relief(&map) {
                Some(m) => self.keep(gpu, item, m),
                None => self.failed.push(item),
            }
            return;
        }
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("dhc-preview".into())
            .spawn(move || {
                let _ = tx.send(crate::menu::specimens::relief(&map));
            });
        match spawned {
            Ok(_) => self.build = Some(Build { item, rx }),
            Err(e) => {
                tracing::warn!("map preview worker: {e}");
                self.failed.push(item);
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
        let item = b.item;
        self.build = None;
        match got {
            Some(model) => self.keep(gpu, item, model),
            None => self.failed.push(item),
        }
    }

    /// Keeps a built relief, dropping the least recently used past KEEP.
    fn keep(&mut self, gpu: &Gpu, item: usize, model: PreparedModel) {
        let mut viewer = Viewer::new(gpu, Subject::Terrain(model));
        // The whole island in the carousel's box, corners and all.
        viewer.back_off(1.45);
        if self.cache.len() >= KEEP {
            self.cache.remove(0);
        }
        self.cache.push((item, viewer));
    }
}
