// Single responsibility: Translating platform window events into engine pointer events.

use winit::event::Modifiers;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::ModifiersKeyState;
use winit::keyboard::{Key, NamedKey};

use crate::foundation::Point;
use crate::input::{KeyCode, KeyEvent, PointerButton, PointerEvent, PointerPhase, WheelInfo};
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
            WindowEvent::MouseWheel { delta, .. } => self.on_wheel(*delta, scale, engine),
            WindowEvent::KeyboardInput { event, .. } => self.on_keyboard(event, engine),
            WindowEvent::CursorLeft { .. } => self.on_cursor_left(engine),
            WindowEvent::Focused(false) => self.on_focus_lost(engine),
            _ => false,
        }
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
            click_count: 0,
            shift,
            alt,
            ctrl,
            meta,
        });
        true
    }

    fn on_wheel(&mut self, delta: MouseScrollDelta, scale: f64, engine: &mut Engine) -> bool {
        let Some(p) = self.position else {
            return false;
        };
        let (dx, dy) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (x * 48.0, y * 48.0),
            MouseScrollDelta::PixelDelta(pos) => ((pos.x / scale) as f32, (pos.y / scale) as f32),
        };
        if dx == 0.0 && dy == 0.0 {
            return false;
        }
        let (shift, alt, ctrl, meta) = self.modifier_flags();
        engine.queue_wheel_event(WheelInfo {
            position: p,
            delta_x: dx,
            delta_y: dy,
            shift,
            alt,
            ctrl,
            meta,
        });
        true
    }

    fn on_keyboard(&mut self, event: &winit::event::KeyEvent, engine: &mut Engine) -> bool {
        if event.state != ElementState::Pressed {
            return false;
        }
        let Some(code) = map_logical_key(&event.logical_key) else {
            return false;
        };
        if !engine.has_keyboard_target() {
            return false;
        }
        let (shift, alt, ctrl, meta) = self.modifier_flags();
        engine.queue_key_event(KeyEvent {
            code,
            shift,
            alt,
            ctrl,
            meta,
            repeat: event.repeat,
        });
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
        Key::Character(chars) if !chars.is_empty() => Some(KeyCode::Text(chars.to_string())),
        _ => None,
    }
}

/// Converts a physical position into the engine's window coordinate space.
///
/// The engine lays out in logical pixels (`physical / dpr`); winit reports
/// pointer positions in physical pixels, so they are divided here to match.
fn to_logical(position: winit::dpi::PhysicalPosition<f64>, scale: f64) -> Point {
    Point::new((position.x / scale) as f32, (position.y / scale) as f32)
}
