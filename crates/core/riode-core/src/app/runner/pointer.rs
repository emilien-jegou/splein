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
use super::wheel_accel::WheelAccel;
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
    /// Apple's wheel curve, held across events: it reads the rate of the roll, which no single
    /// event carries.
    wheel: WheelAccel,
    /// When the previous notched (line) wheel event arrived, for that rate.
    last_notch: Option<std::time::Instant>,
    /// When the previous *precise* delta arrived, for the gesture's speed.
    last_precise: Option<std::time::Instant>,
    /// The running speed of a precise gesture, in the platform's delta sign and px/s. This is what a
    /// lift coasts from.
    precise_speed: (f32, f32),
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
            wheel: WheelAccel::new(),
            last_notch: None,
            last_precise: None,
            precise_speed: (0.0, 0.0),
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
                self.on_wheel(*delta, *phase, scale, engine)
            }
            WindowEvent::KeyboardInput { event, .. } => self.on_keyboard(event, engine),
            WindowEvent::Ime(ime) => self.on_ime(ime, engine),
            WindowEvent::CursorLeft { .. } => self.on_cursor_left(engine),
            WindowEvent::Focused(focused) => self.on_focus(*focused, engine),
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
        scale: f64,
        engine: &mut Engine,
    ) -> bool {
        let Some(p) = self.position else {
            return false;
        };
        // A notched wheel is the only input whose *rate* has to be read, and the clock is the one
        // thing this file has that a conversion function cannot: one reading per event, so the
        // conversion below stays a pure function of the event, the display and the gap.
        let now = std::time::Instant::now();
        let gap_of = |last: &mut Option<std::time::Instant>| {
            last.replace(now)
                .map(|previous| now.duration_since(previous).as_secs_f32())
        };
        let (gap, precise) = match delta {
            MouseScrollDelta::LineDelta(..) => (gap_of(&mut self.last_notch), false),
            MouseScrollDelta::PixelDelta(..) => (gap_of(&mut self.last_precise), true),
        };
        // The one place that knows which device scrolled, and the one fact a bar's style turns on:
        // a wheel reports lines, a touch surface reports the finger's own distance. X11 collapses
        // both into a line delta, so it stays `Unknown` there — an overlay, never a permanent bar.
        crate::foundation::set_last_scroll_delta(if precise {
            crate::foundation::ScrollDelta::Precise
        } else {
            crate::foundation::ScrollDelta::Notched
        });
        let (dx, dy) = self.wheel_px(delta, scale, gap);
        let phase = scroll_phase(phase);
        let release = self.lift(precise, phase);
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
            precise,
            release,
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

    /// The window gained or lost activation.
    ///
    /// Two things happen, and they are different audiences: the pointer's held state is the runner's own
    /// (a drag that began before the alt-tab must not be delivered as a click in the new window), and
    /// the focus change is published to the tree, because a policy cannot refetch on a fact nobody
    /// recorded.
    fn on_focus(&mut self, focused: bool, engine: &mut Engine) -> bool {
        engine.publish_focus(focused);
        if focused {
            // Coming back is not the runner's to act on: there is no gesture to cancel, and inventing a
            // pointer move would show a hover the pointer may not be over.
            return true;
        }
        self.on_focus_lost(engine)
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

/// Longest gap a speed is measured over, in seconds. A gesture that pauses is not a slow gesture,
/// and dividing a delta by a long gap would report a speed it never had.
const SPEED_GAP: f32 = 0.08;
/// τ = 50 ms for the running speed: two or three events of a flick are enough to read it.
const SPEED_LAMBDA: f32 = 20.0;
/// Ceiling on a measured speed, in px/s. Past this the number is a driver artefact, and a coast
/// invented from it would be a scroll nobody asked for.
const SPEED_CAP: f32 = 8_000.0;
/// Speed below which a precise delta is passed through untouched, in px/s. There the hand is tracking
/// the content and the content sits under it — the whole point of a precise delta.
const GAIN_FLOOR: f32 = 700.0;
/// Speed at which a precise delta carries the full gain, in px/s. Past it the hand is throwing the
/// content rather than tracking it.
const GAIN_CEIL: f32 = 2_400.0;
/// Full gain on a precise delta, and deliberately small: a fast flick is already fast, the coast is
/// what carries it, and anything larger makes the slow half of the ramp feel like slip.
const GAIN_MAX: f32 = 1.35;

/// Gain on a precise delta at a measured speed, in `[1, GAIN_MAX]`.
///
/// Exactly 1 up to [`GAIN_FLOOR`], so a slow scroll is bit-for-bit what the finger did. Between the
/// two speeds it is a smoothstep rather than a straight line: value *and* slope are continuous at
/// both ends, so there is no kink to feel as the hand crosses either. Linear would put a step in the
/// rate of travel — a small one, and the kind a hand notices on a trackpad.
fn precise_gain(speed: f32) -> f32 {
    let t = ((speed.abs() - GAIN_FLOOR) / (GAIN_CEIL - GAIN_FLOOR)).clamp(0.0, 1.0);
    1.0 + (GAIN_MAX - 1.0) * t * t * (3.0 - 2.0 * t)
}

impl PointerBridge {
    /// What a lifted precise gesture coasts at, in the sign of `delta_*`, measured over the events
    /// it already delivered.
    ///
    /// `None` for a wheel — a wheel has no lift, which is why a notched roll ends on silence
    /// (`ScrollMotion::WHEEL_QUIET`) — and for a finger that stopped before letting go.
    fn lift(&mut self, precise: bool, phase: GesturePhase) -> Option<Point> {
        if !precise || !phase.is_end() {
            return None;
        }
        let (x, y) = std::mem::replace(&mut self.precise_speed, (0.0, 0.0));
        self.last_precise = None;
        let moving = x.hypot(y) > 0.0;
        // The coast leaves at the speed the *deltas* carried, which is the measured speed after the
        // gain — the content never moved at the raw one.
        let gain = precise_gain(x.hypot(y));
        moving.then(|| Point::new(x * gain, y * gain))
    }

    /// One wheel event's delta, in the engine's logical px.
    ///
    /// The two winit deltas arrive in different units and each needs one conversion:
    ///
    /// - `PixelDelta` is *physical* pixels — the type is `PhysicalPosition`, and both backends build
    ///   it that way: macOS converts AppKit's points with `to_physical(scale)` and Wayland converts
    ///   the pointer's logical `axis` value the same way. The engine lays out in logical px (every
    ///   cursor position is divided by the factor here too), so this divides. Leaving it out is what
    ///   made a precise trackpad gesture move content `scale`× the distance of the finger — invisible
    ///   at 1×, which is why it survived.
    /// - `LineDelta` is notched lines, and notching is the one input no platform accelerates for us
    ///   on Linux. A notch is three lines of a 16 px line — 48 px — times the gain of the roll's own
    ///   rate ([`WheelAccel`]), which is macOS's curve. A precise delta is never gained: it already
    ///   *is* the gesture, at the finger's own distance.
    ///
    /// Keeps the running speed of a precise gesture, which is what a lift coasts from.
    ///
    /// An exponential average of the per-event speed, so one jittery sample cannot become the coast
    /// a whole gesture ends on. Only gaps short enough to be motion contribute: a pause is not a
    /// slow gesture, and dividing by it would report a speed that never happened.
    fn track_speed(&mut self, dx: f32, dy: f32, gap: Option<f32>) {
        let Some(gap) = gap.filter(|gap| *gap > 0.0 && *gap <= SPEED_GAP) else {
            return;
        };
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        let blend = 1.0 - (-SPEED_LAMBDA * gap).exp();
        for (speed, delta) in [(&mut self.precise_speed.0, dx), (&mut self.precise_speed.1, dy)] {
            let instantaneous = delta / gap;
            *speed += (instantaneous - *speed) * blend;
            *speed = speed.clamp(-SPEED_CAP, SPEED_CAP);
        }
    }

    fn wheel_px(&mut self, delta: MouseScrollDelta, scale: f64, gap: Option<f32>) -> (f32, f32) {
        match delta {
            MouseScrollDelta::LineDelta(x, y) => {
                let gain = self.wheel.gain(gap);
                (x * LINES_TO_PX * gain, y * LINES_TO_PX * gain)
            }
            MouseScrollDelta::PixelDelta(pos) => {
                // A trackpad is not a wheel: forget the roll, so a flick of the wheel a minute ago
                // cannot amplify the first notch after it.
                self.wheel.reset();
                self.last_notch = None;
                let (dx, dy) = (narrow::factor(pos.x / scale), narrow::factor(pos.y / scale));
                self.track_speed(dx, dy, gap);
                let gain = precise_gain(self.precise_speed.0.hypot(self.precise_speed.1));
                (dx * gain, dy * gain)
            }
        }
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
