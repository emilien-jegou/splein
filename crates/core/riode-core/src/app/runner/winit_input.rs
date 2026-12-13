// Responsibility: winit's window events, said in riode's input vocabulary — the only file that knows both.

use super::imports::{narrow, Button, Composition, GesturePhase, InputEvent, KeyCode, Mods, Point, WheelDelta};
use std::path::PathBuf;
use winit::event::{ElementState, Ime, Modifiers, MouseButton, MouseScrollDelta, WindowEvent};
use winit::keyboard::{Key, NamedKey};

/// The modifier state winit reports when it changes, kept because keys do not carry it.
///
/// One per host loop, not per event: `ModifiersChanged` says what is held *now*, and the next press
/// is described without repeating it.
#[derive(Default)]
pub(crate) struct WinitInput {
    mods: Mods,
}

impl WinitInput {
    /// winit's event in riode's words, or `None` for something the loop has no opinion about.
    pub(crate) fn translate(&mut self, event: &WindowEvent) -> Option<InputEvent> {
        Some(match event {
            WindowEvent::CursorMoved { position, .. } => InputEvent::PointerMoved(Point::new(
                narrow::factor(position.x),
                narrow::factor(position.y),
            )),
            WindowEvent::MouseInput { state, button, .. } => InputEvent::PointerButton {
                button: button_of(*button)?,
                down: *state == ElementState::Pressed,
            },
            WindowEvent::CursorLeft { .. } => InputEvent::PointerLeft,
            WindowEvent::MouseWheel { delta, phase, .. } => InputEvent::Wheel {
                delta: match delta {
                    MouseScrollDelta::LineDelta(x, y) => WheelDelta::Lines(*x, *y),
                    MouseScrollDelta::PixelDelta(position) => WheelDelta::Pixels(
                        narrow::factor(position.x),
                        narrow::factor(position.y),
                    ),
                },
                phase: phase_of(*phase),
            },
            WindowEvent::ModifiersChanged(modifiers) => {
                self.mods = mods_of(modifiers);
                InputEvent::Mods(self.mods)
            }
            WindowEvent::KeyboardInput { event, .. } => InputEvent::Key {
                code: key_code(&event.logical_key)?,
                down: event.state == ElementState::Pressed,
                repeat: event.repeat,
            },
            WindowEvent::Ime(ime) => InputEvent::Composition(composition_of(ime)?),
            WindowEvent::Focused(focused) => InputEvent::Focus(*focused),
            WindowEvent::HoveredFile(path) => InputEvent::FileHover(Some(path.clone())),
            WindowEvent::HoveredFileCancelled => InputEvent::FileHover(None),
            WindowEvent::DroppedFile(path) => InputEvent::FileDrop(PathBuf::from(path)),
            WindowEvent::Resized(size) => InputEvent::Resized {
                width: size.width,
                height: size.height,
            },
            WindowEvent::ScaleFactorChanged { .. } => InputEvent::Rescale,
            WindowEvent::RedrawRequested => InputEvent::Redraw,
            WindowEvent::CloseRequested => InputEvent::Close,
            _ => return None,
        })
    }
}

/// The four modifier groups, from a platform state object that keeps left and right apart.
///
/// A handler asking about "shift" means shift, not left-shift: treating the right key as a
/// different modifier is the kind of detail that silently breaks shortcuts.
fn mods_of(modifiers: &Modifiers) -> Mods {
    let state = modifiers.state();
    Mods {
        ctrl: state.control_key(),
        alt: state.alt_key(),
        shift: state.shift_key(),
        meta: state.super_key(),
    }
}

/// The three buttons the engine names, from the six a platform may report.
fn button_of(button: MouseButton) -> Option<Button> {
    match button {
        MouseButton::Left => Some(Button::Primary),
        MouseButton::Right => Some(Button::Secondary),
        MouseButton::Middle => Some(Button::Middle),
        _ => None,
    }
}

/// The platform's touch phase, in engine words.
fn phase_of(phase: winit::event::TouchPhase) -> GesturePhase {
    match phase {
        winit::event::TouchPhase::Started => GesturePhase::Started,
        winit::event::TouchPhase::Moved => GesturePhase::Moved,
        winit::event::TouchPhase::Ended => GesturePhase::Ended,
        winit::event::TouchPhase::Cancelled => GesturePhase::Cancelled,
    }
}

/// An input method report, in the three states the engine composes with.
///
/// An *empty* preedit is how a platform says the composition ended without a commit, so it maps to
/// `Cancel` rather than to an update with no text. The cursor offset a preedit carries is the
/// platform's own cursor inside the preedit, which the inline composition model does not need: the
/// composing text ends at the caret either way.
fn composition_of(ime: &Ime) -> Option<Composition> {
    match ime {
        Ime::Preedit(text, _) if text.is_empty() => Some(Composition::Cancel),
        Ime::Preedit(text, _) => Some(Composition::Update(text.clone())),
        Ime::Commit(text) => Some(Composition::Commit(text.clone())),
        _ => None,
    }
}

/// A platform logical key, in the engine's selection vocabulary.
///
/// Pure so tests can cover it without constructing a platform event (winit's `KeyEvent` carries
/// crate-private platform data).
pub(crate) fn key_code(key: &Key) -> Option<KeyCode> {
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
            NamedKey::Insert => Some(KeyCode::Insert),
            NamedKey::F1 => Some(KeyCode::Function(1)),
            NamedKey::F2 => Some(KeyCode::Function(2)),
            NamedKey::F3 => Some(KeyCode::Function(3)),
            NamedKey::F4 => Some(KeyCode::Function(4)),
            NamedKey::F5 => Some(KeyCode::Function(5)),
            NamedKey::F6 => Some(KeyCode::Function(6)),
            NamedKey::F7 => Some(KeyCode::Function(7)),
            NamedKey::F8 => Some(KeyCode::Function(8)),
            NamedKey::F9 => Some(KeyCode::Function(9)),
            NamedKey::F10 => Some(KeyCode::Function(10)),
            NamedKey::F11 => Some(KeyCode::Function(11)),
            NamedKey::F12 => Some(KeyCode::Function(12)),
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
