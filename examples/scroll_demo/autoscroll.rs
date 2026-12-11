// Responsibility: Drag-autoscroll extension — per-frame glue between the engine's drag state and the client's scroll handles.

//! The half of drag autoscroll that needs a window. The policy is in `riode_primitives::input::drag_autoscroll`
//! (pure, tested with no layout); what is left here is the frame loop: is a selection drag held, where
//! is the pointer, how long was the last frame, and which scrollers exist.
//!
//! Why an extension and not the engine: the engine knows the drag and the caret but not the scroll
//! handles, which live in the client. Both values are already published (`pointer_position`,
//! `pointer_is_dragging`, `selection_caret_rect`), so the loop below is all that was missing.
//!
//! The second half of the job is less obvious: a selection only grows on a pointer *move*, and the
//! pointer is standing still while the view crawls. So every frame that scrolls re-sends the pointer
//! position, which is what pulls the selection across the content that just arrived.

use riode::prelude::*;
use riode::riode_primitives::input::drag_autoscroll;
use std::cell::RefCell;
use std::time::Instant;

thread_local! {
    /// The scrollers a selection drag may crawl. Keyed by name because a component body runs again
    /// on every rebuild and the same card must not append a second entry each time.
    static HANDLES: RefCell<Vec<(&'static str, ScrollHandle)>> = const { RefCell::new(Vec::new()) };
}

/// Registers (or replaces) the scroller `name` calls its own.
pub fn register(name: &'static str, handle: ScrollHandle) {
    HANDLES.with(|slots| {
        let mut slots = slots.borrow_mut();
        match slots.iter_mut().find(|(slot, _)| *slot == name) {
            Some(entry) => entry.1 = handle,
            None => slots.push((name, handle)),
        }
    });
}

pub struct DragScroll {
    last: Instant,
}

impl DragScroll {
    pub fn new() -> Self {
        Self {
            last: Instant::now(),
        }
    }
}

impl Default for DragScroll {
    fn default() -> Self {
        Self::new()
    }
}

impl AppExtension for DragScroll {
    fn on_update(&mut self, engine: &mut Engine) -> bool {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32();
        self.last = now;
        // A hover, a press that has not travelled, or a wheel must leave the view alone: only a held
        // drag with a live selection crawls.
        if !engine.pointer_is_dragging() || engine.selection_caret_rect().is_none() {
            return false;
        }
        let Some(pointer) = engine.pointer_position() else {
            return false;
        };
        let handles: Vec<ScrollHandle> =
            HANDLES.with(|slots| slots.borrow().iter().map(|(_, h)| h.clone()).collect());
        if !drag_autoscroll(&handles, pointer, dt) {
            return false;
        }
        engine.queue_pointer_move(pointer.x, pointer.y);
        true
    }
}
