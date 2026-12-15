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
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    arena: &mut TreeArena,
    child_id: NodeId,
    declaration: Option<&crate::dsl::presence::ExitDeclaration>,
    new_idx: usize,
) {
    if arena.get(child_id).state.core.entering.is_some() {
        return;
    }
    let Some(declaration) = declaration else {
        // No `enter=` on the element: a component that declared its own arrival with `use_enter` gets
        // the clock flavour instead. The two are alternatives rather than a sum — the element states
        // which axes move, the hook states how long the component takes to paint itself — and a call
        // site that writes both has said two different things about one arrival.
        start_arrival(runtime, arena, child_id);
        return;
    };
    let node = arena.get(child_id);
    let base = crate::dsl::presence_exit::Base {
        composite: node.style.paint.composite.clone(),
        transform: node.state.core.declared_transform,
    };
    let run = crate::dsl::presence_exit::ExitRun::start_entered()
        .transition(declaration.transition)
        .targets(declaration.targets)
        .base(base.clone())
        .stagger_secs(declaration.stagger.unwrap_or(0.0) * new_idx as f32)
        .call();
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

/// Starts the arrival a component filed with `use_enter`, for a node that declares no `enter=`.
///
/// The join is the owner scope, exactly as a removal's is (`self_departure`): a hook has a scope and no
/// node, a mount has a node and no scope, and the scope identity is what pairs them. The arrival is
/// cleared as it is taken, so one filing starts one run — a rebuild that mounts a second box starts a
/// second arrival only if the body filed one again.
fn start_arrival(runtime: &Rc<RefCell<ReactiveRuntime>>, arena: &mut TreeArena, child_id: NodeId) {
    let Some(scope) = arena.get(child_id).owner_scope.clone() else {
        return;
    };
    // Not cleared here: the component keeps painting from those signals, and the scope that filed
    // them owns their lifetime — the purge frees them, exactly as it does a departure's.
    let Some(arrival) = runtime.borrow().component_arrival(&scope) else {
        return;
    };
    let base = departure_base(arena, child_id);
    let run =
        crate::dsl::presence_exit::ExitRun::clock_entered(arrival.completion.secs(), base, arrival);
    arena.begin_enter(child_id, run);
    arena.mark_dirty(child_id, DirtyFlags::PAINT);
}

/// Starts the declared exit run on a removed node: the run is stored, the
/// node joins the leaver list, its subtree learns through the
/// container-provided context (not a callback), and it leaves interaction
/// the moment removal is decided — no clicks on a ghost.
fn start_exit_run(
    arena: &mut TreeArena,
    stale: NodeId,
    declaration: &crate::dsl::presence::ExitDeclaration,
) {
    let node = arena.get(stale);
    let base = crate::dsl::presence_exit::Base {
        composite: node.style.paint.composite.clone(),
        transform: node.state.core.declared_transform,
    };
    let run = crate::dsl::presence_exit::ExitRun::start(
        declaration.transition,
        declaration.targets,
        base,
    );
    arena.begin_leave(stale, run);
    if let Some(leaving) = arena.get(stale).state.core.leave_signal {
        leaving.set(true);
    }
    arena.mark_dirty(stale, DirtyFlags::INTERACTION);
    tracing::debug!("riode: presence keeping node {:?} for exit", &stale);
}

/// Starts a departure on a removed subtree: the node, and every descendant that declares its own
/// exit, start together.
///
/// A departure is inherited. `start_exit_run` used to read one node's `style.exit`, so a component
/// that animates out `from inside its body` — an element in its own `view!`, which is where a
/// declaration belongs — could not be removed at all: the box the parent held declared nothing, so
/// the whole subtree was purged on the spot. The removal is the unit, so the walk is the unit too.
///
/// Returns whether anything departs. When only a descendant declares, the removed box still takes
/// a run — a zero one — because the purge has to have something to wait on and the flow contract
/// belongs to the node that had a slot.
fn start_departure(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    arena: &mut TreeArena,
    stale: NodeId,
) -> bool {
    let mut stack = vec![stale];
    let mut starts: Vec<(
        NodeId,
        Option<crate::dsl::presence::ExitDeclaration>,
        Option<crate::dsl::presence::Departure>,
    )> = Vec::new();
    while let Some(id) = stack.pop() {
        if !arena.is_valid(id) {
            continue;
        }
        let children: Vec<NodeId> = arena.each_child(id).collect();
        stack.extend(children);
        // A node already leaving keeps the run it has; restarting it would jump the trajectory.
        if arena.get(id).state.core.leaving.is_some() {
            continue;
        }
        starts.push((
            id,
            arena.get(id).style.exit.clone(),
            self_departure(runtime, arena, id),
        ));
    }
    if !starts
        .iter()
        .any(|(_, declared, departure)| declared.is_some() || departure.is_some())
    {
        return false;
    }
    for (id, declaration, departure) in starts {
        // A component that asked for a departure with `use_exit` times its own removal; the axes
        // `exit=` declares are a different thing and the call site may state both.
        if let Some(departure) = departure {
            let base = departure_base(arena, id);
            let run = crate::dsl::presence_exit::ExitRun::clock(
                departure.completion.secs(),
                base,
                departure,
            );
            arena.begin_leave(id, run);
            if let Some(leaving) = arena.get(id).state.core.leave_signal {
                leaving.set(true);
            }
            arena.mark_dirty(id, DirtyFlags::INTERACTION);
            continue;
        }
        let declaration = match declaration {
            Some(declaration) => declaration,
            // Inherited only: the box itself declares no motion, it just holds the departure.
            None if id == stale => crate::dsl::presence::ExitDeclaration {
                transition: crate::anim::transition::Transition::ease(0.0),
                targets: Default::default(),
                stagger: None,
            },
            None => continue,
        };
        start_exit_run(arena, id, &declaration);
    }
    true
}

/// Whether this node's departure makes the replacement wait for it.
fn blocks_the_swap(runtime: &Rc<RefCell<ReactiveRuntime>>, arena: &TreeArena, id: NodeId) -> bool {
    self_departure(runtime, arena, id).is_some_and(|departure| departure.blocks)
}

/// The departure the component owning this node declared, if it owns one.
fn self_departure(
    runtime: &Rc<RefCell<ReactiveRuntime>>,
    arena: &TreeArena,
    id: NodeId,
) -> Option<crate::dsl::presence::Departure> {
    let scope = arena.get(id).owner_scope.clone()?;
    runtime.borrow().component_departure(&scope)
}

/// The paint a departure clock is measured over — the same base an exit run captures.
fn departure_base(arena: &TreeArena, id: NodeId) -> crate::dsl::presence_exit::Base {
    let node = arena.get(id);
    crate::dsl::presence_exit::Base {
        composite: node.style.paint.composite.clone(),
        transform: node.state.core.declared_transform,
    }
}

/// Files a placement incident for every key a child list uses twice.
///
/// A key is what the diff pairs by, so two children with one key is not a cosmetic mistake: the second
/// adopts the first's identity or is dropped, and the app reads as "a row vanished". Nothing else in
/// the tree notices, which is why it is filed here rather than left to the app to discover.
///
/// Reported per list rather than per child, and deduped by the incident registry, so a list that keeps
/// its collision across frames files one entry rather than one per frame.
fn report_duplicate_keys(parent: NodeId, keys: &[Option<crate::foundation::Key>]) {
    let mut seen: std::collections::HashSet<&crate::foundation::Key> =
        std::collections::HashSet::new();
    for key in keys.iter().flatten() {
        if !seen.insert(key) {
            super::imports::note(
                super::imports::IncidentKind::Placement,
                "reconcile_children",
                format!(
                    "node {} has two children keyed {key:?}: the diff pairs by key, so the second \
                     adopts the first's identity",
                    parent.packed()
                ),
            );
        }
    }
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
    report_duplicate_keys(parent, &new_keys);
    let initial_keys = new_keys.clone();
    let ops = diff_children(&old_specs, &new_keys);

    // A blocking departure holds the swap: a child that leaves with `use_exit_block` keeps the
    // parent's current children and parks the list it was about to build, until the departure lands.
    // The rule is the *list*, not the one child, because a replacement is a list — mounting half of
    // one beside a leaver is the double-flow frame the block form exists to avoid.
    let blocked: Vec<NodeId> = ops
        .iter()
        .filter_map(|op| match op {
            ChildOp::Remove(stale) if blocks_the_swap(runtime, arena, *stale) => Some(*stale),
            _ => None,
        })
        .collect();
    if !blocked.is_empty() {
        for stale in &blocked {
            start_departure(runtime, arena, *stale);
        }
        arena.get_mut(parent).state.core.held_children = Some(new_children);
        return;
    }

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
                enter_mounted_child(runtime, arena, child_id, declaration.as_ref(), new_idx);
                arena.bind_key(key, child_id);
                resolved[new_idx] = Some(child_id);
            }
            ChildOp::Remove(stale) => {
                // Presence: a node that departs is kept mounted, out of interaction, until the
                // run lands. The mode decides the flow contract: `Wait` keeps the leaver in the
                // parent's child order until it lands; `Pop` takes it out of the order now —
                // siblings reflow while the leaver animates as a ghost the presence step still
                // advances and purges on settle.
                if start_departure(runtime, arena, *stale) {
                    let mode = arena.get(*stale).state.core.exit_mode;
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
    // Entered before the boundary so the level is counted even when the element panics on it: the
    // stack this reports is the one an unwind has to cross.
    let _level = super::reconcile_depth::DepthGuard::enter();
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
