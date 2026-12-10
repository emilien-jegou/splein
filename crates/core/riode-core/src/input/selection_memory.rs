// Responsibility: The bounded, keyed memory of spans whose nodes were destroyed while the selection
// that owns them was still live.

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
//!   ([`SelectionMemory::forget_all`]), so a span can only ever be restored into the selection that
//!   lost it — a remembered span is a side-car of *that* selection, never a history of past ones.
//!   Inside that scope the deque is capped: a long drag through ten thousand rows keeps the most
//!   recent [`CAPACITY`] and drops the oldest, which is the one least likely to be scrolled back to.
//!
//! Owned by the tree, not by the thread. It used to be a thread-local, on the argument that a memory
//! threaded through every build call would add a parameter to a dozen signatures to hold state one
//! window owns — but that argument is an argument for putting it on the *owner*, and the owner is
//! the arena whose nodes filed the spans. Two windows on one thread shared the thread-local, so a
//! row selected in one could be restored onto a same-keyed row in the other, which is a fact
//! crossing a boundary that does not exist.

use super::super::foundation::Key;
use super::selection::ContentSpan;
use std::collections::VecDeque;

/// How many destroyed spans are kept before the oldest is dropped.
pub const CAPACITY: usize = 256;

/// The spans one tree remembers, most recent last.
#[derive(Default)]
pub struct SelectionMemory {
    slots: VecDeque<(Key, ContentSpan)>,
}

impl SelectionMemory {
    /// An empty memory — every tree starts with nothing to restore.
    pub fn new() -> Self {
        Self::default()
    }

    /// Files a span under the key of the node that carried it.
    ///
    /// Re-filing the same key refreshes its LRU position: a row that is destroyed twice under one
    /// gesture is one row, but the latest span is still the least likely to be evicted next.
    pub fn remember(&mut self, key: Key, span: ContentSpan) {
        self.slots.retain(|(existing, _)| *existing != key);
        if self.slots.len() >= CAPACITY {
            self.slots.pop_front();
        }
        self.slots.push_back((key, span));
    }

    /// Takes the span filed under `key`, if any.
    ///
    /// Removal, not a read: a restored span is restored once, and a copy left behind would resurrect
    /// on a later node that happens to get the same key.
    pub fn take(&mut self, key: &Key) -> Option<ContentSpan> {
        let at = self.slots.iter().position(|(k, _)| k == key)?;
        self.slots.remove(at).map(|(_, span)| span)
    }

    /// Drops the span filed under `key`, for a node that came back to an explicitly cleared
    /// selection.
    pub fn forget(&mut self, key: &Key) {
        self.slots.retain(|(k, _)| k != key);
    }

    /// Empties the memory.
    ///
    /// Called wherever a new selection gesture starts or the selection is dropped: what is
    /// remembered belongs to the selection that was live when the nodes died, and a new gesture has
    /// no claim on it.
    pub fn forget_all(&mut self) {
        self.slots.clear();
    }

    /// How many spans are remembered.
    ///
    /// Test-only: nothing in the crate reads it, but a test that wants to assert eviction has no
    /// other way in.
    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.slots.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_is_restored_once_and_then_gone() {
        let mut memory = SelectionMemory::new();
        let key = Key::from("row-7");
        memory.remember(key.clone(), ContentSpan::new(2, 9));
        assert_eq!(memory.take(&key), Some(ContentSpan::new(2, 9)));
        assert_eq!(
            memory.take(&key),
            None,
            "a restored span is not restored twice"
        );
    }

    #[test]
    fn remembering_the_same_key_twice_replaces_the_span() {
        let mut memory = SelectionMemory::new();
        let key = Key::from("row-7");
        memory.remember(key.clone(), ContentSpan::new(0, 1));
        memory.remember(key.clone(), ContentSpan::new(4, 5));
        assert_eq!(memory.len(), 1);
        assert_eq!(memory.take(&key), Some(ContentSpan::new(4, 5)));
    }

    #[test]
    fn the_oldest_span_is_evicted_at_capacity() {
        let mut memory = SelectionMemory::new();
        for i in 0..CAPACITY {
            memory.remember(Key::new(format!("row-{i}")), ContentSpan::new(0, i));
        }
        assert_eq!(memory.len(), CAPACITY);
        // One more pushes the oldest out, and the newest is still there: scrolling forward loses
        // the rows furthest behind, which are the ones least likely to come back.
        memory.remember(Key::from("row-new"), ContentSpan::new(1, 2));
        assert_eq!(memory.len(), CAPACITY);
        assert_eq!(memory.take(&Key::from("row-0")), None);
        assert_eq!(
            memory.take(&Key::from("row-new")),
            Some(ContentSpan::new(1, 2))
        );
    }

    #[test]
    fn re_filing_a_key_refreshes_its_lru_position() {
        let mut memory = SelectionMemory::new();
        for i in 0..CAPACITY {
            memory.remember(Key::new(format!("row-{i}")), ContentSpan::new(0, i));
        }
        let newest_span = ContentSpan::new(3, 8);
        memory.remember(Key::from("row-0"), newest_span);
        memory.remember(Key::from("row-new"), ContentSpan::new(1, 2));

        assert_eq!(
            memory.take(&Key::from("row-0")),
            Some(newest_span),
            "the refreshed key survives the eviction its neighbours did not"
        );
        assert_eq!(memory.take(&Key::from("row-1")), None);
    }

    #[test]
    fn a_new_gesture_empties_the_memory() {
        let mut memory = SelectionMemory::new();
        memory.remember(Key::from("row-1"), ContentSpan::new(0, 1));
        memory.forget_all();
        assert_eq!(memory.len(), 0);
        assert_eq!(memory.take(&Key::from("row-1")), None);
    }

    #[test]
    fn forgetting_one_key_leaves_the_others() {
        let mut memory = SelectionMemory::new();
        memory.remember(Key::from("row-1"), ContentSpan::new(0, 1));
        memory.remember(Key::from("row-2"), ContentSpan::new(0, 2));
        memory.forget(&Key::from("row-1"));
        assert_eq!(memory.len(), 1);
        assert_eq!(
            memory.take(&Key::from("row-2")),
            Some(ContentSpan::new(0, 2))
        );
    }
}
