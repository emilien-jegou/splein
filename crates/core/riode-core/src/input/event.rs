// Single responsibility: Backend-neutral pointer event vocabulary shared by the engine and the DSL.

use crate::foundation::Point;

/// Which contact a pointer event belongs to.
///
/// `0` is the mouse, or the first finger of a touch. A second finger is a
/// *different* id, which is the one fact the engine needs to tell "the pointer
/// moved" from "two pointers now exist" — without it a pinch is
/// indistinguishable from a very fast drag.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PointerId(pub u32);

impl PointerId {
    /// The mouse, or a single finger.
    pub const PRIMARY: Self = Self(0);
}

/// Which pointer button a press refers to.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
}

/// What a pointer event reports about the button it concerns.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PointerPhase {
    /// The button went down on the target.
    Down,
    /// The button came up on the target.
    Up,
    /// The pointer moved with no button held.
    Move,
    /// The button is held and the pointer moved.
    Drag,
}

/// What is pointing at the window.
///
/// The engine has always known a position and a button, and nothing else — so a stylus hovering
/// five millimetres above the glass, reporting a position with no contact, was indistinguishable
/// from a mouse resting over the same box. A drawing app could not show a brush preview as the pen
/// approached, an eraser end read as the same pen, and a tablet that reports hover pressure had
/// nowhere to put it.
///
/// This is the *identity* half of that; the geometry was always there. It is not a `proximity`
/// event family: hover is already the right life (`on:pointer-enter` / `on:pointer-leave` fire from
/// position alone), so what a pen in proximity needs is only the kind to say what entered.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum PointerKind {
    /// A mouse or a trackpad: a position with no contact and no pressure.
    #[default]
    Mouse,
    /// A stylus, which hovers before it touches and may report `force` while hovering.
    ///
    /// Proximity is a **pen** capability, and on the current bridges a hovering pen arrives as an
    /// ordinary cursor move — the kind has to come from the platform layer (X11/Wayland tablet
    /// protocols, Windows pointer types, macOS `NSEventSubtype`), which is where the work is.
    Pen,
    /// A finger on a touch surface: it never hovers, so it never produces enter/leave.
    Touch,
}

impl PointerKind {
    /// Whether this is a stylus, the one kind whose hover carries intent.
    #[inline]
    pub fn is_pen(&self) -> bool {
        matches!(self, PointerKind::Pen)
    }
}

/// A single pointer occurrence in absolute window coordinates.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct PointerEvent {
    pub position: Point,
    pub button: PointerButton,
    pub phase: PointerPhase,
    /// The contact this sample belongs to: the mouse is [`PointerId::PRIMARY`],
    /// and each additional finger carries its own id for the length of the touch.
    pub id: PointerId,
    /// Phase counters, so a handler can distinguish a double click from two clicks.
    pub click_count: u32,
    /// Whether the platform reported modifiers at the time of the event.
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub meta: bool,
    /// What is pointing: a mouse, a stylus, a finger.
    ///
    /// Defaults to [`PointerKind::Mouse`] wherever a bridge cannot say more, so nothing that
    /// existed before this field changes behaviour — `kind` and `force` are the two axes a pen
    /// adds, and a mouse is the absence of both.
    pub kind: PointerKind,
    /// Pressure, when the platform reports it: `0.0` is light, `1.0` is full.
    ///
    /// `None` is "this device has no pressure", which is not the same as `Some(0.0)`.
    pub force: Option<f32>,
}

impl PointerEvent {
    /// Whether this event's phase is the drag one: the button is held *and* the pointer moved.
    ///
    /// Not "is a button held" — a `Down` that has not moved yet and an `Up` that has both answer
    /// `false`, and the tracker is the thing that knows whether a drag is live
    /// (`PointerTracker::is_dragging`). The name says which of the two questions this answers.
    #[inline(always)]
    pub fn is_drag_phase(&self) -> bool {
        matches!(self.phase, PointerPhase::Drag)
    }
}

/// Data handed to a drag gesture callback.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct DragInfo {
    /// Pointer position in absolute window coordinates.
    pub position: Point,
    /// Pointer displacement since the gesture began, in window pixels.
    pub delta: Point,
    /// Pointer velocity in window pixels per second, averaged over the recent history.
    pub velocity: Point,
    /// Whether the button is still held.
    pub held: bool,
}

/// Data handed to a pinch callback.
///
/// A **pinch**, a **two-finger pan** and a **twist** are the same event: they are
/// three readings of the two points a gesture was made of. `scale` and `rotation`
/// are cumulative since the gesture started (`1.0` and `0.0` at the start —
/// accumulating is what a zoom wants, and a per-event delta would make every
/// handler do it), `delta` is the centroid's movement since the previous sample,
/// and `position` is the centroid, which is where a pinch is aimed.
///
/// `scale == 1.0` with a moving `delta` is a pan; `rotation != 0.0` is a twist.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct PinchInfo {
    /// The midpoint between the contacts, in absolute window coordinates.
    pub position: Point,
    /// How far the contacts have spread since the gesture began, `1.0` at start.
    pub scale: f32,
    /// How far the line between the contacts has turned since the gesture began,
    /// in radians, folded into `(-π, π]`.
    pub rotation: f32,
    /// Centroid movement since the previous sample, in window pixels.
    pub delta: Point,
    /// Centroid velocity in window pixels per second, averaged over the recent
    /// history — what a released gesture hands to a spring, and what a swipe is
    /// decided from.
    pub velocity: Point,
    /// Where this gesture is in its life.
    pub phase: GesturePhase,
    /// How many pointers were down — `2` for a pinch, less once one has lifted.
    pub contacts: u8,
}

/// Which way a flick went.
///
/// Four, not eight: a diagonal flick is a sloppy flick, and a handler that has to
/// decide what "up-left" means will decide it differently from its neighbour.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum SwipeDirection {
    #[default]
    Left,
    Right,
    Up,
    Down,
}

/// Data handed to a swipe callback.
///
/// A swipe is a **decision**, not a sample stream: it fires once, when the
/// gesture ends fast enough to have meant something. That is the whole reason it
/// is an event — `drag-end` already carries the velocity, so every card in every
/// list was re-deriving the same threshold from it.
///
/// One finger or two, same word: `contacts` says which, so one handler can serve
/// a flick on a trackpad and a flick on a phone.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SwipeInfo {
    /// Which way the gesture was thrown.
    pub direction: SwipeDirection,
    /// How far it travelled, in window pixels.
    pub distance: f32,
    /// The velocity it was thrown with, in window pixels per second.
    pub velocity: Point,
    /// How many pointers made the gesture.
    pub contacts: u8,
}

impl SwipeInfo {
    /// The speed, in pixels per second.
    #[inline]
    pub fn speed(&self) -> f32 {
        self.velocity.x.hypot(self.velocity.y)
    }
}

/// Data handed to a click callback.
///
/// A click is a press and release on one target, and it is *one* event however it was
/// made: `click_count` says how many landed in the burst, `contacts` says how many
/// fingers made this one. Together they are every tap in the world — a double click
/// is `(2, 1)`, macOS's smart zoom is `(2, 2)`, a two-finger tap for a context menu is
/// `(1, 2)` — instead of a prop per finger count per platform.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ClickInfo {
    pub position: Point,
    /// Number of clicks in the current burst, so a handler can react to a double click.
    pub click_count: u32,
    /// Whether the platform reported Option/Alt on the press.
    ///
    /// A click's meaning is *modifiable*: the desktop convention is that one modifier inverts
    /// whatever the app's setting says rather than naming a behaviour of its own (a viewport's
    /// `track-click`, for one). `PointerEvent` already carries all four, so a click that dropped them
    /// was throwing away a fact it was handed.
    pub alt: bool,
    /// Shift on the press: an extension of the gesture, chosen by the caller's own grammar.
    pub shift: bool,
    /// Control on the press.
    pub ctrl: bool,
    /// Meta (Command/Super) on the press.
    pub meta: bool,
    /// How many fingers made this click: `1` for a mouse or a single touch, `2` for a
    /// two-finger tap, `3` for a three-finger one.
    ///
    /// The engine's, not the platform's: a platform reports contacts, and which of them
    /// made a *tap* is a recognition decision (they all landed close together, they
    /// stayed put, they lifted). Past three fingers the count stops being a name anyone
    /// uses, so it saturates.
    pub contacts: u8,
}

/// Data handed to an `on:input` callback: the run's content after the edit.
///
/// A *notification*, not a filter — the edit has already landed by the time this runs, and the key
/// never reaches the app's handlers either way (the run consumed it). The declarative refusals are
/// props (`max-chars`, `single-line`), because a refusal has to be known before the write, and this
/// callback is deliberately after it: what an author wants here is "what does the field hold now",
/// which is the same question a `use_signal` copy asks.
///
/// Owned rather than borrowed for the same reason every other payload is: a handler is `'static`,
/// so it cannot be handed a slice of the run's buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputInfo {
    /// The run's whole content, after the edit.
    pub text: String,
}

/// Data handed to a `long-press` callback.
///
/// Fired once, when a press has been held past the engine's threshold without
/// moving far enough to be a drag. It is its own event because the timer is the
/// part every hand-rolled version gets wrong: a timeout armed in `on:pointer-down`
/// survives the pointer moving away, so the row "long-presses" after the user
/// dragged it. Owning the arm *and* the disarm is what makes it a gesture.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct LongPressInfo {
    /// Where the press started, in absolute window coordinates.
    pub position: Point,
    /// How long it has been held, in seconds.
    pub duration: f32,
}

/// Data handed to a `context-menu` callback.
///
/// Fired on the **secondary press**, not the release: the menu opens where the
/// press landed, and a long press must still be able to move before it commits.
/// A press that arrives while another button is already held never reaches here —
/// the tracker drops it — so a context menu cannot open in the middle of a drag.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct ContextInfo {
    /// Where the press landed, in absolute window coordinates.
    pub position: Point,
}

/// Data handed to a `pointer-cancel` callback.
///
/// Fired when the engine gives up a gesture that the pointer never finished —
/// the window lost focus, the cursor left the surface, a compositor grabbed the
/// pointer. The state is cleared either way; this is the half that lets a view
/// learn it, so a row that follows the pointer can go home instead of staying
/// pinned where it was abandoned.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct CancelInfo {
    /// Where the pointer was when the gesture was taken away.
    pub position: Point,
}

/// Data handed to a `focus` / `blur` callback.
///
/// Focus moved. The engine has owned it for a while — a press, `request_content_focus`, and the
/// arrow keys all move it — but it only ever *styled* the change, by writing the `focused` axis bit;
/// a view that needed to react (open a picker on focus, commit on the way out) had to watch a signal
/// and keep it in step with the router. This is that announcement.
///
/// One payload for both directions, the way [`KeyEvent`](super::keyboard::KeyEvent) is one payload
/// for both ends of a press: `on:focus` and `on:blur` are two words for the two slots, and
/// `focused` is what a *typed* listener (one subscription for the type) reads to tell them apart.
///
/// A node removed from the tree while it holds focus reports nothing: its handlers went with it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct FocusInfo {
    /// `true` for the node that took focus, `false` for the one that gave it up.
    pub focused: bool,
}

/// Data handed to a hover callback.
///
/// Hover is where a pen differs most from a mouse: it reports a position with no button and no
/// contact, which is exactly the enter/leave life — so `kind` and `force` are what a view reads to
/// tell "the pen is approaching" from "the cursor is over the box".
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct HoverInfo {
    pub position: Point,
    /// What is hovering. [`PointerKind::Pen`] here is a stylus in proximity, not touching.
    pub kind: PointerKind,
    /// Hover pressure, for the tablets that report it: `None` when the device has none.
    pub force: Option<f32>,
}

/// Where a wheel or touchpad scroll gesture is in its life.
///
/// The platform knows this and the engine used to throw it away, which left a viewport unable to tell
/// a fresh two-finger streak from the tail of the last one — every notch was just "some intent". The
/// four phases are the platform's own: `Started` on the first delta of a streak, `Moved` for the rest,
/// `Ended` when the fingers lift, `Cancelled` when the gesture is taken away.
///
/// Momentum is *not* a phase here. A platform that keeps sending deltas after the release reports them
/// as `Moved`, so the engine still leaves the gliding to its own settle; what `Ended` buys is the
/// knowledge that no more intent is coming.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum GesturePhase {
    /// The first delta of a streak.
    Started,
    /// A continuing streak: the ordinary case, and the default for a plain wheel notch.
    #[default]
    Moved,
    /// The fingers lifted: no more deltas belong to this gesture.
    Ended,
    /// The gesture was taken away: treat it as ended, without the release's intent.
    Cancelled,
}

impl GesturePhase {
    /// Whether this phase closes a gesture.
    pub fn is_end(self) -> bool {
        matches!(self, Self::Ended | Self::Cancelled)
    }
}

/// Data handed to a wheel callback.
///
/// Deltas are in engine (window) pixels, already normalized from the
/// platform's line/pixel units by the bridge. Positive `delta_y` is
/// scroll-up intent (wheel up / swipe up): a viewport decreases its offset,
/// like a drag that moved the content down.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct WheelInfo {
    /// Pointer position in absolute window coordinates.
    pub position: Point,
    /// Horizontal wheel component, in window pixels. A two-axis viewport moves its x channel with it.
    pub delta_x: f32,
    /// Vertical wheel component, in window pixels.
    pub delta_y: f32,
    /// Where this gesture is in its life. `Moved` for a wheel notch, which has no phases.
    pub phase: GesturePhase,
    /// What made this delta.
    ///
    /// A notched wheel reports lines and has no phases at all; a trackpad reports the finger's own
    /// distance and reports its phases. The two want to be taken differently — one is a request to
    /// travel, the other already *is* the travel — so the viewport cannot guess it, and this is the
    /// word it reads.
    pub precise: bool,
    /// How fast the gesture was travelling when it lifted, in window px per second and in the sign
    /// of `delta_*`, on the `Ended` event only.
    ///
    /// `None` for a notched wheel, which has no lift to coast from, and for a gesture that ended at
    /// rest. This is the inertia macOS delivers as further events and a Wayland client never sees:
    /// the platform layer measures it so the viewport does not have to guess a speed from a delta
    /// it was handed without a clock.
    pub release: Option<Point>,
    /// Whether the platform reported modifiers at the time of the event.
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub meta: bool,
}

/// Pointer cursor shape the engine asks the platform for.
///
/// Backend-neutral like every other engine vocabulary: the platform crates map it, so nothing above
/// this point names a winit (or any other) type. The set is the browser's useful middle — enough to
/// say "clickable", "text", "movable", "resizable" and "busy" without becoming a table of every cursor
/// any toolkit ever drew.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum CursorIcon {
    /// The ordinary arrow.
    #[default]
    Default,
    /// The pointing hand: this can be clicked.
    Pointer,
    /// The I-beam: text that can be selected or edited.
    Ibeam,
    Crosshair,
    /// The four-way arrow: this can be dragged.
    Move,
    /// An open hand: press and drag to pan.
    Grab,
    /// The closed hand while a pan is in flight.
    Grabbing,
    /// A forbidden action — a disabled control, a drop target that will not take this.
    NotAllowed,
    Wait,
    Progress,
    Help,
    ZoomIn,
    ZoomOut,
    AllScroll,
    /// Horizontal resize.
    ResizeEw,
    /// Vertical resize.
    ResizeNs,
    /// Diagonal resize, top-left to bottom-right.
    ResizeNwse,
    /// Diagonal resize, top-right to bottom-left.
    ResizeNesw,
    /// Something will be copied.
    Copy,
}

use std::rc::Rc;

/// The unified input occurrence an observer is notified about.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum ObsEvent {
    /// A pointer occurrence (press, release, move, drag).
    Pointer(PointerEvent),
    /// A wheel occurrence.
    Wheel(WheelInfo),
}

/// A registered global input observer: what it listens for and what to call.
pub struct GlobalObserver {
    /// Bitmask of [`ObsEvent`] kinds this observer wants.
    pub kinds: u8,
    /// Ignore events with speed below this, in logical px per second.
    pub tolerance: f32,
    /// The callback.
    pub action: Rc<dyn Fn(&ObsEvent)>,
}

/// Which observers an event reaches: bit 0 = pointer observers, bit 1 = wheel.
pub const POINTER_KIND: u8 = 1;
pub const WHEEL_KIND: u8 = 2;

/// What one pointer sample resolved to: the vocabulary a sample is dispatched as.
///
/// It lives beside the input events rather than beside the tracker because it is the *output*
/// side of the same vocabulary — a `Pressed` is what a `PointerEvent` with phase `Down` became
/// once the recogniser read it, and the router matches on one and constructs the other.
#[derive(Copy, Clone, Debug, PartialEq)]
pub enum TrackerChange {
    /// A button went down; the hit chain should capture the topmost interested node.
    Pressed,
    /// The pointer moved without a newly recognized drag.
    ///
    /// This can occur while a button is held (before the threshold, when
    /// dragging is disabled, or for a mismatched release event).
    Moved,
    /// The press travelled far enough to become a drag.
    DragStarted,
    /// A drag is in progress.
    Dragged,
    /// The button came up, with the click count if one is owed and how many
    /// fingers made it.
    ///
    /// `contacts` is the finger count the click is named by: `1` for a mouse or a
    /// single touch, `2` for a two-finger tap, `3` for a three-finger one. It is
    /// carried here rather than inferred at the click site because the count is
    /// only ever true *during* the press — by the time a handler runs, the fingers
    /// are up.
    Released { click: u32, contacts: u8 },
    /// A drag finished on release.
    DragEnded,
    /// A multi-contact gesture moved: a pinch, a two-finger pan, a twist.
    Pinched(PinchInfo),
    /// A sample arrived while a gesture was live and changed nothing about it —
    /// a third finger, or a hover between two contacts. Consumed, not dispatched.
    GestureHeld,
}

