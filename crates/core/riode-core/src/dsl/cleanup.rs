// Single responsibility: Retained node removal and subscriber disposal helpers.

use crate::reactive::ReactiveRuntime;
use crate::tree::NodeId;
use crate::tree::SubscriberRouter;
use crate::tree::TreeArena;
use std::cell::RefCell;
use std::rc::Rc;

/// Detaches all children of a node and purges their retained resources and subscribers.
pub(crate) fn clean_orphaned_children(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    arena: &mut TreeArena,
    router: &mut SubscriberRouter,
    id: NodeId,
) {
    // Borrowed emptiness check + single owned copy: the old code built (and
    // for wide parents allocated) the child list twice — once to test empty,
    // once to iterate.
    if arena.each_child(id).next().is_none() {
        return;
    }
    let old_children = arena.children(id);
    for child in old_children {
        purge_node(runtime, arena, router, child);
    }
    arena.set_children(id, Vec::new());
}

/// Files the spans of a subtree that is about to be destroyed, keyed by node identity.
///
/// Only keyed nodes are filed: an unkeyed node has no identity to come back as, so nothing could
/// ever be restored onto it. The walk is an explicit stack for the same reason the removal is —
/// a deep tree must not recurse.
fn remember_spans(arena: &mut TreeArena, node: NodeId) {
    let mut stack = vec![node];
    while let Some(current) = stack.pop() {
        if !arena.is_valid(current) {
            continue;
        }
        let current_node = arena.get(current);
        let filed = match current_node.key.clone() {
            Some(key) => current_node
                .kind
                .primitive()
                .and_then(|p| p.selected_span(&current_node.state))
                .map(|span| (key, span)),
            None => None,
        };
        if let Some((key, span)) = filed {
            arena.selection_memory_mut().remember(key, span);
        }
        stack.extend(arena.each_child(current));
    }
}

/// Removes a node subtree from the arena and disposes all its bound reactive subscribers.
///
/// A keyed row leaving the tree also takes its hook state with it — React semantics: unmount
/// destroys state, re-adding mounts fresh. The node never carries the instance its hooks were
/// filed under (hooks allocate during the build, before the node exists), so the pairing was
/// recorded at build time and is read back here, per purged node, so removing a whole list
/// drops every row rather than only the container.
pub(crate) fn purge_node(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    arena: &mut TreeArena,
    router: &mut SubscriberRouter,
    node: NodeId,
) {
    // Before the state is gone, not after: a selected row that scrolls out of a virtual list has
    // to hand its span to the memory while there is still something to read.
    remember_spans(arena, node);
    // Shared-element hand-off (§5.2): while the unmounting holder is still
    // readable, record the rect its layout_id names, so the next holder can
    // spring from it.
    {
        let style = &arena.get(node).style;
        if let Some(id) = style.layout_id.clone() {
            let mut rt = runtime.borrow_mut();
            let rect = rt.snapshot().get(node.packed());
            if let Some(rect) = rect {
                rt.record_layout_id(id, rect);
            }
        }
    }
    // A departed component's handle is registered against the scope that built it, and a scope can
    // be reused by a later instance — so the registrations are collected *before* the walk takes the
    // owners with it, and released after.
    //
    // The scopes are read off the nodes themselves (a `#[component]` stamped its body's scope, a
    // keyed row stamped its own on every element it produced) and released through the runtime's
    // node count. A scope that still owns a surviving node is *not* disposed here: that is the whole
    // point of counting, since one row may be several nodes and removing one of them must not drop
    // state its siblings are still using.
    let mut scopes = Vec::new();
    let mut stack = vec![node];
    while let Some(id) = stack.pop() {
        if !arena.is_valid(id) {
            continue;
        }
        let children: Vec<NodeId> = arena.each_child(id).collect();
        stack.extend(children);
        if let Some(scope) = arena.get(id).owner_scope.clone() {
            scopes.push(scope);
        }
    }
    arena.remove_with(node, |removed_id, _key| {
        let orphaned_subs = router.unbind_node(removed_id);
        let mut rt = runtime.borrow_mut();
        rt.unwatch_geometry(removed_id.packed());
        for sub in orphaned_subs {
            rt.dispose_subscriber(sub);
        }
    });
    // Owned, in removal order, so the runtime borrow is taken once per transition rather than held
    // across the whole walk.
    let disposed: Vec<_> = {
        let mut rt = runtime.borrow_mut();
        scopes
            .into_iter()
            .filter(|scope| rt.release_scope(scope))
            .collect()
    };
    // Outside the arena and runtime borrows: dropping a cell runs its teardown, which may read
    // or write signals, and disposes its effect through this same runtime.
    for scope in disposed {
        runtime.borrow_mut().clear_departure(&scope);
        runtime.borrow_mut().clear_arrival(&scope);
        crate::reactive::hooks::drop_instance_subtree_state(runtime, &scope);
    }
}
