// Responsibility: The typed listener registry a node carries, and the upward walk that fires it.

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::imports::*;

/// What a typed listener answers once it has seen an event.
///
/// It is [`Propagation`], not a private verdict type, because interception and observation are the
/// same decision the pointer handlers already make: `Bubble` lets the event continue to the next
/// ancestor, `Stop` claims it.
pub type Verdict = Propagation;

/// A type-erased listener. The registry is keyed by `TypeId`, so the erasure is only in the storage.
type Listener = Rc<dyn Fn(&dyn Any) -> Propagation>;

/// The typed listeners attached to one node, shared with the handle that declared them.
///
/// One map per node, keyed by event type: subscribing to `TaskEvent` appends to the `TaskEvent`
/// row, and dispatching any other type never looks at it. The map sits behind one `Rc`, which is
/// what makes a handle usable both ways — a subscription made *after* the element mounted still
/// lands on the live node, and reconciliation re-installs the same `Rc` instead of copying listeners.
#[derive(Clone, Default)]
pub struct TypedListeners {
    map: Rc<RefCell<HashMap<TypeId, Vec<Listener>>>>,
}

impl TypedListeners {
    /// Registers an interceptor for `T` on this node.
    ///
    /// Registration order is delivery order, and the first listener that answers `Stop` ends the
    /// walk: two interceptors for one type are a chain, not a broadcast.
    pub fn on<T: 'static>(&self, listener: impl Fn(&T) -> Propagation + 'static) {
        let erased = Rc::new(move |any: &dyn Any| match any.downcast_ref::<T>() {
            Some(event) => listener(event),
            // Unreachable through `fire`, which selects the row by `TypeId`; answering `Bubble` keeps
            // a mistake here from silently swallowing an event.
            None => Propagation::Bubble,
        });
        self.map
            .borrow_mut()
            .entry(TypeId::of::<T>())
            .or_default()
            .push(erased);
    }

    /// Whether anything here listens for `T`.
    pub fn has<T: 'static>(&self) -> bool {
        self.map
            .borrow()
            .get(&TypeId::of::<T>())
            .is_some_and(|row| !row.is_empty())
    }

    /// Whether this node listens for anything at all.
    pub fn is_empty(&self) -> bool {
        self.map.borrow().values().all(Vec::is_empty)
    }

    /// Fires the listeners registered for `T` on this node.
    pub fn fire<T: 'static>(&self, event: &T) -> Propagation {
        self.fire_erased(event as &dyn Any, TypeId::of::<T>())
    }

    /// Fires the listeners for `ty`, handing them the erased event.
    ///
    /// The row is cloned out of the map before any listener runs: a listener that subscribes from
    /// inside the delivery would otherwise re-borrow the cell it is being read from.
    pub fn fire_erased(&self, event: &dyn Any, ty: TypeId) -> Propagation {
        let row = self.map.borrow().get(&ty).cloned().unwrap_or_default();
        for listener in row {
            if listener(event) == Propagation::Stop {
                return Propagation::Stop;
            }
        }
        Propagation::Bubble
    }
}

/// Delivers `event` from `from` upward, firing every typed listener on the way.
///
/// "Up the chain" is the tree's own parent chain: the origin, then its ancestors, and nothing
/// beside them — so a subscription is a statement about a subtree, not a global hook. `Stop` ends
/// the walk, which is what makes a listener an interceptor rather than an eavesdropper.
pub fn dispatch_up<T: 'static>(arena: &TreeArena, from: NodeId, event: &T) -> Propagation {
    dispatch_erased(arena, from, event as &dyn Any, TypeId::of::<T>())
}

/// The erased form of [`dispatch_up`], for events whose type is only known at runtime.
pub fn dispatch_erased(
    arena: &TreeArena,
    from: NodeId,
    event: &dyn Any,
    ty: TypeId,
) -> Propagation {
    let mut cursor = (arena.is_valid(from)).then_some(from);
    while let Some(node) = cursor {
        if arena.get(node).state.input.typed.fire_erased(event, ty) == Propagation::Stop {
            return Propagation::Stop;
        }
        cursor = if arena.is_valid(node) {
            arena.parent(node)
        } else {
            None
        };
    }
    Propagation::Bubble
}

#[cfg(test)]
#[path = "typed_tests.rs"]
mod typed_tests;
