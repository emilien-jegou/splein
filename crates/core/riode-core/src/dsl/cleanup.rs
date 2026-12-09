// Single responsibility: Retained node removal and subscriber disposal helpers.

use crate::input::selection_memory;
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
fn remember_spans(arena: &TreeArena, node: NodeId) {
    let mut stack = vec![node];
    while let Some(current) = stack.pop() {
        if !arena.is_valid(current) {
            continue;
        }
        let current_node = arena.get(current);
        if let Some(key) = current_node.key.clone() {
            let span = current_node
                .kind
                .primitive()
                .and_then(|p| p.selected_span(&current_node.state));
            if let Some(span) = span {
                selection_memory::remember(key, span);
            }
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
            let rt = runtime.borrow();
            let rect = rt.snapshot().get(node.packed());
            if let Some(rect) = rect {
                crate::dsl::layout_id::record(id, rect);
            }
        }
    }
    // A departed component's handle is registered against the scope that built it, and a scope can
    // be reused by a later instance — so the registrations are collected *before* the walk takes the
    // owners with it, and cleared after.
    let mut scopes = Vec::new();
    let mut stack = vec![node];
    while let Some(id) = stack.pop() {
        if !arena.is_valid(id) {
            continue;
        }
        let children: Vec<NodeId> = arena.each_child(id).collect();
        stack.extend(children);
        if let Some(scope) = arena
            .get(id)
            .component_owner
            .as_ref()
            .and_then(|owner| owner.scope.clone())
        {
            scopes.push(scope);
        }
    }
    let mut instances = Vec::new();
    arena.remove_with(node, |removed_id, key| {
        let orphaned_subs = router.unbind_node(removed_id);
        let mut rt = runtime.borrow_mut();
        rt.unwatch_geometry(removed_id.packed());
        for sub in orphaned_subs {
            rt.dispose_subscriber(sub);
        }
        if let Some(key) = key {
            if let Some(instance) = rt.element_hook_instance(&key) {
                // Unlink now: the pairing describes a live row, and the state it points at is
                // about to be dropped below.
                rt.unlink_element_hook_instance(&key);
                instances.push(instance);
            }
        }
    });
    if !scopes.is_empty() {
        let mut rt = runtime.borrow_mut();
        for scope in scopes {
            rt.clear_departure(&scope);
        }
    }
    // Outside the arena/runtime borrows: dropping a cell runs its teardown, which may read
    // or write signals, and disposes its effect through this same runtime.
    for instance in instances {
        crate::reactive::hooks::drop_instance_subtree_state(runtime, &instance);
    }
}
