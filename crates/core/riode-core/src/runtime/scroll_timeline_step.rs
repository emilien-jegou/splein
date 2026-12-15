// Single responsibility: The engine's per-frame scroll-timeline step — seek every declaring node's
// pose from this frame's geometry.

use super::imports::DirtyFlags;
use super::scheduler::FrameScheduler;

/// Seeks the pose of every box whose motion is driven by its own travel through the viewport.
///
/// Called once per frame, after layout has measured the boxes and after the paint drain has
/// installed the declared paint, and before damage: the pose written here is the last word on a
/// node's composite for this frame, and the dirty mark it leaves is what makes the frame's damage
/// cover it.
///
/// It writes paint only — the fade rides the composite, the offsets ride the transform, and the
/// slot is untouched. That is the invariant the whole feature rests on: a box measured through a
/// rectangle it is itself displacing would chase its own tail, one frame behind, for as long as it
/// stayed on screen.
pub fn run_scroll_timeline_step(scheduler: &mut FrameScheduler, viewport_h: f32) {
    for id in scheduler.arena.scroll_timeline_nodes() {
        // The *slot*, not the box being drawn: this node's pose is what the step is about to
        // write, and measuring through it would feed the answer back into the question.
        let rect = scheduler.arena.node_slot_rect(id);
        let base_transform = scheduler.arena.get(id).state.core.declared_transform;
        // Scoped so the timeline borrow ends before the arena is marked dirty.
        let pose = {
            let node = scheduler.arena.get_mut(id);
            let Some(timeline) = node.style.scroll_timeline.as_mut() else {
                continue;
            };
            let progress = crate::anim::scroll_range::crossing(rect.y, rect.height, viewport_h);
            timeline
                .pose()
                .progress(progress)
                .rect(rect)
                .viewport_h(viewport_h)
                .base_transform(base_transform)
                .call()
        };
        // `None` — this box already paints the pose its crossing asks for. A still page costs
        // one rect and one comparison per declaring node, and no repaint.
        let Some((composite, transform)) = pose else {
            continue;
        };
        scheduler.arena.mark_dirty(id, DirtyFlags::PAINT);
        let node = scheduler.arena.get_mut(id);
        node.transform = transform;
        if let Some(composite) = composite {
            node.style.paint.composite = Some(composite);
        }
    }
}

#[cfg(test)]
#[path = "scroll_timeline_step_tests.rs"]
mod tests;
