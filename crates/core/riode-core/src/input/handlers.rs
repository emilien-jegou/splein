// Single responsibility: Per-node event handler storage shared across reconciliation.

use std::rc::Rc;

use crate::input::event::{
    CancelInfo, ClickInfo, ContextInfo, DragInfo, FocusInfo, HoverInfo, LongPressInfo, PinchInfo,
    PointerEvent, SwipeInfo, WheelInfo,
};
use crate::input::handler::Handler;
use crate::input::keyboard::KeyEvent;

/// Whether an event continues past the handler that saw it.
///
/// One `on:` prop per event carries this: the handler's *return type* decides. A closure that
/// returns nothing bubbles — which is what every ordinary handler wants and what a handler
/// written before this type existed already returns — and a closure that returns
/// [`Stop`](Self::Stop) stops the walk there. The two used to be two props
/// (`on_pointer_down` / `on_pointer_down_handled`), which is one event with two names chosen
/// before the return type could say it.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Propagation {
    /// Let the event continue to ancestors (default, preserves chip+card observation).
    #[default]
    Bubble,
    /// Stop the event here; ancestors in the press chain are not fired.
    ///
    /// This is also how a control **claims a press**: a press belongs to what it landed on, so a
    /// checkbox inside a draggable row answers `Stop` and the row's grab never runs. That is why
    /// there is no "is this node interactive" heuristic anywhere — the declaration is the answer,
    /// and the scroll thumb, the scrollbar drag and every control in the tree already say it.
    Stop,
}

/// A handler that returns nothing bubbles.
///
/// This is the impl that makes the collapse total: every `on:` setter takes `R: Into<Propagation>`
/// over the handler's return type, so `move |e| { log(e); }` and `move |e| Propagation::Stop` are
/// the same signature at one prop, and no call site has to name a variant to say "keep going".
impl From<()> for Propagation {
    fn from((): ()) -> Self {
        Self::Bubble
    }
}

/// Closures a view declares for pointer interaction.
///
/// Handlers are stored behind one `Rc` per node, so reconciliation swaps them in O(1) and a
/// node with no handlers costs a null check. Nothing here invalidates layout: a handler that
/// wants to change the tree writes to a signal, and ordinary reactive propagation decides
/// what that dirties.
#[derive(Clone, Default)]
pub struct HandlerSet {
    pub click: Handler<ClickInfo>,
    /// Fired on the way **in**, before the press reaches the box it landed on.
    ///
    /// This is the engine's only root-first walk. Every box between the root and the target is
    /// asked in that order before the target's own handlers, which is the one thing bubbling cannot
    /// express: an ancestor that wants to decide what a press *means* — an overlay closing on an
    /// outside click, a modal swallowing it, a surface claiming the gesture before a control inside
    /// reads it as a click — has to see the press first.
    ///
    /// Returning [`Propagation::Stop`] claims the press outright: no descendant `pointer-down`,
    /// `click` or drag ladder runs, and the engine's own press defaults (focus, selection) are
    /// skipped with them. The `pressed` axis is not a default in that sense — the pointer *is* down
    /// on those boxes, so their styling still says so.
    pub capture_press: Handler<PointerEvent>,
    pub pointer_down: Handler<PointerEvent>,
    pub pointer_up: Handler<PointerEvent>,
    pub pointer_move: Handler<PointerEvent>,
    pub pointer_enter: Handler<HoverInfo>,
    pub pointer_leave: Handler<HoverInfo>,
    /// Fired once a press has moved far enough to count as a drag rather than a click.
    pub drag_start: Handler<DragInfo>,
    /// Fired for every pointer sample while a drag is active.
    pub drag_step: Handler<DragInfo>,
    /// Fired on release, carrying the release velocity a gesture hands to a spring.
    pub drag_end: Handler<DragInfo>,
    /// Fired for a multi-contact gesture: a pinch, a two-finger pan, a twist.
    ///
    /// One slot for all three, because they are three readings of the same two
    /// points. Routed to the common ancestor of the two contacts' targets, so a
    /// gesture whose fingers land on two sibling rows belongs to the list, not to
    /// either row.
    pub pinch: Handler<PinchInfo>,
    /// Fired **once**, when a gesture is thrown fast enough to mean something.
    ///
    /// One slot for a one-finger flick and a two-finger one; `SwipeInfo.contacts`
    /// says which. Unlike every other member this one is a decision rather than a
    /// sample: the engine makes it, so no handler re-derives the threshold.
    pub swipe: Handler<SwipeInfo>,
    /// Fired once when a press is held still past the engine's threshold.
    pub long_press: Handler<LongPressInfo>,
    /// Fired on the secondary press — the menu convention, named once.
    pub context_menu: Handler<ContextInfo>,
    /// Fired when a gesture is taken away rather than finished.
    ///
    /// The engine clears the capture, the press and the hover on focus loss or a
    /// compositor grab; without this the view has no way to know its drag was
    /// abandoned, and stays where the pointer left it.
    pub pointer_cancel: Handler<CancelInfo>,
    /// Fired for a wheel/touchpad scroll at the pointer position.
    ///
    /// Routed by hit position (no press needed): the walk starts at the topmost node with a wheel
    /// slot and continues outward until one answers [`Propagation::Stop`]. A viewport with nothing
    /// left to scroll must be able to bubble, or a caption box at its end would freeze the page
    /// that encloses it.
    pub wheel: Handler<WheelInfo>,
    /// Fired for a key press while this node (or its subtree) owns focus.
    ///
    /// Routed from the focused node outward, and continuing past every handler that answers
    /// [`Propagation::Bubble`]: a scroll viewport is expected to stop the keys it scrolls with and
    /// let the rest through, so typing and app shortcuts still work inside a viewport.
    pub key: Handler<KeyEvent>,
    /// Fired for a key release while this node (or its subtree) owns focus.
    ///
    /// A separate slot rather than a flag on the `key` handler, because the two ends are two
    /// different promises: `on:key` is a click-like commitment (a shortcut ran, a step was typed)
    /// and a release is a *state* the view held and now gives up — a peek overlay closing, a walk
    /// stopping. Folding them would make every existing handler run twice per press.
    pub key_up: Handler<KeyEvent>,
    /// Fired when this node takes focus.
    ///
    /// The counterpart of the `focused` axis bit rather than of a signal: the bit is how a box looks
    /// focused, and this is how it *hears* that it is. Fired on the node itself, after the bit is
    /// written, so a handler already sees the new styling.
    pub focus: Handler<FocusInfo>,
    /// Fired when this node gives focus up — to another node, or to nothing.
    pub blur: Handler<FocusInfo>,
}

impl HandlerSet {
    /// Whether this node can respond to anything at all.
    ///
    /// Hit testing stops collecting a chain once it reaches a node with no handlers, which
    /// keeps pointer cost proportional to interactive subtrees rather than tree size.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.slots().all(|declared| !declared)
    }

    /// One bool per member, in declaration order — the list `is_empty` reads.
    fn slots(&self) -> impl Iterator<Item = bool> + '_ {
        [
            self.click.is_some(),
            self.capture_press.is_some(),
            self.pointer_down.is_some(),
            self.pointer_up.is_some(),
            self.pointer_move.is_some(),
            self.pointer_enter.is_some(),
            self.pointer_leave.is_some(),
            self.drag_start.is_some(),
            self.drag_step.is_some(),
            self.drag_end.is_some(),
            self.pinch.is_some(),
            self.swipe.is_some(),
            self.pointer_cancel.is_some(),
            self.context_menu.is_some(),
            self.long_press.is_some(),
            self.wheel.is_some(),
            self.key.is_some(),
            self.key_up.is_some(),
            self.focus.is_some(),
            self.blur.is_some(),
        ]
        .into_iter()
    }

    /// Whether this node declared drag handlers, which is what makes it a drag target.
    #[inline]
    pub fn handles_drag(&self) -> bool {
        self.drag_start.is_some() || self.drag_step.is_some() || self.drag_end.is_some()
    }

    /// Whether this node listens for a swipe.
    ///
    /// A swipe *is* a drag that ended fast, so a box that wants one has to be
    /// allowed to drag: without this, `<g on:swipe>` would be a box whose press
    /// never becomes the gesture that could produce one.
    #[inline]
    pub fn handles_swipe(&self) -> bool {
        self.swipe.is_some()
    }
}

/// A node's handlers, cloneable in constant time.
#[derive(Default, Clone)]
pub struct NodeHandlers {
    inner: Option<Rc<HandlerSet>>,
}

impl NodeHandlers {
    /// Adopts a handler set, or clears them when none were declared.
    pub fn from_store(store: HandlerSet) -> Self {
        if store.is_empty() {
            Self { inner: None }
        } else {
            Self {
                inner: Some(Rc::new(store)),
            }
        }
    }

    /// Reads the handler set, if this node has one.
    #[inline(always)]
    pub fn get(&self) -> Option<&HandlerSet> {
        self.inner.as_deref()
    }

    /// Whether this node can respond to any pointer event.
    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.inner.is_none()
    }

    /// Whether this node declared drag handlers.
    #[inline(always)]
    pub fn handles_drag(&self) -> bool {
        self.inner.as_deref().is_some_and(HandlerSet::handles_drag)
    }

    /// Whether this node listens for a swipe, which also needs the drag path.
    #[inline(always)]
    pub fn handles_swipe(&self) -> bool {
        self.inner.as_deref().is_some_and(HandlerSet::handles_swipe)
    }
}

impl HandlerSet {
    /// Invokes the `drag-start` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_drag_start(&self, event: &DragInfo) -> Propagation {
        self.drag_start.invoke(event)
    }

    /// Invokes the `drag-step` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_drag_step(&self, event: &DragInfo) -> Propagation {
        self.drag_step.invoke(event)
    }

    /// Invokes the `drag-end` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_drag_end(&self, event: &DragInfo) -> Propagation {
        self.drag_end.invoke(event)
    }

    /// Invokes the `click` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_click(&self, event: &ClickInfo) -> Propagation {
        self.click.invoke(event)
    }

    /// Invokes the `capture-press` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_capture_press(&self, event: &PointerEvent) -> Propagation {
        self.capture_press.invoke(event)
    }

    /// Invokes the `pointer-down` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_pointer_down(&self, event: &PointerEvent) -> Propagation {
        self.pointer_down.invoke(event)
    }

    /// Invokes the `pointer-up` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_pointer_up(&self, event: &PointerEvent) -> Propagation {
        self.pointer_up.invoke(event)
    }

    /// Invokes the `pointer-move` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_pointer_move(&self, event: &PointerEvent) -> Propagation {
        self.pointer_move.invoke(event)
    }

    /// Invokes the `pinch` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_pinch(&self, event: &PinchInfo) -> Propagation {
        self.pinch.invoke(event)
    }

    /// Invokes the `swipe` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_swipe(&self, event: &SwipeInfo) -> Propagation {
        self.swipe.invoke(event)
    }

    /// Invokes the `pointer-cancel` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_pointer_cancel(&self, event: &CancelInfo) -> Propagation {
        self.pointer_cancel.invoke(event)
    }

    /// Invokes the `context-menu` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_context_menu(&self, event: &ContextInfo) -> Propagation {
        self.context_menu.invoke(event)
    }

    /// Invokes the `long-press` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_long_press(&self, event: &LongPressInfo) -> Propagation {
        self.long_press.invoke(event)
    }

    /// Invokes the `wheel` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_wheel(&self, event: &WheelInfo) -> Propagation {
        self.wheel.invoke(event)
    }

    /// Invokes the `key` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_key(&self, event: &KeyEvent) -> Propagation {
        self.key.invoke(event)
    }

    /// Invokes the `focus` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_focus(&self, event: &FocusInfo) -> Propagation {
        self.focus.invoke(event)
    }

    /// Invokes the `blur` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_blur(&self, event: &FocusInfo) -> Propagation {
        self.blur.invoke(event)
    }

    /// Invokes the `key-up` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_key_up(&self, event: &KeyEvent) -> Propagation {
        self.key_up.invoke(event)
    }

    /// The slot a key is walked to: presses and repeats to `key`, releases to `key_up`.
    ///
    /// One accessor for both so the walk in the router picks *which* handler to run in one place,
    /// instead of two copies of the focus-chain loop that can drift apart.
    #[inline]
    pub fn key_slot(&self, released: bool) -> Handler<KeyEvent> {
        if released {
            self.key_up.clone()
        } else {
            self.key.clone()
        }
    }

    /// Invokes the `pointer-enter` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_pointer_enter(&self, event: &HoverInfo) -> Propagation {
        self.pointer_enter.invoke(event)
    }

    /// Invokes the `pointer-leave` handler, or bubbles when this node declared none.
    #[inline]
    pub fn fire_pointer_leave(&self, event: &HoverInfo) -> Propagation {
        self.pointer_leave.invoke(event)
    }

}
