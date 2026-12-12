// Single responsibility: Delivering one window event to the input bridge, the clipboard chords, and the extensions.

use super::clipboard::{ClipboardEdit, OsClipboardSync};
use super::imports::*;
use crate::input::ClipboardPayload;
use super::pointer::PointerBridge;
use winit::event::WindowEvent;
use winit::window::Window;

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
pub(crate) fn handle_window_input(inputs: &mut LoopInputs<'_>, win_event: &WindowEvent) -> bool {
    let mut redraw = false;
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
/// behind the text-input gate: pasting a screenshot into a canvas has no caret to require.
fn paste(inputs: &mut LoopInputs<'_>) -> bool {
    match inputs.clipboard.read() {
        Some(ClipboardPayload::Image(image)) => {
            inputs.engine.set_clipboard(image);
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

