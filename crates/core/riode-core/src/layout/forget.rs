// Responsibility: Deferred layout forgets — a box the next diff must read as new.

//! `layout::forget(&r)` drops what layout remembers about a box, so the next move of that box is
//! measured against nothing: it arrives rather than gliding. A box a gesture just resized has no
//! meaningful "before" — the intermediate sizes the pointer passed through are not positions the
//! box ever held on screen — and the builtin FLIP would happily animate from the last of them.
//!
//! Queued rather than applied, for the same reason a content-focus request is: the call site holds a
//! ref and no arena, and the arena is a frame fact. The frame drains the queue at the head of the
//! layout pass, while the arena is borrowable and before placement computes a single delta.
//!
//! The queue itself belongs to the tree the handle bound to ([`crate::runtime::DeferredNodes`]), not
//! to the thread: a thread-local queue meant a forget queued by one window was applied to whichever
//! window drained first, and `NodeId` carries no owner to tell them apart.

use super::imports::*;

/// Forgets what layout remembers about `handle`'s box: motion in flight lands where the box is now,
/// and the next move seeds nothing.
///
/// A handle that is unbound, or whose node has been purged, is dropped — like a focus request,
/// this is a fact about what is on screen, not a promise to remember.
pub fn forget(handle: &ElementRef) {
    handle.queue_forget();
}

/// Drains the queued forgets against the arena: each named box lands on its slot and is marked so
/// the next placement reads it as new.
pub(crate) fn drain(arena: &mut TreeArena) {
    let requests = arena.forget_queue().take();
    if requests.is_empty() {
        return;
    }
    for node in requests {
        if !arena.is_valid(node) {
            continue;
        }
        // Landing the box is itself the geometry report; `forget_layout` is a promise about the
        // next move, not a move.
        arena.set_layout_offset(node, None);
        arena.get_mut(node).forget_layout = true;
    }
}

#[cfg(test)]
#[path = "forget_tests.rs"]
mod tests;
