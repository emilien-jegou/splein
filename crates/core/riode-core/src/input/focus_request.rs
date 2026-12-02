// Responsibility: The deferred content-focus request — a widget handler asks, the pointer router resolves at the end of the dispatch that queued it.

use std::cell::RefCell;

use super::imports::*;
use super::router::PointerRouter;
use super::selection;

thread_local! {
    /// Requests queued since the last drain. The engine is single-threaded by
    /// construction (the whole reactive graph is `Rc`/`RefCell` and never
    /// crosses threads), so one thread-local is the whole queue.
    static PENDING: RefCell<Vec<ElementRef>> = const { RefCell::new(Vec::new()) };
}

/// Requests content focus for the field `handle` is bound to.
///
/// The element's subtree is searched for its first editable leaf — a wrapper
/// box asks on behalf of the run inside it. The request resolves at the end of
/// the pointer dispatch that queued it: the leaf becomes the focus owner with
/// its caret collapsed at offset 0 (a fresh focus starts at the field's
/// start; presses that land on the run itself route through the selection
/// ladder's own click placement instead).
///
/// A request whose handle is unbound, or whose element carries no editable
/// leaf, is dropped — focus is a fact about what is on screen, not a promise
/// to remember.
pub fn request_content_focus(handle: &ElementRef) {
    PENDING.with(|pending| pending.borrow_mut().push(handle.clone()));
}

/// Drains the queued requests against the arena, reporting whether any
/// focused. Called by the router at the end of a pointer dispatch, while the
/// arena is still mutably borrowed and the handlers' signal writes have not
/// yet drained: a request queued this dispatch resolves this dispatch.
pub(crate) fn drain(arena: &mut TreeArena, router: &mut PointerRouter) -> bool {
    let requests = PENDING.with(|pending| std::mem::take(&mut *pending.borrow_mut()));
    let mut handled = false;
    for handle in requests {
        let Some(node) = handle.node_id() else {
            continue;
        };
        if !arena.is_valid(node) {
            continue;
        }
        let Some(target) = selection::first_editable_within(arena, node) else {
            continue;
        };
        if router.focused() == Some(target) {
            continue;
        }
        router.set_focus(arena, Some(target));
        selection::collapse_caret_at_start(arena, target);
        handled = true;
    }
    handled
}

#[cfg(test)]
#[path = "focus_request_tests.rs"]
mod focus_request_tests;
