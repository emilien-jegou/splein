// Responsibility: Delivering one window event to the input bridge, the clipboard chords, the file drag, and the extensions.

use super::clipboard::{ClipboardEdit, OsClipboardSync};
use super::imports::*;
use super::pointer::PointerBridge;
use std::path::PathBuf;
use winit::event::WindowEvent;
use winit::window::Window;

/// The drag state a window event can change, and the drops waiting for the next frame.
///
/// A drop arrives as one event *per file*, with no terminator, so a view that read them one at a time
/// could never say "these four". The runner accumulates them and lands the lot on the next frame,
/// which is the one moment where "the gesture is over" is a fact rather than a guess.
#[derive(Default)]
pub(crate) struct DragState {
    /// What the window's last drag did, as the view sees it.
    pub(crate) shown: FileDrop,
    /// Paths dropped since the last frame published.
    landing: Vec<PathBuf>,
    /// Whether `shown` changed and the engine has not heard about it yet.
    dirty: bool,
}

impl DragState {
    /// Folds one window event in, returning whether anything changed.
    pub(crate) fn absorb(&mut self, win_event: &WindowEvent) -> bool {
        match win_event {
            WindowEvent::HoveredFile(path) => self.shown.hover_over(path.clone()),
            WindowEvent::HoveredFileCancelled => self.shown.leave(),
            WindowEvent::DroppedFile(path) => {
                self.landing.push(path.clone());
                self.shown.leave();
            }
            _ => return false,
        }
        self.dirty = true;
        true
    }

    /// The value to hand the engine, if this frame has one — and the state that says it was handed.
    ///
    /// Called once per frame, before the frame runs, so a view handles a drop in the frame it lands.
    /// Publishing only on a change keeps a quiet window from writing a signal every frame, and
    /// landing the accumulated paths here is what makes "these four files" one gesture.
    pub(crate) fn take_change(&mut self) -> Option<FileDrop> {
        if !self.dirty {
            return None;
        }
        self.dirty = false;
        if !self.landing.is_empty() {
            self.shown.land(std::mem::take(&mut self.landing));
        }
        Some(self.shown.clone())
    }

    /// Publishes this frame's change to the engine, if there is one.
    pub(crate) fn publish(&mut self, engine: &Engine) {
        if let Some(state) = self.take_change() {
            engine.publish_file_drop(state);
        }
    }
}


/// The loop state a window event touches, bundled so the handler stays a small signature.
pub(crate) struct LoopInputs<'a> {
    pointer: &'a mut PointerBridge,
    engine: &'a mut Engine,
    window: &'a Window,
    clipboard: &'a mut OsClipboardSync,
    extensions: &'a mut Vec<Box<dyn AppExtension>>,
}

impl<'a> LoopInputs<'a> {
    pub(crate) fn new(
        pointer: &'a mut PointerBridge,
        engine: &'a mut Engine,
        window: &'a Window,
        clipboard: &'a mut OsClipboardSync,
        extensions: &'a mut Vec<Box<dyn AppExtension>>,
    ) -> Self {
        Self {
            pointer,
            engine,
            window,
            clipboard,
            extensions,
        }
    }
}

/// Delivers one window event to the input bridge, the clipboard chords, and the extensions.
///
/// The clipboard chords belong to typed text while a caret is focused: only the runner can read the
/// OS and only the engine knows whether a run edits. Copy is the engine's own path (`Ctrl+C`); paste
/// and cut are the half that needs the platform. Returns whether anything asked for a redraw.
pub(crate) fn handle_window_input(
    inputs: &mut LoopInputs<'_>,
    drag: &mut DragState,
    win_event: &WindowEvent,
) -> bool {
    let mut redraw = false;
    // A drag is folded in first: it is the only event whose whole gesture spans several of them, so
    // it is also the only one whose state a later event can invalidate.
    if drag.absorb(win_event) {
        redraw = true;
    }
    if let WindowEvent::KeyboardInput { event, .. } = win_event {
        match inputs.pointer.clipboard_edit(event) {
            Some(ClipboardEdit::Paste) => redraw = paste(inputs),
            Some(ClipboardEdit::Cut) => {
                // Copy first: a cut that lost the text it removed is data loss. A cut is always a
                // text edit, so it stays behind the same gate paste used to be behind.
                if inputs.engine.wants_text_input() && inputs.engine.copy_selection() {
                    inputs.engine.queue_paste(Some(String::new()));
                    redraw = true;
                }
            }
            None => {}
        }
    }
    // Input is forwarded before the extension hook so a demo's own handler and the engine's hit
    // testing see events in the order they happened.
    let scale = inputs.window.scale_factor();
    if inputs.pointer.dispatch(win_event, inputs.engine, scale) {
        redraw = true;
    }
    if inputs.extensions.iter_mut().any(|ext| ext.on_event(win_event)) {
        redraw = true;
    }
    redraw
}

/// Pastes whatever the platform is offering into whatever can take it.
///
/// Text needs a caret to land in, so it is queued only while a run edits — the same gate as before.
/// A picture has nowhere to land inside a run, so it goes to the clipboard itself, where
/// `use_clipboard().read()` hands it to the app. That is the whole reason a paste is no longer
/// behind the text-input gate: pasting a screenshot into a canvas has no caret to require, and
/// neither does a pasted file list.
fn paste(inputs: &mut LoopInputs<'_>) -> bool {
    match inputs.clipboard.read() {
        Some(ClipboardPayload::Image(image)) => {
            inputs.engine.set_clipboard(image);
            true
        }
        Some(payload @ ClipboardPayload::Files(_)) => {
            inputs.engine.set_clipboard(payload);
            true
        }
        // Rich text goes both ways, for the same reason a file list does: an app with a document
        // area wants the markup, and the run that *does* have a caret wants the words — so the
        // payload is published and the plain rendering is queued into the edit when one is live.
        Some(payload @ ClipboardPayload::Html { .. }) => {
            let plain = payload.text().unwrap_or_default().to_string();
            inputs.engine.set_clipboard(payload);
            if inputs.engine.wants_text_input() && !plain.is_empty() {
                inputs.engine.queue_paste(Some(plain));
            }
            true
        }
        Some(ClipboardPayload::Text(text)) => {
            if !inputs.engine.wants_text_input() {
                return false;
            }
            inputs.engine.queue_paste(Some(text));
            true
        }
        // The compositor refused or had nothing: fall back to this app's own clipboard, which is
        // what a headless run pastes anyway.
        None => {
            if !inputs.engine.wants_text_input() {
                return false;
            }
            inputs.engine.queue_paste(None);
            true
        }
    }
}

#[cfg(test)]
mod drag_tests {
    use super::DragState;
    use std::path::PathBuf;
    use winit::event::WindowEvent;

    #[test]
    fn a_hover_is_reported_and_a_drop_ends_it() {
        let mut drag = DragState::default();
        assert!(drag.absorb(&WindowEvent::HoveredFile(PathBuf::from("/tmp/a.png"))));
        let hover = drag.take_change().expect("a hover is a change");
        assert!(hover.is_hovering());
        assert!(hover.dropped().is_empty());

        drag.absorb(&WindowEvent::DroppedFile(PathBuf::from("/tmp/a.png")));
        let landed = drag.take_change().expect("a drop is a change");
        assert!(!landed.is_hovering(), "the drag is over when the file lands");
        assert_eq!(landed.dropped(), [PathBuf::from("/tmp/a.png")]);
    }

    #[test]
    fn several_drop_events_land_as_one_list() {
        // winit reports a multi-file drop as one event per path with no terminator; the frame is
        // where the gesture is known to be over, so that is where they are folded.
        let mut drag = DragState::default();
        drag.absorb(&WindowEvent::DroppedFile(PathBuf::from("/tmp/a.png")));
        drag.absorb(&WindowEvent::DroppedFile(PathBuf::from("/tmp/b.png")));
        let landed = drag.take_change().expect("two drops are one change");
        assert_eq!(landed.dropped().len(), 2);
    }

    #[test]
    fn a_quiet_window_publishes_nothing() {
        let mut drag = DragState::default();
        assert!(drag.take_change().is_none());
        drag.absorb(&WindowEvent::HoveredFile(PathBuf::from("/tmp/a.png")));
        assert!(drag.take_change().is_some());
        assert!(
            drag.take_change().is_none(),
            "one change is one write, not one per frame"
        );
    }

    #[test]
    fn an_unrelated_event_changes_nothing() {
        let mut drag = DragState::default();
        assert!(!drag.absorb(&WindowEvent::Focused(true)));
        assert!(drag.take_change().is_none());
    }
}
