// Single responsibility: Per-node event handler storage shared across reconciliation.

use std::rc::Rc;

use crate::input::event::{ClickInfo, DragInfo, HoverInfo, PointerEvent, WheelInfo};
use crate::input::keyboard::KeyEvent;

type Handler<T> = Option<Rc<dyn Fn(&T) -> Propagation>>;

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
}

impl HandlerSet {
    /// Whether this node can respond to anything at all.
    ///
    /// Hit testing stops collecting a chain once it reaches a node with no handlers, which
    /// keeps pointer cost proportional to interactive subtrees rather than tree size.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.click.is_none()
            && self.pointer_down.is_none()
            && self.pointer_up.is_none()
            && self.pointer_move.is_none()
            && self.pointer_enter.is_none()
            && self.pointer_leave.is_none()
            && self.drag_start.is_none()
            && self.drag_step.is_none()
            && self.drag_end.is_none()
            && self.wheel.is_none()
            && self.key.is_none()
    }

    /// Whether this node declared drag handlers, which is what makes it a drag target.
    #[inline]
    pub fn handles_drag(&self) -> bool {
        self.drag_start.is_some() || self.drag_step.is_some() || self.drag_end.is_some()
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
}

impl HandlerSet {
    /// Invokes the drag-start handler, if present.
    #[inline]
    pub fn fire_drag_start(&self, info: &DragInfo) -> Propagation {
        if let Some(h) = self.drag_start.as_ref() {
            h(info)
        } else {
            Propagation::Bubble
        }
    }

    /// Invokes the drag-step handler, if present.
    #[inline]
    pub fn fire_drag_step(&self, info: &DragInfo) -> Propagation {
        if let Some(h) = self.drag_step.as_ref() {
            h(info)
        } else {
            Propagation::Bubble
        }
    }

    /// Invokes the drag-end handler, if present.
    #[inline]
    pub fn fire_drag_end(&self, info: &DragInfo) -> Propagation {
        if let Some(h) = self.drag_end.as_ref() {
            h(info)
        } else {
            Propagation::Bubble
        }
    }

    /// Invokes the click handler, if present.
    #[inline]
    pub fn fire_click(&self, info: &ClickInfo) -> Propagation {
        if let Some(h) = self.click.as_ref() {
            h(info)
        } else {
            Propagation::Bubble
        }
    }

    /// Invokes the pointer-down handler, if present.
    #[inline]
    pub fn fire_pointer_down(&self, event: &PointerEvent) -> Propagation {
        if let Some(h) = self.pointer_down.as_ref() {
            h(event)
        } else {
            Propagation::Bubble
        }
    }

    /// Invokes the pointer-up handler, if present.
    #[inline]
    pub fn fire_pointer_up(&self, event: &PointerEvent) -> Propagation {
        if let Some(h) = self.pointer_up.as_ref() {
            h(event)
        } else {
            Propagation::Bubble
        }
    }

    /// Invokes the pointer-move handler, if present.
    #[inline]
    pub fn fire_pointer_move(&self, event: &PointerEvent) -> Propagation {
        if let Some(h) = self.pointer_move.as_ref() {
            h(event)
        } else {
            Propagation::Bubble
        }
    }

    /// Invokes the wheel handler, if present.
    #[inline]
    pub fn fire_wheel(&self, info: &WheelInfo) -> Propagation {
        if let Some(h) = self.wheel.as_ref() {
            h(info)
        } else {
            Propagation::Bubble
        }
    }

    /// Invokes the key handler, if present.
    #[inline]
    pub fn fire_key(&self, event: &KeyEvent) -> Propagation {
        if let Some(h) = self.key.as_ref() {
            h(event)
        } else {
            Propagation::Bubble
        }
    }

    /// Invokes the pointer-enter handler, if present.
    #[inline]
    pub fn fire_pointer_enter(&self, info: &HoverInfo) -> Propagation {
        if let Some(h) = self.pointer_enter.as_ref() {
            h(info)
        } else {
            Propagation::Bubble
        }
    }

    /// Invokes the pointer-leave handler, if present.
    #[inline]
    pub fn fire_pointer_leave(&self, info: &HoverInfo) -> Propagation {
        if let Some(h) = self.pointer_leave.as_ref() {
            h(info)
        } else {
            Propagation::Bubble
        }
    }
}
