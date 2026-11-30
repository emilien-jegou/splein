// Single responsibility: Delivering one window event to the input bridge, the clipboard chords, and the extensions.

use super::clipboard::{ClipboardEdit, OsClipboardSync};
use super::imports::*;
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
    if inputs.engine.wants_text_input() {
        if let WindowEvent::KeyboardInput { event, .. } = win_event {
            match inputs.pointer.clipboard_edit(event) {
                Some(ClipboardEdit::Paste) => {
                    let text = inputs.clipboard.read();
                    inputs.engine.queue_paste(text);
                    redraw = true;
                }
                Some(ClipboardEdit::Cut) => {
                    // Copy first: a cut that lost the text it removed is data loss.
                    if inputs.engine.copy_selection() {
                        inputs.engine.queue_paste(Some(String::new()));
                        redraw = true;
                    }
                }
                None => {}
            }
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

