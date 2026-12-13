// Responsibility: The `on:` namespace's setters on `GroupElement` — one method per event, the
// handler's return type deciding whether the event continues.

use crate::group::GroupElement;
use riode_core::input::{
    CancelInfo, ClickInfo, ContextInfo, DragInfo, FocusInfo, Handler, HoverInfo, KeyEvent,
    LongPressInfo, PinchInfo, PointerEvent, Propagation, SwipeInfo, WheelInfo,
};

pub trait Behavior {
    fn attach(self, row: GroupElement) -> GroupElement;
}

/// One setter per member of the `on` namespace, over the handler's return type.
///
/// The macro exists so the *shape* is stated once: every event takes a closure that returns
/// `impl Into<Propagation>`, so a handler that returns nothing bubbles (see the `From<()> impl on
/// [`Propagation`]) and a handler that returns [`Propagation::Stop`] stops the walk. A [`Handler`]
/// is not a closure — it stores one — so forwarding a stored handler goes through
/// [`Callback::callback`](riode_core::input::Callback::callback), which is the closure it holds.
/// The doc string is the per-event half, which is what a reader looks at.
macro_rules! handlers {
    ($($(#[$doc:meta])* $method:ident => $field:ident : $event:ty),* $(,)?) => {
        impl GroupElement {
            $(
                $(#[$doc])*
                pub fn $method<R: Into<Propagation> + 'static>(
                    mut self,
                    f: impl Fn(&$event) -> R + 'static,
                ) -> Self {
                    self.handlers.$field = Handler::new(f);
                    self
                }
            )*
        }

        /// The same members as a trait, so a type that forwards to a `GroupElement` can be handed
        /// to an element builder without the caller naming the element.
        pub trait GroupHandlers: Sized {
            $(
                $(#[$doc])*
                fn $method<R: Into<Propagation> + 'static>(
                    self,
                    f: impl Fn(&$event) -> R + 'static,
                ) -> Self;
            )*
        }

        impl GroupHandlers for GroupElement {
            $(
                fn $method<R: Into<Propagation> + 'static>(
                    self,
                    f: impl Fn(&$event) -> R + 'static,
                ) -> Self {
                    self.$method(f)
                }
            )*
        }
    };
}

handlers! {
    /// A completed press-and-release on this box or anything inside it.
    on_click => click : ClickInfo,
    /// The press on its way **in**, before it reaches the box it landed on.
    ///
    /// The engine's only root-first walk: an ancestor is asked before the target, which is how an
    /// overlay closes on an outside click or a surface claims a gesture before a control inside
    /// reads it. Returning `Stop` claims the press outright — no descendant handler runs, and
    /// focus and selection are not taken.
    on_capture_press => capture_press : PointerEvent,
    /// The pointer going down, before any drag threshold is crossed.
    on_pointer_down => pointer_down : PointerEvent,
    /// The pointer coming back up, wherever it is.
    on_pointer_up => pointer_up : PointerEvent,
    /// Every pointer sample while the pointer is over the window and a press is live or not.
    on_pointer_move => pointer_move : PointerEvent,
    /// The pointer entering this box's bounds.
    on_pointer_enter => pointer_enter : HoverInfo,
    /// The pointer leaving this box's bounds.
    on_pointer_leave => pointer_leave : HoverInfo,
    /// A press that has moved far enough to be a drag rather than a click.
    on_drag_start => drag_start : DragInfo,
    /// Every pointer sample while a drag is live.
    on_drag_step => drag_step : DragInfo,
    /// The release that ends a drag, carrying the velocity the gesture measured.
    on_drag_end => drag_end : DragInfo,
    /// A two-finger gesture — a pinch, a pan or a twist, one event.
    on_pinch => pinch : PinchInfo,
    /// A gesture thrown fast enough to mean something — once, with a direction.
    on_swipe => swipe : SwipeInfo,
    /// The secondary press — open a menu where it landed.
    on_context_menu => context_menu : ContextInfo,
    /// A press held still past the threshold — a peek, a selection, a drag handle.
    on_long_press => long_press : LongPressInfo,
    /// A gesture the engine had to abandon — focus lost, pointer gone.
    on_pointer_cancel => pointer_cancel : CancelInfo,
    /// A wheel or touchpad scroll at the pointer's position.
    on_wheel => wheel : WheelInfo,
    /// A key press while this box or its subtree owns focus.
    on_key => key : KeyEvent,
    /// A key **release** while this box or its subtree owns focus.
    on_key_up => key_up : KeyEvent,
    /// This box taking focus.
    on_focus => focus : FocusInfo,
    /// This box giving focus up.
    on_blur => blur : FocusInfo,
}
