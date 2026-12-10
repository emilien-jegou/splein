// Responsibility: The layout_id registry — the last known rect of a shared element, recorded on
// unmount and spent by the holder that replaces it.
//
// One id, one element at a time (§5.2). The unmounting element records its
// absolute rect here (from `purge_node`, while its state is still readable);
// the mounting element spends it once, through
// [`FlipHandle::shared_from`](crate::dsl::FlipHandle::shared_from) — the one
// path, because the arrival is the only move the builtin FLIP cannot diff: a
// mount has no previous rect of its own to compare against.
//
// Owned by the runtime, not by the thread. The two ends are a purge and a post-layout callback:
// neither has the arena, and both hold the runtime, which is the per-session object they share. As a
// thread-local, one window's `hero` rect was spent by another window's arrival on the same thread.

use rustc_hash::FxHashMap;

use super::imports::ResolvedRect;

/// The rects left behind by elements that unmounted, waiting for their successor.
#[derive(Default)]
pub struct LayoutIdRegistry {
    rects: FxHashMap<Box<str>, ResolvedRect>,
}

impl LayoutIdRegistry {
    /// An empty registry — nothing has travelled yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the last absolute rect of a shared element. Called by `purge_node` while the
    /// unmounting node is still readable.
    pub fn record(&mut self, id: impl Into<Box<str>>, rect: ResolvedRect) {
        self.rects.insert(id.into(), rect);
    }

    /// Takes the recorded rect for `id`, if a previous holder left one.
    ///
    /// Removal, not a read: one id is one hand-off, and a rect left behind would fly a later
    /// holder from a position two mounts ago.
    pub fn take(&mut self, id: &str) -> Option<ResolvedRect> {
        self.rects.remove(id)
    }

    /// Whether any hand-off is waiting to be spent. Test-only, for the leak assertion: an id whose
    /// successor never arrives must not accumulate.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.rects.len()
    }
}
