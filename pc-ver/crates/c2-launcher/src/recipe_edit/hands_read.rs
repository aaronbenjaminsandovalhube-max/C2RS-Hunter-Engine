//! The instance's weapons for the hands editor, read off the UI thread
//! from its combined game (`jobs::balance::read_hands_weapons`).

use std::sync::Arc;

use c2_mods::hands_list::HandsWeapon;

use crate::jobs::balance::Instance;

/// The weapons of one instance, and the read that makes them.
#[derive(Default)]
pub(super) struct Weapons {
    /// In the game's menu order, and the instance they were read for.
    list: Option<(Instance, Arc<Vec<HandsWeapon>>)>,
    /// A read of this instance is running.
    reading: Option<Instance>,
    error: Option<String>,
}

impl Weapons {
    /// The list for `i`, read in the background when it is not there (the
    /// instance changed, or nothing was read yet).
    pub(super) fn get(
        &mut self,
        i: &Instance,
        handle: &mut crate::jobs::Handle,
    ) -> Option<Arc<Vec<HandsWeapon>>> {
        if let Some((of, list)) = &self.list {
            if of == i {
                return Some(list.clone());
            }
        }
        if self.reading.is_none() && self.error.is_none() && !handle.busy() {
            let job = i.clone();
            match handle.start_task("Reading the instance's weapons", move |_| {
                crate::jobs::balance::read_hands_weapons(job)
            }) {
                Ok(()) => self.reading = Some(i.clone()),
                Err(e) => self.error = Some(e),
            }
        }
        None
    }

    /// The model ids of the last list read, whichever instance it was for.
    pub(super) fn cached_ids(&self) -> Option<std::collections::BTreeSet<String>> {
        let (_, list) = self.list.as_ref()?;
        Some(list.iter().filter_map(|w| w.id.clone()).collect())
    }

    pub(super) fn reading(&self) -> bool {
        self.reading.is_some()
    }

    pub(super) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Drops the list and any error: read again on the next `get`.
    pub(super) fn forget(&mut self) {
        self.list = None;
        self.error = None;
    }

    pub(super) fn arrived(&mut self, list: Vec<HandsWeapon>) {
        if let Some(i) = self.reading.take() {
            self.list = Some((i, Arc::new(list)));
            self.error = None;
        }
    }

    pub(super) fn failed(&mut self, error: &str) {
        if self.reading.take().is_some() {
            self.error = Some(error.into());
        }
    }
}
