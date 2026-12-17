//! Pointer and keyboard input: from OS sample to handler call.
//!
//! Input travels a pipeline of its own: **hit** ([`hit::hit_chain`]) answers "what is on
//! top", **track** ([`PointerTracker`]) folds raw samples into gestures (press / drag /
//! release, with velocity and multi-click bursts), and **route**
//! ([`PointerRouter::dispatch`]) answers "who is owed the event" — press capture, hover
//! transitions, bubbling to ancestors. **Selection** (`selection`) owns the readonly
//! content-selection gestures on top.
//!
//! # The two rules that matter
//!
//! 1. **Release notifies the press owners; click needs the pointer.** `pointer_up` fires
//!    on whatever took the press, but `click` fires only on press-chain nodes still under
//!    the pointer (the web's common-ancestor rule). A drag released elsewhere never
//!    toggles what it started on; a click that merely wiggles still fires.
//! 2. **A drag only exists for draggable content.** If nobody in the press chain handles
//!    drags (and it's not selectable content), the press stays a press no matter how far it
//!    moves. This is what keeps an ordinary click that drifts past the threshold from
//!    dying silently.
//!
//! # Showcase
//!
//! Most apps never touch this module directly — handlers declared in the DSL are enough:
//!
//! ```ignore
//! use riode::prelude::*;
//!
//! group()
//!     .width(200.0)
//!     .height(60.0)
//!     .fill(Color::hex(0x2563EB))
//!     .on_pointer_down(|e: &PointerEvent| { /* press at e.position */ })
//!     .on_click(|info: &ClickInfo| { /* info.click_count: 1, 2, 3… */ })
//!     .on_pointer_up(|_| {})
//!     .on_pointer_enter(|_| {})
//!     .on_pointer_leave(|_| {})
//! ```
//!
//! Drags need a handler to exist at all (rule 2). Keyboard arrives as [`KeyEvent`]
//! through [`PointerRouter::dispatch_key`]; content leaves consume arrows/words/pages,
//! everything else bubbles like pointer events. [`Propagation::Stop`] halts a bubble;
//! the default lets it rise.
//!
//! A key has two ends and they are two events. `pressed: true` is the press (and its
//! repeats): it walks to `on:key` and then to typing, carets and clipboard chords.
//! `pressed: false` is the release: it walks to `on:key-up` and stops there, because
//! typing the release of `a` would type it twice. The older spelling — one handler and an
//! `if held` flag — needs the app to know both ends are coming, which is exactly the
//! knowledge the namespace should carry.
//!
//! # Reading input in tests
//!
//! The `Harness` (`riode_tiny_skia::testing`) speaks this vocabulary for you:
//! `h.click("card")`, `h.drag_by("card", 100.0, 0.0, 8)` (releases at the end),
//! `h.drag_holding(..)` + `h.release_at()` (inspects the held state first), and raw
//! `h.pointer(point, phase)` for anything bespoke. See `tests/testing_harness.rs`.
//!
//! # Module map
//!
//! | Module | Holds |
//! |--------|-------|
//! | [`event`] | [`PointerEvent`], [`PointerPhase`], [`PointerButton`], [`ClickInfo`], [`DragInfo`], [`HoverInfo`], [`CursorIcon`], [`TrackerChange`] |
//! | [`hit`] | [`hit_chain`], [`HitNode`], [`HitTest`] — painter-ordered resolution mirroring compile order, in reverse |
//! | [`tracker`] | [`PointerTracker`]: the gesture state machine (thresholds, velocity, bursts) |
//! | [`router`] | [`PointerRouter`]: dispatch, capture, hover, focus, keyboard routing |
//! | [`selection`] | Readonly content selection: press/extend/release, word snap, cross-node ranges, clipboard reads |
//! | [`handlers`] | [`HandlerSet`]/[`NodeHandlers`]: per-node closure storage + [`Propagation`] |
//! | [`activation`] | [`Activation`]: whether a box's `click` fires at the press or at the release |
//! | [`keyboard`] | [`KeyEvent`], [`KeyCode`], [`Mods`] |
//! | [`text_input`] | [`Composition`]: platform text input (input-method steps, clipboard paste) routed to the focused editable leaf |
//!
//! # Pitfalls
//!
//! - Pressing a node with no handlers and releasing 100 px away fires nothing —
//!   that is the common-ancestor rule working, not a swallowed event.
//! - `click_count` counts bursts *per target*: pressing elsewhere resets it, so rapid
//!   clicks on two different buttons never merge into a double-click.
//! - Selection drags bypass the draggable rule — selectable content is natively draggable,
//!   no handlers required.

pub mod text_input;
/// Outside dependencies of this folder, gathered for the submodules that may not name them.
mod imports {
    #[cfg(test)]
    pub(super) use crate::dsl::axis::{AxisBits, FOCUSED};
    #[cfg(test)]
    pub(super) use crate::event::TypedListeners;
    pub(super) use crate::dsl::element_ref::ElementRef;
    #[cfg(test)]
    pub(super) use crate::foundation::{ClipAxes, IntrinsicSize, Point, ResolvedRect, Transform};
    #[cfg(test)]
    pub(super) use crate::reactive::ReactiveRuntime;
    #[cfg(test)]
    pub(super) use crate::scene::PaintContext;
    pub(super) use crate::scene::image::ImageSource;
    pub(super) use crate::tree::kind::EditOutcome;
    pub(super) use crate::tree::{DirtyFlags, NodeId, TreeArena};
    #[cfg(test)]
    pub(super) use crate::tree::{
        LayoutNode, MeasureCtx, NodeKind, NodeState, NodeStyle, Primitive,
    };
}

pub mod activation;
pub mod click_burst;
pub mod clipboard;
pub mod clipboard_payload;
pub mod drag_out;
pub mod event;
pub mod file_drop;
pub mod gesture;
pub mod handler;
pub mod handlers;
pub mod hit;
pub mod focus_request;
pub mod keyboard;
pub mod router;
pub mod selection;
pub mod selection_memory;

#[cfg(test)]
#[path = "axes_tests.rs"]
mod axes_tests;

#[cfg(test)]
#[path = "selection_tests.rs"]
mod selection_tests;
#[cfg(test)]
#[path = "focus_within_tests.rs"]
mod focus_within_tests;

#[cfg(test)]
#[path = "activation_fixtures.rs"]
mod activation_fixtures;
#[cfg(test)]
#[path = "activation_tests.rs"]
mod activation_tests;
#[cfg(test)]
#[path = "activation_moment_tests.rs"]
mod activation_moment_tests;
#[cfg(test)]
#[path = "stale_chain_tests.rs"]
mod stale_chain_tests;
#[cfg(test)]
#[path = "router_propagation_tests.rs"]
mod router_propagation_tests;
#[cfg(test)]
#[path = "key_up_tests.rs"]
mod key_up_tests;
#[cfg(test)]
#[path = "focus_report_tests.rs"]
mod focus_report_tests;
#[cfg(test)]
#[path = "tap_contacts_tests.rs"]
mod tap_contacts_tests;
#[cfg(test)]
#[path = "pen_kind_tests.rs"]
mod pen_kind_tests;
#[cfg(test)]
#[path = "press_claim_tests.rs"]
mod press_claim_tests;
#[cfg(test)]
#[path = "gesture_route_tests.rs"]
mod gesture_route_tests;
#[cfg(test)]
#[path = "press_gesture_tests.rs"]
mod press_gesture_tests;
pub mod tracker;

pub use activation::Activation;
pub use click_burst::{ClickBurst, CLICK_BURST_SECS};
pub use clipboard::{join_parts, CutPayload};
pub use clipboard_payload::ClipboardPayload;
pub use drag_out::DragPayload;
pub use file_drop::FileDrop;
pub use event::{
    CancelInfo, ClickInfo, ContextInfo, CursorIcon, DragInfo, FocusInfo, GesturePhase, HoverInfo,
    InputInfo, LongPressInfo, PinchInfo, PointerButton, PointerEvent, PointerId, PointerKind, PointerPhase,
    SwipeDirection, SwipeInfo, TrackerChange, WheelInfo,
};
pub use gesture::GestureTracker;
pub use focus_request::request_content_focus;
pub use handler::{Callback, Handler};
pub use handlers::{HandlerSet, NodeHandlers, Propagation};
pub use hit::{hit_chain, HitNode, HitTest};
pub use text_input::Composition;
pub use keyboard::{KeyCode, KeyEvent, Mods};
pub use selection::CaretAffinity;
pub use router::{PointerOutcome, PointerRouter};
pub use tracker::{PointerTracker, DRAG_THRESHOLD};
