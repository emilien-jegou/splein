// Responsibility: Deferred layout forgets — a box the next diff must read as new.

//! `layout::forget(&r)` drops what layout remembers about a box, so the next move of that box is
//! measured against nothing: it arrives rather than gliding. A box a gesture just resized has no
//! meaningful "before" — the intermediate sizes the pointer passed through are not positions the
//! box ever held on screen — and the builtin FLIP would happily animate from the last of them.
//!
//! Queued rather than applied, for the same reason a content-focus request is: the call site holds a
//! ref and no arena, and the arena is a frame fact. The frame drains the queue at the head of the
//! layout pass, while the arena is borrowable and before placement computes a single delta.

use std::cell::RefCell;

use super::super::dsl::ElementRef;
use super::super::tree::TreeArena;

thread_local! {
    /// Handles queued since the last drain. The engine is single-threaded by construction, so one
    /// thread-local is the whole queue.
    static PENDING: RefCell<Vec<ElementRef>> = const { RefCell::new(Vec::new()) };
}

/// Forgets what layout remembers about `handle`'s box: motion in flight lands where the box is now,
/// and the next move seeds nothing.
///
/// A handle that is unbound, or whose node has been purged, is dropped — like a focus request,
/// this is a fact about what is on screen, not a promise to remember.
pub fn forget(handle: &ElementRef) {
    PENDING.with(|pending| pending.borrow_mut().push(handle.clone()));
}

/// Drains the queued forgets against the arena: each named box lands on its slot and is marked so
/// the next placement reads it as new.
pub(crate) fn drain(arena: &mut TreeArena) {
    let requests = PENDING.with(|pending| std::mem::take(&mut *pending.borrow_mut()));
    if requests.is_empty() {
        return;
    }
    for handle in requests {
        let Some(node) = handle.node_id() else {
            continue;
        };
        if !arena.is_valid(node) {
            continue;
        }
        let target = arena.get_mut(node);
        target.layout_offset = None;
        target.forget_layout = true;
    }
    arena.bump_tx_frame();
}

#[cfg(test)]
#[path = "forget_tests.rs"]
mod tests;
