// Responsibility: The portal registry — claimed handles filed under the session whose tree claimed them.
//
// Filing is the whole design. A handle is minted by whoever declares it, and a minted handle has no
// owner: registering it there would put one process-wide list in front of every drain, leaving
// cross-session safety to a filter inside the walk. Instead the *claim* files it, and it is filed
// under the claiming arena — so a drain takes its own session's handles and cannot see, release or
// blank another's.

use std::cell::RefCell;
use std::rc::Rc;

use super::portal_ref::PortalInner;

/// One claimed handle, filed under the arena whose tree claimed it.
///
/// The arena is the entry's whole reason to exist: it is what lets a drain take its own session's
/// handles and nothing else. A handle never claimed by any tree has no entry, so it cannot be swept,
/// cleared or released by a session it never joined.
struct Claimed {
    arena: u64,
    inner: Rc<PortalInner>,
}

thread_local! {
    /// Every portal handle a tree has claimed, filed under that tree's arena. The engine is
    /// single-threaded by construction (the whole reactive graph is `Rc`/`RefCell`), so one
    /// thread-local is the whole registry.
    ///
    /// It holds the handles *strongly*, and that is load-bearing: an `Element` tree is dropped once
    /// it has been reconciled into the arena, so a `<portal on=handle>` is not a place a handle can
    /// live. If the registry were weak, a handle its portal element alone referred to would die
    /// between the reconcile that claimed it and the drain that mounts it, and the portal would
    /// mount nothing — silently. The entry is released when nobody can reach the handle and no
    /// anchor owns it, or when the arena it is filed under goes away (see `sweep`, `forget_arena`).
    static REGISTRY: RefCell<Vec<Claimed>> = const { RefCell::new(Vec::new()) };
}

/// Files `inner` under `arena`, once per arena: a handle bound in two windows is one entry in each,
/// so each drains its own copy and neither can release the other's.
pub(super) fn claim(inner: &Rc<PortalInner>, arena: u64) {
    REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        if registry
            .iter()
            .any(|claimed| claimed.arena == arena && Rc::ptr_eq(&claimed.inner, inner))
        {
            return;
        }
        registry.push(Claimed {
            arena,
            inner: Rc::clone(inner),
        });
    });
}

/// The handles this arena's tree has claimed, and nothing else.
pub(super) fn claimed_by(arena: u64) -> Vec<Rc<PortalInner>> {
    REGISTRY.with(|registry| {
        registry
            .borrow()
            .iter()
            .filter(|claimed| claimed.arena == arena)
            .map(|claimed| Rc::clone(&claimed.inner))
            .collect()
    })
}

/// Drops this arena's filings nobody can reach and no anchor owns: an unused handle, or a portal
/// whose element and owner are both gone. Everything else stays — including a handle only this
/// registry still holds, because that is exactly the handle a live `<portal>` claimed.
///
/// Another arena's filings are not swept: they are not this drain's to release.
pub(super) fn sweep(arena: u64) {
    REGISTRY.with(|registry| {
        registry.borrow_mut().retain(|claimed| {
            claimed.arena != arena
                || Rc::strong_count(&claimed.inner) > 1
                || claimed.inner.has_owner()
        });
    });
}

/// Releases every handle filed by a tree that is going away.
///
/// The registry is a rendezvous, not an owner: it holds handles strongly because a `<portal on=…>`
/// element is dropped once reconciled, so nothing else keeps them alive between the claim and the
/// drain. What it is *not* allowed to be is a place where a finished session's handles accumulate —
/// the drain cannot tell a live anchor from a dead one in an arena nobody will empty again, so the
/// arena says so itself, on the way out.
pub(crate) fn forget_arena(arena_id: u64) {
    REGISTRY.with(|registry| {
        registry.borrow_mut().retain(|claimed| {
            if claimed.arena != arena_id {
                return true;
            }
            // Only a handle whose *current* binding is this arena is reset. One that moved on to
            // another window is that window's now, and blanking it here would be the cross-session
            // write the arena scoping exists to prevent.
            claimed.inner.forget_binding(arena_id);
            // Dropped from the registry: this session is gone, and it is the one that filed it.
            false
        });
    });
}

/// How many (arena, handle) filings the registry holds. Tests and diagnostics only.
#[cfg(test)]
pub(crate) fn live_count() -> usize {
    REGISTRY.with(|registry| registry.borrow().len())
}
