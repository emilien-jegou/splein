// Responsibility: How deep the reconciler has recursed, as one number per frame.

//! `roadmap/perf-work.md`'s depth item: `reconcile` and `reconcile_children` are mutually recursive,
//! four frames per nesting level, and a subtree a thousand levels deep overran the main thread's
//! stack — the process aborts, which is not a degradation a page can recover from and not a number a
//! report can hold either. A frame time says nothing about depth, so the abort had no evidence
//! beside it beyond "512 is fine, 1 024 is not".
//!
//! This is that evidence, and it is deliberately not a bound: nothing here refuses a depth. It counts
//! what the walk reached, so a ladder can report the depth at which a rung stopped coming back
//! instead of a run that simply vanished. A limit belongs where the policy belongs — the item's
//! other half — and it would read this same counter.
//!
//! Thread-local rather than a field on the ctx: the depth is a property of the *call stack*, and
//! threading it through two mutually recursive free functions for a diagnostic is a signature
//! change on every level to record a number.

use std::cell::Cell;

thread_local! {
    /// Reconciler calls currently on the stack.
    static DEPTH: Cell<usize> = const { Cell::new(0) };
    /// The deepest this frame has been. Reset by [`take_peak_depth`], which the frame end calls.
    static PEAK: Cell<usize> = const { Cell::new(0) };
}

/// One level of the reconciler's stack: the depth rises while it is held and falls when it drops.
///
/// Held across the whole element reconcile, not only across the recursion, so the number counts the
/// levels a panic in that element would have to unwind — which is the stack the item is about.
pub(crate) struct DepthGuard;

impl DepthGuard {
    /// Enters one reconciler level.
    pub(crate) fn enter() -> Self {
        DEPTH.with(|depth| {
            let next = depth.get() + 1;
            depth.set(next);
            PEAK.with(|peak| {
                if next > peak.get() {
                    peak.set(next);
                }
            });
        });
        Self
    }
}

impl Drop for DepthGuard {
    fn drop(&mut self) {
        DEPTH.with(|depth| depth.set(depth.get().saturating_sub(1)));
    }
}

/// The deepest the reconciler recursed since the last call, and a fresh window.
///
/// Zero is a real answer: a frame that reconciled nothing entered no level at all.
pub fn take_peak_depth() -> usize {
    PEAK.with(|peak| peak.replace(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_peak_is_the_deepest_level_and_the_window_resets() {
        take_peak_depth();
        let first = DepthGuard::enter();
        let second = DepthGuard::enter();
        assert_eq!(take_peak_depth(), 2);
        drop(second);
        assert_eq!(take_peak_depth(), 0, "a fresh window with no recursion in it");
        drop(first);
    }

    #[test]
    fn a_dropped_level_stops_counting_against_the_stack() {
        take_peak_depth();
        {
            let _outer = DepthGuard::enter();
            let _inner = DepthGuard::enter();
        }
        assert_eq!(take_peak_depth(), 2, "the peak holds the depth it reached");
        let _one = DepthGuard::enter();
        assert_eq!(take_peak_depth(), 1, "the depth itself unwound with the guards");
    }
}
