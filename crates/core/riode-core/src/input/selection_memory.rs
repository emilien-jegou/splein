// Responsibility: The bounded, keyed memory of spans whose nodes were destroyed while the selection that owns them was still live.

//! A span lives in the leaf's node state, and that state dies with the node — deliberately, the
//! way React unmounts. That is right for a hook and wrong for a selection: a virtual list destroys
//! a row the moment it scrolls out, so a document-wide selection that scrolls past the fold would
//! come back with nothing highlighted, where a browser's `Range` still points at the characters it
//! was anchored to.
//!
//! Two properties make remembering safe:
//!
//! - **Keyed, not positional.** A recycled row that now shows a different item has a different key,
//!   so nothing is restored onto text nobody selected. Same key means same identity.
//! - **Scoped to the live selection, and bounded.** Any new gesture empties the memory
//!   ([`forget_all`]), so a span can only ever be restored into the selection that lost it — a
//!   remembered span is a side-car of *that* selection, never a history of past ones. Inside that
//!   scope the deque is capped: a long drag through ten thousand rows keeps the most recent
//!   [`CAPACITY`] and drops the oldest, which is the one least likely to be scrolled back to.
//!
//! Thread-local for the same reason the frame profiler is: the UI is single-threaded by
//! construction, and a memory that had to be threaded through every build call would add a
//! parameter to a dozen signatures to hold state one window owns.

use super::super::foundation::Key;
use super::selection::ContentSpan;
use std::cell::RefCell;
use std::collections::VecDeque;

/// How many destroyed spans are kept before the oldest is dropped.
pub const CAPACITY: usize = 256;

thread_local! {
    static REMEMBERED: RefCell<VecDeque<(Key, ContentSpan)>> =
        const { RefCell::new(VecDeque::new()) };
}

/// Files a span under the key of the node that carried it.
///
/// Re-filing the same key refreshes its LRU position: a row that is destroyed twice under one
/// gesture is one row, but the latest span is still the least likely to be evicted next.
pub fn remember(key: Key, span: ContentSpan) {
    REMEMBERED.with(|slots| {
        let mut slots = slots.borrow_mut();
        slots.retain(|(existing, _)| *existing != key);
        if slots.len() >= CAPACITY {
            slots.pop_front();
        }
        slots.push_back((key, span));
    });
}

/// Takes the span filed under `key`, if any.
///
/// Removal, not a read: a restored span is restored once, and a copy left behind would resurrect on
/// a later node that happens to get the same key.
pub fn take(key: &Key) -> Option<ContentSpan> {
    REMEMBERED.with(|slots| {
        let mut slots = slots.borrow_mut();
        let at = slots.iter().position(|(k, _)| k == key)?;
        slots.remove(at).map(|(_, span)| span)
    })
}

/// Drops the span filed under `key`, for a node that came back to an explicitly cleared selection.
pub fn forget(key: &Key) {
    REMEMBERED.with(|slots| slots.borrow_mut().retain(|(k, _)| k != key));
}

/// Empties the memory.
///
/// Called wherever a new selection gesture starts or the selection is dropped: what is remembered
/// belongs to the selection that was live when the nodes died, and a new gesture has no claim on it.
pub fn forget_all() {
    REMEMBERED.with(|slots| slots.borrow_mut().clear());
}

/// How many spans are remembered. Test-only: nothing in the crate reads it, but a test that wants
/// to assert eviction has no other way in.
#[cfg(test)]
pub fn len() -> usize {
    REMEMBERED.with(|slots| slots.borrow().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tests share one thread-local, so each one starts from a known state rather than from
    /// whatever the previous test left behind.
    fn reset() {
        forget_all();
    }

    #[test]
    fn a_span_is_restored_once_and_then_gone() {
        reset();
        let key = Key::from("row-7");
        remember(key.clone(), ContentSpan::new(2, 9));
        assert_eq!(take(&key), Some(ContentSpan::new(2, 9)));
        assert_eq!(take(&key), None, "a restored span is not restored twice");
    }

    #[test]
    fn remembering_the_same_key_twice_replaces_the_span() {
        reset();
        let key = Key::from("row-7");
        remember(key.clone(), ContentSpan::new(0, 1));
        remember(key.clone(), ContentSpan::new(4, 5));
        assert_eq!(len(), 1);
        assert_eq!(take(&key), Some(ContentSpan::new(4, 5)));
    }

    #[test]
    fn the_oldest_span_is_evicted_at_capacity() {
        reset();
        for i in 0..CAPACITY {
            remember(Key::new(format!("row-{i}")), ContentSpan::new(0, i));
        }
        assert_eq!(len(), CAPACITY);
        // One more pushes the oldest out, and the newest is still there: scrolling forward loses
        // the rows furthest behind, which are the ones least likely to come back.
        remember(Key::from("row-new"), ContentSpan::new(1, 2));
        assert_eq!(len(), CAPACITY);
        assert_eq!(take(&Key::from("row-0")), None);
        assert_eq!(take(&Key::from("row-new")), Some(ContentSpan::new(1, 2)));
    }

    #[test]
    fn re_filing_a_key_refreshes_its_lru_position() {
        reset();
        for i in 0..CAPACITY {
            remember(Key::new(format!("row-{i}")), ContentSpan::new(0, i));
        }
        let newest_span = ContentSpan::new(3, 8);
        remember(Key::from("row-0"), newest_span);
        remember(Key::from("row-new"), ContentSpan::new(1, 2));

        assert_eq!(take(&Key::from("row-0")), Some(newest_span));
        assert_eq!(take(&Key::from("row-1")), None);
    }

    #[test]
    fn a_new_gesture_has_no_claim_on_what_the_last_one_lost() {
        reset();
        remember(Key::from("row-7"), ContentSpan::new(2, 9));
        forget_all();
        assert_eq!(take(&Key::from("row-7")), None);
        assert_eq!(len(), 0);
    }

    #[test]
    fn forgetting_one_key_leaves_the_others_alone() {
        reset();
        remember(Key::from("row-1"), ContentSpan::new(0, 1));
        remember(Key::from("row-2"), ContentSpan::new(0, 2));
        forget(&Key::from("row-1"));
        assert_eq!(len(), 1);
        assert_eq!(take(&Key::from("row-2")), Some(ContentSpan::new(0, 2)));
    }
}
