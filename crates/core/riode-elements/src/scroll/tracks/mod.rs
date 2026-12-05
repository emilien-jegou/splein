// Responsibility: `ScrollTrack` — the app-owned handle over one axis of track geometry: shared reads,
// writes that bump an epoch, and the structural edit log a positional container replays.

mod imports {
    pub(super) use riode_core::reactive::hooks::{
        current_scope, next_slot, no_scope, recall_value, remember_value,
    };
    pub(super) use riode_core::reactive::use_signal;
    pub(super) use riode_core::reactive::Signal;
    pub(super) use std::cell::RefCell;
    pub(super) use std::rc::Rc;
}

mod geometry;
mod hook;

use geometry::Geometry;
use imports::*;
pub use hook::use_scroll_tracks;

/// One structural change to a track axis, kept until a container replays it.
///
/// Insert and remove are the same gesture an app makes on any list ("insert row above", "prepend a
/// page"), and they are the only edits that move *indices* — a `set` changes geometry and needs no
/// replay, because no cell changed which row it is.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TrackEdit {
    /// `n` tracks appeared at `at`: every index at or above it moves up by `n`.
    Insert {
        /// First inserted index.
        at: usize,
        /// How many tracks were inserted.
        n: usize,
    },
    /// `n` tracks disappeared starting at `at`: `at..at + n` no longer exist, and every index at or
    /// above `at + n` moves down by `n`.
    Remove {
        /// First removed index.
        at: usize,
        /// How many tracks were removed.
        n: usize,
    },
}

/// One axis of track geometry: a default size plus sparse overrides, queried in `O(log k)`.
///
/// A spreadsheet's columns are per column and uneven, and there are 16 384 of them. A dense
/// `Vec<f32>` costs the full length whether or not anything differs and reallocates on every insert,
/// so the model here is "uniform, except here": `k` overridden tracks over a stated default. The
/// uniform axis is `k = 0` — the same arithmetic with an empty list, not a second code path.
///
/// Cloning is cheap (one `Rc`), which is what lets an app own the geometry, a handler write it, and a
/// window read it without a borrow dance. Writes bump [`ScrollTrack::epoch`] when the tracks were created
/// by [`use_scroll_tracks`], which is how a consumer learns to re-place its slots.
#[derive(Clone)]
pub struct ScrollTrack {
    geometry: Rc<RefCell<Geometry>>,
    epoch: Option<Signal<u64>>,
}

impl ScrollTrack {
    /// An axis where every track has the same size.
    pub fn uniform(size: f32) -> Self {
        Self {
            geometry: Rc::new(RefCell::new(Geometry::uniform(size))),
            epoch: None,
        }
    }

    /// An axis spelled track by track, for geometry where nothing is the default.
    ///
    /// The first size becomes the default, so a table that is mostly one width stays sparse.
    pub fn from_dense(sizes: Vec<f32>) -> Self {
        let default = sizes.first().copied().unwrap_or(0.0);
        let tracks = Self::uniform(default);
        for (index, size) in sizes.into_iter().enumerate() {
            tracks.set(index, size);
        }
        tracks
    }

    /// The builder form of [`ScrollTrack::set`], so geometry can be declared in one expression.
    pub fn with(self, index: usize, size: f32) -> Self {
        self.set(index, size);
        self
    }

    /// The signal a write bumps. `None` for a static axis built inline, which never changes.
    pub fn epoch(&self) -> Option<Signal<u64>> {
        self.epoch
    }

    /// The size of one track, `0.0` when it is hidden.
    pub fn size(&self, index: usize) -> f32 {
        self.geometry.borrow().size_of(index)
    }

    /// Where one track begins, in content pixels from the axis origin.
    pub fn start(&self, index: usize) -> f64 {
        self.geometry.borrow_mut().start_of(index)
    }

    /// Where the axis ends after `len` tracks — the extent a content box states.
    pub fn total(&self, len: usize) -> f64 {
        self.start(len)
    }

    /// The track containing `px`, skipping hidden tracks forward.
    pub fn index_at(&self, px: f64) -> usize {
        self.geometry.borrow_mut().index_at(px)
    }

    /// Sets one track's size. `0.0` hides it; [`ScrollTrack::hide`] is the same write that also remembers
    /// the size a later [`ScrollTrack::show`] restores.
    pub fn set(&self, index: usize, size: f32) {
        if self.geometry.borrow_mut().set_size(index, size) {
            self.bump();
        }
    }

    /// Hides one track, remembering the size a later [`ScrollTrack::show`] restores.
    pub fn hide(&self, index: usize) {
        if self.geometry.borrow_mut().hide(index) {
            self.bump();
        }
    }

    /// Restores a hidden track to the size it had when it was hidden.
    pub fn show(&self, index: usize) {
        if self.geometry.borrow_mut().show(index) {
            self.bump();
        }
    }

    /// Inserts `n` tracks at `at`; new tracks take the default size and overrides shift up.
    pub fn insert(&self, at: usize, n: usize) {
        if n == 0 {
            return;
        }
        self.geometry.borrow_mut().insert(at, n);
        self.bump();
    }

    /// Removes `n` tracks starting at `at`; overrides above the gap shift down.
    pub fn remove(&self, at: usize, n: usize) {
        if n == 0 {
            return;
        }
        self.geometry.borrow_mut().remove(at, n);
        self.bump();
    }

    /// Maps an index as it stood before the pending edits to where that same track is now.
    ///
    /// `None` means the track was removed. This is the remap a container applies to both sides of a
    /// shift: the scroll offset it holds still, and the identity key it gives each mounted cell.
    /// Reading it does not consume the log — [`ScrollTrack::drain_edits`] does, once, at settle.
    pub fn remap(&self, index: usize) -> Option<usize> {
        let geometry = self.geometry.borrow();
        let mut index = index;
        for edit in geometry.edits() {
            match *edit {
                TrackEdit::Insert { at, n } => {
                    if index >= at {
                        index += n;
                    }
                }
                TrackEdit::Remove { at, n } => {
                    let end = at.saturating_add(n);
                    if index >= end {
                        index -= n;
                    } else if index >= at {
                        return None;
                    }
                }
            }
        }
        Some(index)
    }

    /// The edits a settle has not replayed yet, oldest first.
    pub fn pending_edits(&self) -> Vec<TrackEdit> {
        self.geometry.borrow().edits().to_vec()
    }

    /// Takes the pending edits and clears the log. Call once per settle, *after* the last reader.
    pub fn drain_edits(&self) -> Vec<TrackEdit> {
        self.geometry.borrow_mut().take_edits()
    }

    /// Attaches the epoch signal a hook allocated. The tracks are otherwise untouched.
    fn with_epoch(mut self, epoch: Signal<u64>) -> Self {
        self.epoch = Some(epoch);
        self
    }

    fn bump(&self) {
        if let Some(epoch) = self.epoch {
            epoch.set(epoch.get() + 1);
        }
    }
}

#[cfg(test)]
#[path = "tracks_tests.rs"]
mod tracks_tests;
