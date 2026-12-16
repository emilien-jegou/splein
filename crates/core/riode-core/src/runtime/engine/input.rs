// Responsibility: The input an engine has been handed and has not yet dispatched — pointer routing
// plus the queues that wait for the frame boundary — and the one place they are drained.

use super::imports::*;

use super::Engine;
use std::time::{Duration, Instant};

/// What the platform has handed the engine since the last frame.
///
/// Every queue here exists for one reason: a platform callback must not mutate the tree. Dispatch
/// happens inside the frame boundary, in a stated order — pointer first, then keys, then
/// compositions, then pastes, then wheels — because a press that moves focus has to land before the
/// key that uses that focus.
pub(super) struct InputQueue {
    /// Pointer routing: hit resolution, press capture, gesture recognition, and its own queue.
    pub(super) pointer: PointerInput,
    /// Key presses waiting for the next frame.
    pub(super) keys: Vec<KeyEvent>,
    /// Platform text-input steps (IME) waiting for the next frame.
    pub(super) compositions: Vec<Composition>,
    /// Pastes waiting for the next frame; `None` means "the app's own clipboard".
    pub(super) pastes: Vec<Option<String>>,
    /// Wheel scrolls waiting for the next frame.
    pub(super) wheels: Vec<WheelInfo>,
    /// What the last dispatch drained, by kind. Read once by the frame's report.
    ///
    /// Kept here rather than threaded through the pass section: the queues empty before any pass
    /// runs, and the frame that reports the cost is the frame that drained them.
    dispatched: InputEventCounts,
    /// When the oldest event still waiting was handed over, or `None` when nothing waited.
    ///
    /// The one number that separates "the frame was slow" from "no frame ran": every queue here is
    /// drained by the frame boundary, so an event queued while nothing has asked for a frame waits
    /// for whatever wakes the loop — and that wait is invisible in `timings.input`, which starts
    /// when the queue is already full.
    oldest_waiting: Option<Instant>,
    /// The wait the frame that last dispatched paid, for the report.
    waited: Option<Duration>,
}

impl InputQueue {
    /// Constructs an engine instance with a fresh reactive runtime.
    pub(super) fn new() -> Self {
        Self {
            pointer: PointerInput::new(),
            keys: Vec::new(),
            compositions: Vec::new(),
            pastes: Vec::new(),
            wheels: Vec::new(),
            dispatched: InputEventCounts::default(),
            oldest_waiting: None,
            waited: None,
        }
    }

    /// Whether anything at all is waiting to be dispatched.
    pub(super) fn has_queued(&self) -> bool {
        self.pointer.has_queued()
            || !self.keys.is_empty()
            || !self.compositions.is_empty()
            || !self.pastes.is_empty()
            || !self.wheels.is_empty()
    }

    /// What the next dispatch would drain, by kind: the queues as they stand.
    pub(super) fn queued(&self) -> InputEventCounts {
        InputEventCounts {
            pointer: self.pointer.queued_len(),
            keys: self.keys.len(),
            wheels: self.wheels.len(),
            text: self.compositions.len() + self.pastes.len(),
        }
    }

    /// What the last dispatch drained, and a zeroed count for the next one.
    pub(super) fn take_dispatched(&mut self) -> InputEventCounts {
        std::mem::take(&mut self.dispatched)
    }

    /// How long the oldest event in the last dispatch had been waiting, and clear it.
    pub(super) fn take_waited(&mut self) -> Option<Duration> {
        self.waited.take()
    }
}

impl Engine {
    /// Stamps the instant the queue started waiting, if this push is what started it.
    ///
    /// The *oldest* event is the one that decides how long the user waited, so the stamp is taken
    /// only when the queues were empty: a burst of sixty moves is sixty events with one arrival.
    fn mark_arrival(&mut self) {
        if !self.input.has_queued() && self.input.oldest_waiting.is_none() {
            self.input.oldest_waiting = Some(Instant::now());
        }
    }

    /// Queues a key press for dispatch at the start of the next frame.
    pub fn queue_key_event(&mut self, event: KeyEvent) {
        self.mark_arrival();
        self.input.keys.push(event);
    }

    /// Queues one platform text-input step for the focused editable leaf.
    ///
    /// Queued rather than dispatched inline for the same reason a key is: the step mutates a leaf's
    /// content and therefore the tree, which must happen inside the frame boundary, not inside the
    /// platform callback.
    pub fn queue_composition(&mut self, composition: Composition) {
        self.mark_arrival();
        self.input.compositions.push(composition);
    }

    /// Queues a paste into the focused editable run.
    ///
    /// `None` means "paste this app's own clipboard", i.e. what `Ctrl+C` last copied. That is the
    /// headless path and the fallback: a real window prefers the OS clipboard, because the user's
    /// last copy may well have been in another program.
    pub fn queue_paste(&mut self, text: Option<String>) {
        self.mark_arrival();
        self.input.pastes.push(text);
    }

    /// Queues a wheel scroll for dispatch at the start of the next frame.
    pub fn queue_wheel_event(&mut self, event: WheelInfo) {
        self.mark_arrival();
        self.input.wheels.push(event);
    }

    /// Queues a pointer event for dispatch at the start of the next frame.
    pub fn queue_pointer_event(&mut self, event: PointerEvent) {
        self.mark_arrival();
        self.input.pointer.queue(event);
    }

    /// Convenience for a press at a point.
    pub fn queue_pointer_down(&mut self, x: f32, y: f32) {
        self.mark_arrival();
        self.input.pointer.queue_down(x, y);
    }

    /// Convenience for a release at a point.
    pub fn queue_pointer_up(&mut self, x: f32, y: f32) {
        self.mark_arrival();
        self.input.pointer.queue_up(x, y);
    }

    /// Convenience for a pointer move to a point, classified as drag or hover by the router.
    pub fn queue_pointer_move(&mut self, x: f32, y: f32) {
        self.mark_arrival();
        self.input.pointer.queue_move(x, y);
    }

    /// Pointer position the engine last saw, absent while the pointer is outside the window.
    pub fn pointer_position(&self) -> Option<Point> {
        self.input.pointer.position()
    }

    /// Whether the pointer has travelled far enough past a press to count as a drag.
    ///
    /// Diagnostics, and how a test can tell a recognised gesture from an armed one: a press
    /// alone is not a drag, and treating it as one is how "the card is stuck to the cursor"
    /// bugs get introduced.
    pub fn pointer_is_dragging(&self) -> bool {
        self.input.pointer.is_dragging()
    }

    /// Releases any gesture the engine is holding, for instance when the window loses focus
    /// or the pointer leaves the surface.
    ///
    /// This gives up the capture as well as the hover. A drag that is only half-released keeps
    /// sending moves to the view it was pressed on, so the view follows a pointer that no
    /// longer exists.
    pub fn cancel_pointer_gesture(&mut self) {
        self.input.pointer.cancel_gesture(&mut self.scheduler);
    }

    /// Drains queued pointer events, returning the state left behind by the last one.
    pub(super) fn dispatch_queued_events(&mut self) -> Option<PointerOutcome> {
        let _probe = self
            .input
            .has_queued()
            .then(|| crate::runtime::semantic_probe(crate::runtime::Marker::EventDispatch));
        // Read before the drain empties the queues: the wait this frame pays is the age of the
        // oldest event it is about to dispatch.
        self.input.waited = self.input.oldest_waiting.take().map(|at| at.elapsed());
        let last_delta = self.scheduler.clock.last_delta();
        let wall_delta = self.scheduler.clock.wall_delta();
        // Counted before the drain: what is queued now is exactly what this frame dispatches.
        let dispatched = self.input.queued();
        self.input.dispatched = dispatched;
        let outcome = self
            .input
            .pointer
            .dispatch(&mut self.scheduler, last_delta, wall_delta);
        // Keys run after the pointer queue so a press that moves focus lands
        // before the key that uses it. Wheels run with them: position-routed,
        // needing no focus, but sharing the frame boundary for signal writes.
        for key in std::mem::take(&mut self.input.keys) {
            self.input.pointer.router_mut().dispatch_key(
                &mut self.scheduler.arena,
                self.scheduler.root,
                &key,
            );
        }
        // Compositions run after keys and before wheels: an input method's step belongs with the
        // typing it continues, and must see focus as the last key left it.
        for composition in std::mem::take(&mut self.input.compositions) {
            self.input
                .pointer
                .router_mut()
                .dispatch_composition(&mut self.scheduler.arena, &composition);
        }
        for paste in std::mem::take(&mut self.input.pastes) {
            let text = paste.or_else(|| self.clipboard_text());
            if let Some(text) = text {
                self.input
                    .pointer
                    .router_mut()
                    .dispatch_paste(&mut self.scheduler.arena, &text);
            }
        }
        for wheel in std::mem::take(&mut self.input.wheels) {
            let observed = crate::input::event::ObsEvent::Wheel(wheel);
            let actions = self.scheduler.runtime.borrow().observer_actions(&observed);
            for action in actions {
                action(&observed);
            }
            self.input.pointer.router_mut().dispatch_wheel(
                &mut self.scheduler.arena,
                self.scheduler.root,
                &wheel,
            );
        }
        outcome
    }

    /// Hands a queued `clip.write(…)` to the router, which is what syncs it to the OS.
    ///
    /// Before the frame's own input, so a copy the view asked for last frame is already in the
    /// clipboard when this frame's paste handler runs. The payload is published to readers for the
    /// same reason: a view that draws a thumbnail of what it just copied reads it on this frame.
    pub(super) fn drain_clipboard_queue(&mut self) {
        let queued = { self.scheduler.runtime.borrow_mut().take_clipboard() };
        if let Some(payload) = queued {
            self.input.pointer.router_mut().set_clipboard(payload);
            self.publish_clipboard();
        }
    }
}

#[cfg(test)]
#[path = "input_wait_tests.rs"]
mod input_wait_tests;
