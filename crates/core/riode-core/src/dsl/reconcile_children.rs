// Responsibility: Child reconciliation applying pure diff operations to the arena.

use crate::dsl::cleanup::purge_node;
use crate::dsl::diff::{diff_children, ChildOp};
use crate::dsl::element::Element;
use crate::reactive::ReactiveRuntime;
use crate::tree::SubscriberRouter;
use crate::tree::TreeArena;
use crate::tree::{DirtyFlags, LayoutNode, NodeId};
use std::cell::RefCell;
use std::rc::Rc;

pub fn reconcile_children(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    arena: &mut TreeArena,
    router: &mut SubscriberRouter,
    parent: NodeId,
    new_children: Vec<Element>,
) {
    let old_specs: Vec<(NodeId, Option<_>)> = arena
        .children(parent)
        .iter()
        .map(|&id| (id, arena.get(id).key.clone()))
        .collect();

    let mut new_keys: Vec<Option<_>> = new_children.iter().map(|c| c.key()).collect();
    let initial_keys = new_keys.clone();
    let ops = diff_children(&old_specs, &new_keys);

    let mut elements: Vec<Option<Element>> = new_children.into_iter().map(Some).collect();
    let mut resolved: Vec<Option<NodeId>> = (0..elements.len()).map(|_| None).collect();

    let mut removed_keys: Vec<String> = Vec::new();
    let mut kept_leavers: Vec<NodeId> = Vec::new();
    let mut reuse_count = 0usize;
    let mut create_count = 0usize;

    for op in ops.iter() {
        match op {
            ChildOp::Reuse { old, new_idx } => {
                reuse_count += 1;
                let new_idx = *new_idx;
                let elem = elements[new_idx].take().expect("Child already consumed");
                let key = new_keys[new_idx].take();
                let exit_mode = elem.presence_mode();
                let child_id = reconcile_guarded(runtime, arena, router, Some(*old), elem);
                if let Some(mode) = exit_mode {
                    arena.get_mut(child_id).state.core.exit_mode = mode;
                }
                arena.bind_key(key, child_id);
                resolved[new_idx] = Some(child_id);
            }
            ChildOp::Create { new_idx } => {
                create_count += 1;
                let new_idx = *new_idx;
                let elem = elements[new_idx].take().expect("Child already consumed");
                let key = new_keys[new_idx].take();
                let exit_mode = elem.presence_mode();
                let child_id = reconcile_guarded(runtime, arena, router, None, elem);
                if let Some(mode) = exit_mode {
                    arena.get_mut(child_id).state.core.exit_mode = mode;
                }
                // Enter: a fresh mount with a declaration animates IN from
                // the declared values, delayed by its child index times the
                // declaration's stagger.
                if let Some(declaration) = arena.get(child_id).style.enter.clone() {
                    if arena.get(child_id).state.core.entering.is_none() {
                        let node = arena.get(child_id);
                        let base_composite = node.style.paint.composite.clone();
                        let base_transform = node.state.core.declared_transform;
                        let run = crate::dsl::presence::ExitRun::start_entered(
                            declaration.transition,
                            declaration.targets,
                            base_composite,
                            base_transform,
                            declaration.stagger.unwrap_or(0.0) * new_idx as f32,
                        );
                        // Frame 0 paints the from-state: the presence step
                        // runs before the passes next frame, but this
                        // frame's passes run after the drain that mounts.
                        let (composite, transform) = run.paint();
                        let node = arena.get_mut(child_id);
                        node.state.core.entering = Some(run);
                        if let Some(composite) = composite {
                            node.style.paint.composite = Some(composite);
                        }
                        if let Some(offset) = transform {
                            node.transform = base_transform.multiply(&offset);
                        }
                        arena.enterers.push(child_id);
                        arena.mark_dirty(child_id, DirtyFlags::PAINT);
                    }
                }
                arena.bind_key(key, child_id);
                resolved[new_idx] = Some(child_id);
            }
            ChildOp::Remove(stale) => {
                // Presence: a node that declares an exit is kept mounted,
                // out of interaction, until the run lands. The mode decides
                // the flow contract: `Wait` keeps the leaver in the parent's
                // child order until it lands; `Pop` takes it out of the order
                // now — siblings reflow while the leaver animates as a ghost
                // the presence step still advances and purges on settle.
                if let Some(declaration) = arena.get(*stale).style.exit.clone() {
                    let already_leaving = arena.get(*stale).state.core.leaving.is_some();
                    let mode = arena.get(*stale).state.core.exit_mode;
                    if !already_leaving {
                        let node = arena.get(*stale);
                        let base_composite = node.style.paint.composite.clone();
                        let base_transform = node.state.core.declared_transform;
                        let run = crate::dsl::presence::ExitRun::start(
                            declaration.transition,
                            declaration.targets,
                            base_composite,
                            base_transform,
                        );
                        arena.get_mut(*stale).state.core.leaving = Some(run);
                        arena.leavers.push(*stale);
                        // The leaver's subtree learns about the exit through
                        // the container-provided context, not a callback.
                        if let Some(leaving) = arena.get(*stale).state.core.leave_signal.clone() {
                            leaving.set(true);
                        }
                        // Out of interaction the moment removal is decided:
                        // no clicks on a ghost.
                        arena.mark_dirty(*stale, DirtyFlags::INTERACTION);
                        tracing::debug!("riode: presence keeping node {:?} for exit", stale);
                    }
                    if mode == crate::dsl::presence::PresenceMode::Pop {
                        // Out of the child order now: the parent relayouts
                        // this frame; the leaver animates outside flow and
                        // the presence step purges it on settle.
                        removed_keys.push("<leaving>".into());
                        continue;
                    }
                    kept_leavers.push(*stale);
                    removed_keys.push("<leaving>".into());
                    continue;
                }
                // Read the key BEFORE the purge: after it the id dangles.
                let k = arena
                    .get(*stale)
                    .key
                    .as_ref()
                    .map(|k| k.0.to_string())
                    .unwrap_or_else(|| "<unkeyed>".into());
                removed_keys.push(k);
                purge_node(runtime, arena, router, *stale);
            }
        }
    }
    tracing::debug!(
        "riode: reconcile parent={parent:?} old={} new={} reuse={reuse_count} create={create_count} removed={removed_keys:?}",
        old_specs.len(),
        new_keys.len(),
    );

    let resolved: Vec<NodeId> = resolved
        .into_iter()
        .map(|slot| slot.expect("diff must cover every new child index"))
        .chain(kept_leavers.iter().copied())
        .collect();

    let order_changed = old_specs.len() != resolved.len()
        || old_specs
            .iter()
            .zip(resolved.iter())
            .any(|((old, _), new)| old != new);
    arena.set_children(parent, resolved);
    // The keys this reconcile just installed are the baseline the next
    // dynamic-children rebuild diffs against. Recording them here (not only
    // in the scheduler's drain) is what makes the FIRST post-mount rebuild
    // see a real diff: a group reconciled directly never went through the
    // drain that used to be the sole writer of `child_keys`, so its first
    // rebuild compared fresh keys against an empty baseline and silently
    // swallowed removals.
    arena.get_mut(parent).state.core.child_keys = initial_keys;
    if order_changed {
        arena.mark_dirty(parent, DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
    }
}

fn reconcile_guarded(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    arena: &mut TreeArena,
    router: &mut SubscriberRouter,
    existing: Option<NodeId>,
    elem: Element,
) -> NodeId {
    let depth = runtime.borrow().observer_depth();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        elem.reconcile(runtime, arena, router, existing)
    }));
    match result {
        Ok(id) => id,
        Err(payload) => {
            runtime.borrow_mut().truncate_observer_stack(depth);
            tracing::error!(
                "riode: child reconcile failed ({}); mounting blank node",
                crate::dsl::component::panic_message(&payload)
            );
            existing.unwrap_or_else(|| arena.insert(LayoutNode::default()))
        }
    }
}
