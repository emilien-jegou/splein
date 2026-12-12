// Single responsibility: The engine's per-frame presence step — advance leavers, apply their
// fade and offsets over the captured bases, purge the settled.

use super::imports::purge_node;
use super::imports::ExitRun;
use super::imports::SlotPhase;
use super::scheduler::FrameScheduler;
use super::imports::DirtyFlags;

/// Advances every leaving and entering node by `dt` seconds.
///
/// Called once per frame, after the clock ticks and before the passes: a
/// run's fade and offset land in the same frame's layout and paint, so an
/// exit never strobes one un-faded frame. A node whose tree was purged by
/// another path (an ancestor's teardown) is dropped from the list silently.
pub fn run_presence_step(scheduler: &mut FrameScheduler, dt: f32) {
    if !scheduler.arena.is_settling_presence() {
        return;
    }
    // Leavers: advance, re-apply over the captured bases, purge the settled.
    //
    // The list is the slots themselves — every live slot whose phase is `Leaving` — so a node that
    // was purged between two frames cannot still be named here. Purging an ancestor mid-loop can
    // still take a descendant that this snapshot already handed out, which is the one validity
    // check that stays.
    let ids = scheduler.arena.nodes_in_phase(SlotPhase::Leaving);
    let mut settled = Vec::new();
    for id in ids {
        if !scheduler.arena.is_valid(id) {
            continue;
        }
        let Some((run, done)) = scheduler.arena.advance_leaving(id, dt) else {
            continue;
        };
        // A hook-timed departure is a *clock* the component paints itself with: publish where it is
        // as the run advances, so `opacity={exit.progress().map(…)}` reads the same frame the axes
        // of any other leaver would be applied in.
        if let Some(departure) = &run.departure {
            departure.progress.try_set(run.progress());
            if done {
                departure.done.try_set(true);
            }
        }
        apply_run(scheduler, id, &run);
        if done {
            settled.push(id);
        }
    }
    for id in settled {
        if !scheduler.arena.is_valid(id) {
            continue;
        }
        // A departure is inherited, so the purge waits for the whole subtree: an inner run that is
        // longer than the outer one is still painting, and purging here would cut it. The node
        // keeps its landed run — it is already drawn at its exit target — and the check is retried
        // next frame, for free, because it is still `Leaving`.
        if scheduler.arena.descendants_departing(id) {
            continue;
        }
        tracing::debug!("riode: presence exit complete, purging {:?}", id);
        let parent = scheduler.arena.parent(id);
        purge_node(&scheduler.runtime, &mut scheduler.arena, &mut scheduler.router, id);
        // A blocking departure was holding its parent's next child list; the purge is the moment
        // the swap may happen, and it happens in the same frame so the replacement is not a frame
        // late.
        if let Some(parent) = parent {
            release_held_children(scheduler, parent);
        }
    }

    // Enterers: same per-frame application, but the node is fully live —
    // in interaction and in layout — and simply drops off the list when the
    // axes land, returning the declared composite and transform.
    for id in scheduler.arena.nodes_in_phase(SlotPhase::Entering) {
        let Some((run, done)) = scheduler.arena.advance_entering(id, dt) else {
            continue;
        };
        // A `use_enter` arrival is a clock the component paints itself with, so it is published the
        // same way a departure's is — and this is the one line that makes the hook symmetric with
        // `use_exit`: an axes-declared `enter=` has no signal to write and skips it.
        if let Some(arrival) = &run.arrival {
            arrival.progress.try_set(run.progress());
            if done {
                arrival.done.try_set(true);
            }
        }
        apply_run(scheduler, id, &run);
        if done {
            tracing::debug!("riode: presence enter complete on {:?}", id);
            scheduler.arena.end_enter(id);
        }
    }
}

/// Reconciles the child list a blocking departure was holding back, once nothing under the parent
/// is still departing.
fn release_held_children(scheduler: &mut FrameScheduler, parent: crate::tree::NodeId) {
    if !scheduler.arena.is_valid(parent) {
        return;
    }
    if scheduler.arena.descendants_departing(parent) {
        return;
    }
    let held = scheduler.arena.get_mut(parent).state.core.held_children.take();
    let Some(children) = held else {
        return;
    };
    tracing::debug!("riode: the swap a blocking departure held is released");
    crate::dsl::reconcile_children::reconcile_children(
        &scheduler.runtime,
        &mut scheduler.arena,
        &mut scheduler.router,
        parent,
        children,
    );
}

/// Applies a run's current paint state to its node.
fn apply_run(scheduler: &mut FrameScheduler, id: crate::tree::NodeId, run: &ExitRun) {
    // The node's own box, read before the mutable borrow: a scale is placed
    // about the centre of the box being drawn.
    let rect = scheduler.arena.get(id).resolved_rect;
    let (composite, offset) = run.paint(rect);
    scheduler.arena.mark_dirty(id, DirtyFlags::PAINT | DirtyFlags::INTERACTION);
    let node = scheduler.arena.get_mut(id);
    if let Some(composite) = composite {
        node.style.paint.composite = Some(composite);
    }
    if let Some(translation) = offset {
        node.transform = run.base.transform.multiply(&translation);
    } else {
        node.transform = run.base.transform;
    }
}
