// Responsibility: Child reconciliation applying pure diff operations to the arena.

use crate::dsl::cleanup::purge_node;
use crate::dsl::diff::{diff_children, ChildOp};
use crate::dsl::element::Element;
use crate::dsl::reconcile_ctx::ReconcileCtx;
use crate::reactive::ReactiveRuntime;
use crate::tree::SubscriberRouter;
use crate::tree::TreeArena;
use crate::tree::{DirtyFlags, LayoutNode, NodeId};
use std::cell::RefCell;
use std::rc::Rc;

/// Starts the declared enter run for a freshly mounted child: the run
/// animates IN from the declared values, delayed by the child index times
/// the declaration's stagger. Frame 0 paints the from-state: the presence
/// step runs before the passes next frame, but this frame's passes run
/// after the drain that mounts.
fn enter_mounted_child(
    arena: &mut TreeArena,
    child_id: NodeId,
    declaration: Option<&crate::dsl::presence::ExitDeclaration>,
    new_idx: usize,
) {
    let Some(declaration) = declaration else { return };
    if arena.get(child_id).state.core.entering.is_some() {
        return;
    }
    let node = arena.get(child_id);
    let base = crate::dsl::presence_exit::Base {
        composite: node.style.paint.composite.clone(),
        transform: node.state.core.declared_transform,
    };
    let run = crate::dsl::presence_exit::ExitRun::start_entered(
        declaration.transition,
        declaration.targets,
        base.clone(),
        declaration.stagger.unwrap_or(0.0) * new_idx as f32,
    );
    let rect = arena.get(child_id).resolved_rect;
    let (composite, transform) = run.paint(rect);
    if let Some(composite) = composite {
        arena.get_mut(child_id).style.paint.composite = Some(composite);
    }
    if let Some(offset) = transform {
        let transform = base.transform.multiply(&offset);
        arena.get_mut(child_id).transform = transform;
    }
    // The run is the membership: storing it is what puts the node in the entering phase, and the
    // step finds it there. A list beside the run would be the same fact written a second time.
    arena.begin_enter(child_id, run);
    arena.mark_dirty(child_id, DirtyFlags::PAINT);
}

/// Starts the declared exit run on a removed node: the run is stored, the
/// node joins the leaver list, its subtree learns through the
/// container-provided context (not a callback), and it leaves interaction
/// the moment removal is decided — no clicks on a ghost.
fn start_exit_run(arena: &mut TreeArena, stale: NodeId, declaration: &crate::dsl::presence::ExitDeclaration) {
    let node = arena.get(stale);
    let base = crate::dsl::presence_exit::Base {
        composite: node.style.paint.composite.clone(),
        transform: node.state.core.declared_transform,
    };
    let run =
        crate::dsl::presence_exit::ExitRun::start(declaration.transition, declaration.targets, base);
    arena.begin_leave(stale, run);
    if let Some(leaving) = arena.get(stale).state.core.leave_signal {
        leaving.set(true);
    }
    arena.mark_dirty(stale, DirtyFlags::INTERACTION);
    tracing::debug!("riode: presence keeping node {:?} for exit", &stale);
}

pub(crate) fn reconcile_children(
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
                // Taking a child back is a revival, not a fresh reconcile: its exit run is still
                // in flight from the frame that removed it, and the presence step would keep
                // advancing that run over a node the parent now holds — purging a live child. One
                // door, because reuse is the only way a removal is ever undone.
                arena.end_leave(*old);
                let child_id = reconcile_guarded(runtime, arena, router, Some(*old), elem);
                arena.get_mut(child_id).state.core.exit_mode = exit_mode.unwrap_or_default();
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
                arena.get_mut(child_id).state.core.exit_mode = exit_mode.unwrap_or_default();
                let declaration = arena.get(child_id).style.enter.clone();
                enter_mounted_child(arena, child_id, declaration.as_ref(), new_idx);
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
                        start_exit_run(arena, *stale, &declaration);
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
                    .map(|k| k.as_str().to_string())
                    .unwrap_or_else(|| "<unkeyed>".into());
                purge_node(runtime, arena, router, *stale);
                removed_keys.push(k);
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

pub(crate) fn reconcile_guarded(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    arena: &mut TreeArena,
    router: &mut SubscriberRouter,
    existing: Option<NodeId>,
    elem: Element,
) -> NodeId {
    let depth = runtime.borrow().observer_depth();
    match crate::runtime::panic::boundary("reconcile", || {
        let mut ctx = ReconcileCtx::new(runtime, arena, router);
        elem.reconcile(&mut ctx, existing)
    }) {
        Ok(id) => id,
        Err(_incident) => {
            // The incident block is the narration; this arm mounts the blank node and returns.
            runtime.borrow_mut().truncate_observer_stack(depth);
            existing.unwrap_or_else(|| arena.insert(LayoutNode::default()))
        }
    }
}
