// Responsibility: What a host reports as input, in riode's words rather than a windowing system's.

use super::imports::*;

/// Which pointer button, in the engine's vocabulary.
///
/// Re-exported rather than redefined: the engine already names the three buttons a press can refer
/// to, and a host translating into a second spelling would be a second answer to one question.
pub type Button = PointerButton;

/// One scroll event's distance, in the two units a platform reports.
///
/// The distinction is not cosmetic: a notched wheel is *accelerated* by riode (no platform on Linux
/// does it for us), while a precise delta from a touch surface is the finger's own distance and is
/// passed through. A host that flattened both into one number would delete that.
pub enum WheelDelta {
    /// Notched lines, which riode multiplies by its own gain curve.
    Lines(f32, f32),
    /// A surface's own distance, in **physical** px.
    Pixels(f32, f32),
}

/// One thing a person did, as a host saw it.
///
/// This is the whole of what a host says about input, and it is deliberately not a windowing
/// system's vocabulary: no device ids, no scan codes, no platform types. A host that has a pointer,
/// a keyboard, an input method and a file drag can say all of it; one that has none of those can say
/// none of it and still run the app.
///
/// Two rules, because they are what a translation can get wrong:
///
/// - **Positions and pixel deltas are physical.** A host knows nothing of logical px; riode divides
///   by the surface's scale factor, which is the only place the display enters.
/// - **Modifiers are state, keys are events.** A platform reports the holder's modifier state when
///   it changes, not with each key, and riode keeps it that way: the press of `C` does not carry
///   "control is down", the `Mods` event before it does.
pub enum InputEvent {
    /// The pointer moved, in physical px.
    PointerMoved(Point),
    /// A pointer button went down or came up.
    PointerButton {
        /// Which button.
        button: Button,
        /// Whether it went down (`true`) or came up (`false`).
        down: bool,
    },
    /// The pointer left the surface. Its position is no longer known.
    PointerLeft,
    /// A scroll, in the unit the device reported.
    Wheel {
        /// How far, in lines or physical px.
        delta: WheelDelta,
        /// Where the gesture is: a wheel has no phase, so it reports a started and moved gesture.
        phase: GesturePhase,
    },
    /// The modifier keys now held.
    Mods(Mods),
    /// A key went down or came up.
    Key {
        /// Which key, in the engine's selection vocabulary.
        code: KeyCode,
        /// Whether it went down (`true`) or came up (`false`).
        down: bool,
        /// Whether the platform delivered this as an auto-repeat. Only a press can be one.
        repeat: bool,
    },
    /// An input method's composing text.
    ///
    /// The three states a platform reports in riode's terms. A host maps its own preedit/commit to
    /// [`Composition::Update`] and [`Composition::Commit`], and a preedit that *ends without a
    /// commit* to [`Composition::Cancel`] — the difference matters, because one deletes the
    /// composing range and the other replaces the selection.
    Composition(Composition),
    /// The surface gained or lost activation.
    Focus(bool),
    /// A file is being dragged over the surface, or the drag was cancelled.
    FileHover(Option<PathBuf>),
    /// A file was dropped on the surface.
    FileDrop(PathBuf),
    /// The surface is now this many physical px.
    Resized {
        /// Physical width.
        width: u32,
        /// Physical height.
        height: u32,
    },
    /// The device-pixel ratio changed without the physical size changing.
    ///
    /// A drag between two monitors of the same resolution is the only way to see it, and the
    /// logical viewport moves when it happens.
    Rescale,
    /// The platform says a frame is owed.
    Redraw,
    /// The person asked to close this window.
    Close,
}
