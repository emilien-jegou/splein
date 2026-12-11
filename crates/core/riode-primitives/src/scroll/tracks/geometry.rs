// Responsibility: The arithmetic of one track axis — size, start, the inverse lookup, and the
// sparse override list those three are queried through.

use super::TrackEdit;

/// One overridden track: a size that is not the axis default, and the size a `show` restores.
///
/// `prior` is only meaningful while `size == 0.0` (a hidden track): it is the size the track had
/// when it was hidden, so `hide` → `show` is exact rather than "back to the default".
#[derive(Copy, Clone, Debug)]
pub(super) struct Override {
    /// The size this track currently has; `0.0` means hidden.
    pub(super) size: f32,
    /// The size a `show` restores.
    pub(super) prior: f32,
}

/// The mutable half of a track axis. Behind a `RefCell` in [`super::ScrollTrack`], which is shared by
/// clone and written from handlers.
pub(super) struct Geometry {
    /// Size of every track that has no override.
    pub(super) default: f32,
    /// Sorted by index. An entry exists only where the track differs from the default, or is hidden.
    overrides: Vec<(usize, Override)>,
    /// Structural edits not yet replayed, oldest first, bounded by
    /// [`MAX_PENDING_EDITS`].
    edits: Vec<TrackEdit>,
    /// `Σ (size - default)` before each override, rebuilt lazily after a write. `None` = stale.
    prefix: Option<Vec<f32>>,
}

impl Geometry {
    /// A fresh axis where every track has `size`.
    pub(super) fn uniform(size: f32) -> Self {
        Self {
            default: size.max(0.0),
            overrides: Vec::new(),
            edits: Vec::new(),
            prefix: None,
        }
    }

    pub(super) fn size_of(&self, index: usize) -> f32 {
        match self.overrides.binary_search_by_key(&index, |(i, _)| *i) {
            Ok(pos) => self.overrides[pos].1.size,
            Err(_) => self.default,
        }
    }

    pub(super) fn start_of(&mut self, index: usize) -> f64 {
        let segment = self.partition(index);
        let shift = self.ensure_prefix()[segment] as f64;
        index as f64 * self.default as f64 + shift
    }

    /// The track containing `px`, skipping hidden tracks forward so a hit test never lands on a
    /// track nobody can see.
    ///
    /// The search is a binary search over the *index*, using [`Geometry::start_of`] as the key, so it
    /// The largest track index a device position can reach, as a whole count.
    ///
    /// The search bound is `ceil(px / unit)`, which is a count: the clamp is what keeps a
    /// pathological px (a scroll extent past `usize`) from landing at the top of the range.
    fn bound(tracks: f64) -> usize {
        if !tracks.is_finite() {
            return 0;
        }
        let clamped = tracks.ceil().clamp(0.0, usize::MAX as f64);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to 0..=usize::MAX one line up, so the cast is the ceiling"
        )]
        let whole = clamped as usize;
        whole
    }

    /// costs `O(log n · log k)` rather than building an inverse table. An axis whose default is zero
    /// — every track hidden — has no meaningful answer and returns `0`.
    pub(super) fn index_at(&mut self, px: f64) -> usize {
        if self.default <= 0.0 {
            return 0;
        }
        let px = px.max(0.0);
        let unit = self.unit() as f64;
        let overrides = self.overrides.len();
        // Every hidden track is an override, and every other track is at least `unit` wide, so the
        // answer sits below `ceil(px / unit) + overrides` — no unbounded scan.
        let mut hi = Self::bound(px / unit) + overrides + 2;
        let mut lo = 0usize;
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            if self.start_of(mid) <= px {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        let cap = lo + overrides + 2;
        while self.size_of(lo) <= 0.0 && lo < cap {
            lo += 1;
        }
        lo
    }

    /// Writes one track's size, dropping the override if the track is back at the default.
    ///
    /// Returns whether anything changed, so a no-op write does not bump the epoch and re-place a
    /// window that did not move.
    pub(super) fn set_size(&mut self, index: usize, size: f32) -> bool {
        let size = size.max(0.0);
        if self.size_of(index) == size {
            return false;
        }
        let default = self.default;
        self.put(index, size, default);
        self.prune();
        true
    }

    /// Hides one track, remembering the size a later `show` restores.
    pub(super) fn hide(&mut self, index: usize) -> bool {
        let prior = self.size_of(index);
        if prior <= 0.0 {
            return false;
        }
        self.put(index, 0.0, prior);
        true
    }

    /// Restores a hidden track to the size it had when it was hidden.
    pub(super) fn show(&mut self, index: usize) -> bool {
        let Ok(pos) = self.overrides.binary_search_by_key(&index, |(i, _)| *i) else {
            return false;
        };
        let prior = self.overrides[pos].1.prior;
        let default = self.default;
        self.put(index, prior, default);
        self.prune();
        true
    }

    /// Inserts `n` tracks at `at`; new tracks take the default size and overrides shift up.
    pub(super) fn insert(&mut self, at: usize, n: usize) {
        for (index, _) in &mut self.overrides {
            if *index >= at {
                *index += n;
            }
        }
        self.push_edit(TrackEdit::Insert { at, n });
        self.prefix = None;
    }

    /// Removes `n` tracks starting at `at`; overrides inside the gap go, and those above shift down.
    pub(super) fn remove(&mut self, at: usize, n: usize) {
        let end = at.saturating_add(n);
        self.overrides
            .retain(|(index, _)| *index < at || *index >= end);
        for (index, _) in &mut self.overrides {
            if *index >= end {
                *index -= n;
            }
        }
        self.push_edit(TrackEdit::Remove { at, n });
        self.prefix = None;
    }

    /// Records one structural edit, keeping the log bounded.
    ///
    /// The log exists so a settle can remap an anchor across edits, and nothing
    /// drains it in a loop that never settles: a feed calling `insert(0, 1)` per item
    /// grew it for the life of the process, and `remap` scans it. Past the cap the
    /// oldest edits go — a settle replayed that late is already wrong in a way the
    /// anchor cannot fix, and a bounded log says so by being bounded.
    fn push_edit(&mut self, edit: TrackEdit) {
        const MAX_PENDING_EDITS: usize = 64;
        if self.edits.len() >= MAX_PENDING_EDITS {
            self.edits.remove(0);
        }
        self.edits.push(edit);
    }

    pub(super) fn edits(&self) -> &[TrackEdit] {
        &self.edits
    }

    pub(super) fn take_edits(&mut self) -> Vec<TrackEdit> {
        std::mem::take(&mut self.edits)
    }

    /// The number of overrides whose index is below `index` — the segment `index` falls in.
    fn partition(&self, index: usize) -> usize {
        self.overrides.partition_point(|(i, _)| *i < index)
    }

    fn ensure_prefix(&mut self) -> &[f32] {
        if self.prefix.is_none() {
            let mut acc = 0.0f32;
            let mut prefix = Vec::with_capacity(self.overrides.len() + 1);
            prefix.push(0.0);
            for (_, over) in &self.overrides {
                acc += over.size - self.default;
                prefix.push(acc);
            }
            self.prefix = Some(prefix);
        }
        self.prefix.as_deref().unwrap_or(&[])
    }

    /// The smallest non-zero size on this axis, which bounds how far an index can be from `px / size`.
    fn unit(&self) -> f32 {
        let mut unit = if self.default > 0.0 {
            self.default
        } else {
            f32::INFINITY
        };
        for (_, over) in &self.overrides {
            if over.size > 0.0 && over.size < unit {
                unit = over.size;
            }
        }
        unit
    }

    /// Writes one override. `prior` is what a later `show` restores.
    fn put(&mut self, index: usize, size: f32, prior: f32) {
        match self.overrides.binary_search_by_key(&index, |(i, _)| *i) {
            Ok(pos) => self.overrides[pos].1 = Override { size, prior },
            Err(pos) => self.overrides.insert(pos, (index, Override { size, prior })),
        }
        self.prefix = None;
    }

    /// Drops overrides that say nothing — a track back at the default size costs no entry, so `k`
    /// counts only tracks that genuinely differ.
    fn prune(&mut self) {
        let default = self.default;
        self.overrides.retain(|(_, over)| over.size != default);
        self.prefix = None;
    }
}
