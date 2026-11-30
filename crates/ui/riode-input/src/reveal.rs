// Responsibility: The pending reveal — which stop still has to be scrolled into view, and how many frames it may take.
//
// Split out of the controller because it is the one piece of client state that is *about geometry*:
// it holds no focus opinion, it only asks a registry for a rect and asks the stop's scrollers to
// move. That also makes it testable with no focus bookkeeping at all.

use crate::tab_order::Registry;
use riode_core::foundation::Key;
use std::cell::{Cell, RefCell};

/// Inset applied to a scroller's visible band when revealing a stop, so focus never lands flush
/// against the edge where the ring would be clipped.
pub(crate) const REVEAL_MARGIN: f32 = 8.0;

/// How many frames a nested reveal chain may take. One scroller moves per frame, so this is a
/// depth budget, not a distance one — eight levels of nesting is already pathological.
pub(crate) const REVEAL_DEPTH: u8 = 8;

/// The stop whose reveal has not reached a fixed point yet.
#[derive(Default)]
pub(crate) struct RevealQueue {
    pending: RefCell<Option<(Key, u8)>>,
    reduced_motion: Cell<bool>,
}

impl RevealQueue {
    /// Asks for a stop to be revealed, restarting the budget.
    pub(crate) fn request(&self, key: Key) {
        *self.pending.borrow_mut() = Some((key, REVEAL_DEPTH));
    }

    /// Cancels a pending reveal, for a focus move that should not scroll.
    pub(crate) fn cancel(&self) {
        *self.pending.borrow_mut() = None;
    }

    /// When set, reveals jump instead of gliding — the reduced-motion preference.
    pub(crate) fn set_reduced_motion(&self, reduced: bool) {
        self.reduced_motion.set(reduced);
    }

    /// Runs one frame of the pending reveal, if any.
    ///
    /// One scroller moves per frame, innermost first: the outer scroller's view of the target is
    /// stale until the inner one has moved, so doing them together would overshoot. Clears once
    /// nothing moves, the stop disappears, or the depth budget runs out.
    pub(crate) fn resolve(&self, order: &Registry) {
        let Some((key, budget)) = self.pending.borrow().clone() else {
            return;
        };
        let Some(entry) = order.entry(&key) else {
            self.cancel();
            return;
        };
        let Some(rect) = entry.node.rect() else {
            self.cancel();
            return;
        };
        let smooth = !self.reduced_motion.get();
        let moved = entry
            .scrollers
            .iter()
            .any(|scroller| scroller.reveal(rect, REVEAL_MARGIN, smooth));
        if moved && budget > 1 {
            *self.pending.borrow_mut() = Some((key, budget - 1));
        } else {
            self.cancel();
        }
    }

    /// The stop awaiting a reveal. Test-only: nothing in the crate reads it, but a test that wants
    /// to assert "the request survived this frame" has no other way in.
    #[cfg(test)]
    pub(crate) fn pending_key(&self) -> Option<Key> {
        self.pending.borrow().as_ref().map(|(key, _)| key.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::focus::{Entry, TabIndex};
    use riode_core::dsl::ElementRef;

    fn entry(name: &'static str) -> Entry {
        Entry {
            key: Key::from(name),
            index: TabIndex::Auto,
            node: ElementRef::default(),
            enabled: None,
            on_activate: None,
            order: None,
            scrollers: Vec::new(),
            scope: None,
        }
    }

    #[test]
    fn a_request_is_recorded_and_a_missing_stop_clears_it() {
        let queue = RevealQueue::default();
        assert_eq!(queue.pending_key(), None);
        queue.request(Key::from("chip"));
        assert_eq!(queue.pending_key(), Some(Key::from("chip")));
        // A registry that never heard of the stop cannot be measured, so the request dies rather
        // than scrolling against a guess.
        queue.resolve(&Registry::default());
        assert_eq!(queue.pending_key(), None);
    }

    #[test]
    fn a_stop_with_no_published_rect_clears_the_request() {
        let order = Registry::default();
        order.register(entry("chip"));
        let queue = RevealQueue::default();
        queue.request(Key::from("chip"));
        queue.resolve(&order);
        assert_eq!(queue.pending_key(), None, "no rect means no reveal, not a blind one");
    }

    #[test]
    fn cancelling_forgets_the_request_without_consulting_anything() {
        let queue = RevealQueue::default();
        queue.request(Key::from("chip"));
        queue.cancel();
        assert_eq!(queue.pending_key(), None);
    }
}
