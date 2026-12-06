// Responsibility: The layout_id registry — the last known rect of a shared element, recorded on
// unmount and spent by the holder that replaces it.
//
// One id, one element at a time (§5.2). The unmounting element records its
// absolute rect here (from `purge_node`, while its state is still readable);
// the mounting element spends it once, through
// [`FlipHandle::shared_from`](crate::dsl::FlipHandle::shared_from) — the one
// path, because the arrival is the only move the builtin FLIP cannot diff: a
// mount has no previous rect of its own to compare against.

use std::cell::RefCell;
use rustc_hash::FxHashMap;

use super::imports::ResolvedRect;

// One id, one rect at a time. Written by the unmounting holder, read by the
// mounting holder.
thread_local! {
    static REGISTRY: RefCell<FxHashMap<Box<str>, ResolvedRect>> =
        RefCell::new(FxHashMap::default());
}

/// Records the last absolute rect of a shared element. Called by
/// `purge_node` while the unmounting node is still readable.
pub fn record(id: impl Into<Box<str>>, rect: ResolvedRect) {
    REGISTRY.with(|registry| {
        registry.borrow_mut().insert(id.into(), rect);
    });
}

/// Takes the recorded rect for `id`, if a previous holder left one.
pub fn take(id: &str) -> Option<ResolvedRect> {
    REGISTRY.with(|registry| registry.borrow_mut().remove(id))
}
