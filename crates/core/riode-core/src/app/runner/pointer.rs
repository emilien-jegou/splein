// Single responsibility: Translating platform window events into engine pointer events.

use winit::event::Modifiers;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::ModifiersKeyState;
use winit::keyboard::{Key, NamedKey};

use crate::foundation::narrow;
use crate::foundation::Point;
use crate::input::{
    Composition, GesturePhase, KeyCode, KeyEvent, Mods, PointerButton, PointerEvent, PointerPhase,
    WheelInfo,
};
use super::clipboard::{clipboard_chord, ClipboardEdit};
use crate::runtime::Engine;

/// Bridges a platform's window events to the engine's pointer vocabulary.
///
/// This exists because the two sides disagree about shape, and nothing else reconciles them.
/// Winit reports a stream of `CursorMoved` and `MouseInput` occurrences with no notion of a
/// gesture, and a `MouseInput` carries no position at all; the engine wants press, release and
/// drag phases in logical window coordinates and does its own capture, click-burst and
/// velocity tracking. Without a bridge the engine's interaction core is complete and
/// unreachable, which is exactly what happened: every demo drove its engine from tests and
/// nothing ever fed it a real pointer.
///
/// Drag classification is deliberately left to the engine, which knows whether the pointer
/// has travelled past the drag threshold. Re-deriving "is this a drag" here would duplicate
/// that threshold and let the two disagree.
pub struct PointerBridge {
    /// Last position the platform reported, in the engine's coordinate space.
    position: Option<Point>,
    /// Whether any button is currently down.
    held: bool,
    modifiers: Modifiers,
}

impl Default for PointerBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl PointerBridge {
    pub fn new() -> Self {
        Self {
            position: None,
            held: false,
            modifiers: Modifiers::default(),
        }
    }

    /// Whether a button is currently down.
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// Delivers one window event to the engine, returning whether anything was dispatched.
    ///
    /// Anything that changes what the user sees returns true so the caller can request a
    /// redraw; a hover with no view under it deliberately does not, because an idle app
    /// should not repaint just because the pointer moved across empty page background.
    pub fn dispatch(
        &mut self,
        event: &WindowEvent,
        engine: &mut Engine,
        scale_factor: f64,
    ) -> bool {
        let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.on_cursor_moved(*position, scale, engine)
            }
            WindowEvent::MouseInput { state, button, .. } => {
                self.on_mouse_input(*state, *button, engine)
            }
            WindowEvent::ModifiersChanged(state) => {
                self.modifiers = *state;
                false
            }
            WindowEvent::MouseWheel { delta, phase, .. } => {
                self.on_wheel(*delta, *phase, engine)
            }
            WindowEvent::KeyboardInput { event, .. } => self.on_keyboard(event, engine),
            WindowEvent::Ime(ime) => self.on_ime(ime, engine),
            WindowEvent::CursorLeft { .. } => self.on_cursor_left(engine),
            WindowEvent::Focused(false) => self.on_focus_lost(engine),
            _ => false,
        }
    }

    /// The clipboard edit a key event spells, if any.
    ///
    /// Separate from [`PointerBridge::dispatch`] because the clipboard is not the engine's to read:
    /// only the runner can reach the OS, and only the engine knows whether a caret is focused. The
    /// runner asks this, decides, and queues the result; the key itself still reaches the engine as
    /// an ordinary event, where a command-modified character is not text and so edits nothing.
    pub fn clipboard_edit(&self, event: &winit::event::KeyEvent) -> Option<ClipboardEdit> {
        if event.state != ElementState::Pressed || event.repeat {
            return None;
        }
        let (_, _, ctrl, meta) = self.modifier_flags();
        clipboard_chord(&event.logical_key, ctrl || meta)
    }

    fn modifier_flags(&self) -> (bool, bool, bool, bool) {
        let m = self.modifiers;
        (
            down(m.lshift_state()) || down(m.rshift_state()),
            down(m.lalt_state()) || down(m.ralt_state()),
            down(m.lcontrol_state()) || down(m.rcontrol_state()),
            down(m.lsuper_state()) || down(m.rsuper_state()),
        )
    }

    fn on_cursor_moved(
        &mut self,
        position: winit::dpi::PhysicalPosition<f64>,
        scale: f64,
        engine: &mut Engine,
    ) -> bool {
        let p = to_logical(position, scale);
        self.position = Some(p);
        engine.queue_pointer_move(p.x, p.y);
        true
    }

    fn on_mouse_input(
        &mut self,
        state: ElementState,
        button: MouseButton,
        engine: &mut Engine,
    ) -> bool {
        if button != MouseButton::Left {
            return false;
        }
        let Some(p) = self.position else {
            return false;
        };
        let phase = match state {
            ElementState::Pressed => {
                self.held = true;
                PointerPhase::Down
            }
            ElementState::Released => {
                self.held = false;
                PointerPhase::Up
            }
        };
        let (shift, alt, ctrl, meta) = self.modifier_flags();
        engine.queue_pointer_event(PointerEvent {
            position: p,
            button: PointerButton::Primary,
            phase,
            id: crate::input::PointerId::PRIMARY,
            click_count: 0,
            shift,
            alt,
            ctrl,
            meta,
            // winit reports no device kind for a cursor or a button, so the two axes a pen adds stay
            // empty: the platform layer is where they come from.
            kind: crate::input::PointerKind::Mouse,
            force: None,
        });
        true
    }

    fn on_wheel(
        &mut self,
        delta: MouseScrollDelta,
        phase: winit::event::TouchPhase,
        engine: &mut Engine,
    ) -> bool {
        let Some(p) = self.position else {
            return false;
        };
        let (dx, dy) = wheel_delta(delta);
        let phase = scroll_phase(phase);
        // A zero-delta event is normally noise, but an ended gesture carries no delta and is the only
        // word the viewport gets that the fingers have lifted. Dropping it here is what made a
        // touchpad streak indistinguishable from a wheel notch.
        if dx == 0.0 && dy == 0.0 && !phase.is_end() {
            return false;
        }
        let (shift, alt, ctrl, meta) = self.modifier_flags();
        engine.queue_wheel_event(WheelInfo {
            position: p,
            delta_x: dx,
            delta_y: dy,
            phase,
            shift,
            alt,
            ctrl,
            meta,
        });
        true
    }

    fn on_keyboard(&mut self, event: &winit::event::KeyEvent, engine: &mut Engine) -> bool {
        let Some(code) = map_logical_key(&event.logical_key) else {
            return false;
        };
        // No focus gate: a key with no focus owner rises from the root, so an
        // application-level shortcut layer sees it without a prior pointer press.
        let (shift, alt, ctrl, meta) = self.modifier_flags();
        // Both ends are forwarded, and the end is the only thing that differs: a release used to stop
        // here, which made "the key is still held" unwritable — a hold-to-peek overlay closed on the
        // repeat of the next key instead of on the lift.
        let key = KeyEvent::from_mods(code, Mods { ctrl, alt, shift, meta })
            .repeating(event.repeat);
        engine.queue_key_event(match event.state {
            ElementState::Pressed => key,
            ElementState::Released => key.released(),
        });
        true
    }

    /// Text an input method produced.
    ///
    /// The mapping is the whole policy: winit reports a preedit as `(text, cursor)` where the
    /// cursor offset is the platform's own cursor inside the preedit, which the inline composition
    /// model does not need — the composing text ends at the caret either way. An *empty* preedit is
    /// how winit says the composition ended without a commit, so it maps to `Cancel` rather than to
    /// an update with no text: one deletes the composing range, the other would delete the
    /// selection.
    fn on_ime(&mut self, ime: &winit::event::Ime, engine: &mut Engine) -> bool {
        let composition = match ime {
            winit::event::Ime::Preedit(text, _) if text.is_empty() => Composition::Cancel,
            winit::event::Ime::Preedit(text, _) => Composition::Update(text.clone()),
            winit::event::Ime::Commit(text) => Composition::Commit(text.clone()),
            _ => return false,
        };
        engine.queue_composition(composition);
        true
    }

    fn on_cursor_left(&mut self, engine: &mut Engine) -> bool {
        self.position = None;
        if self.held {
            self.held = false;
            engine.cancel_pointer_gesture();
            return true;
        }
        engine.queue_pointer_move(-10.0, -10.0);
        true
    }

    fn on_focus_lost(&mut self, engine: &mut Engine) -> bool {
        let was_held = self.held;
        self.held = false;
        self.position = None;
        if was_held {
            engine.cancel_pointer_gesture();
            return true;
        }
        engine.queue_pointer_move(-10.0, -10.0);
        true
    }
}

/// Whether one modifier key is held.
///
/// Both the left and right key are checked separately because a handler asking about "shift"
/// means shift, not left-shift, and treating the right key as a different modifier is the
/// kind of platform detail that silently breaks shortcuts.
fn down(state: ModifiersKeyState) -> bool {
    state == ModifiersKeyState::Pressed
}

/// Maps a platform logical key to the engine's selection vocabulary.
///
/// Pure so tests can cover it without constructing a full window event
/// (winit's `KeyEvent` carries crate-private platform data).
pub fn map_logical_key(key: &Key) -> Option<KeyCode> {
    match key {
        Key::Named(named) => match named {
            NamedKey::ArrowLeft => Some(KeyCode::Left),
            NamedKey::ArrowRight => Some(KeyCode::Right),
            NamedKey::ArrowUp => Some(KeyCode::Up),
            NamedKey::ArrowDown => Some(KeyCode::Down),
            NamedKey::Home => Some(KeyCode::Home),
            NamedKey::End => Some(KeyCode::End),
            NamedKey::PageUp => Some(KeyCode::PageUp),
            NamedKey::PageDown => Some(KeyCode::PageDown),
            NamedKey::Escape => Some(KeyCode::Escape),
            NamedKey::Enter => Some(KeyCode::Enter),
            NamedKey::Backspace => Some(KeyCode::Backspace),
            NamedKey::Delete => Some(KeyCode::Delete),
            NamedKey::Tab => Some(KeyCode::Tab),
            NamedKey::Space => Some(KeyCode::Char(' ')),
            _ => None,
        },
        // One scalar is the ordinary press, and the shape a keymap compares chords against. Only a
        // composition that produces several scalars is `Text`.
        Key::Character(chars) => match (chars.chars().next(), chars.chars().nth(1)) {
            (Some(c), None) => Some(KeyCode::Char(c)),
            (None, _) => None,
            _ => Some(KeyCode::Text(chars.to_string())),
        },
        _ => None,
    }
}

/// Converts a physical position into the engine's window coordinate space.
///
/// The engine lays out in logical pixels (`physical / dpr`); winit reports
/// pointer positions in physical pixels, so they are divided here to match.
fn to_logical(position: winit::dpi::PhysicalPosition<f64>, scale: f64) -> Point {
    Point::new(narrow::factor(position.x / scale), narrow::factor(position.y / scale))
}

/// One wheel event's delta, in the engine's logical px.
///
/// The two winit deltas arrive in different units and only one of them needs converting:
///
/// - `PixelDelta` is already *logical*. winit documents it as a count to be multiplied by the
///   window's scale factor to reach physical pixels, and the engine lays out in logical ones, so it
///   passes through untouched. Dividing it by the factor — which is what this did — made a trackpad
///   on a 2× display scroll at half speed and every other reading of the same gesture look wrong.
/// - `LineDelta` is lines. A macOS wheel notch is three lines, and three lines of a 16 px line is
///   48 px, which is the number the platform itself scrolls.
fn wheel_delta(delta: MouseScrollDelta) -> (f32, f32) {
    match delta {
        MouseScrollDelta::LineDelta(x, y) => (x * LINES_TO_PX, y * LINES_TO_PX),
        MouseScrollDelta::PixelDelta(pos) => (narrow::factor(pos.x), narrow::factor(pos.y)),
    }
}

/// Logical px a line delta is worth: three of a 16 px line, which is one macOS wheel notch.
const LINES_TO_PX: f32 = 48.0;

/// The platform's touch phase, in engine words.
///
/// Kept here rather than on [`GesturePhase`] so the input vocabulary stays backend-neutral: this file is
/// the only place that is allowed to know winit exists.
fn scroll_phase(phase: winit::event::TouchPhase) -> GesturePhase {
    match phase {
        winit::event::TouchPhase::Started => GesturePhase::Started,
        winit::event::TouchPhase::Moved => GesturePhase::Moved,
        winit::event::TouchPhase::Ended => GesturePhase::Ended,
        winit::event::TouchPhase::Cancelled => GesturePhase::Cancelled,
    }
}

#[cfg(test)]
#[path = "wheel_delta_tests.rs"]
mod wheel_delta_tests;
